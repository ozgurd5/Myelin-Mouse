//! An icon beside the clock can be tried on a desktop that nobody sees. This is about Windows and the stand-in for its
//! taskbar, not about the program.

mod common;

use std::io::{BufRead as _, BufReader, Write as _};
use std::os::windows::process::CommandExt as _;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::{env, io};

use common::{hidden, taskbar, until, until_so};
use windows::core::w;
use windows::Win32::Foundation::{GetLastError, SetLastError, HWND, WIN32_ERROR};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const OTHER: &str = "MYELIN_TEST_ICON";
const CALLED: u32 = WM_APP + 9;
const SIDE: usize = 20;

/// Another program with an icon, which says what Windows answers it. It is this one, started once more.
struct Other {
    process: Child,
    says: BufReader<ChildStdout>,
}

impl Other {
    fn start() -> Self {
        let mut process = Command::new(env::current_exe().expect("this program"))
            .args(["--exact", "the_other_program", "--nocapture"])
            .env(OTHER, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .creation_flags(0)
            .spawn()
            .expect("it starts");
        let says = BufReader::new(process.stdout.take().expect("what it says"));
        Self { process, says }
    }

    /// Asks it to do something, and waits for its answer.
    fn does(&mut self, what: &str) -> String {
        writeln!(self.process.stdin.as_mut().expect("open"), "{what}").expect("asked");
        self.hears()
    }

    fn hears(&mut self) -> String {
        loop {
            let mut line = String::new();
            assert!(self.says.read_line(&mut line).expect("read") > 0, "it ended");
            if let Some((_, answer)) = line.split_once("answer: ") {
                return answer.trim().into();
            }
        }
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// No test of its own: what `Other` runs.
#[test]
fn the_other_program() {
    if env::var_os(OTHER).is_none() {
        return;
    }
    let (class, mut icon) = (w!("MyelinTestIcon"), HICON::default());
    // SAFETY: the texts are constants, and the structures live here and know their size.
    let window = unsafe {
        let program = GetModuleHandleW(None).expect("this program").into();
        let kind =
            WNDCLASSW { lpfnWndProc: Some(plain), hInstance: program, lpszClassName: class, ..Default::default() };
        assert!(RegisterClassW(&kind) != 0);
        CreateWindowExW(WINDOW_EX_STYLE(0), class, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(program), None)
            .expect("a window")
    };
    for line in io::stdin().lines() {
        let line = line.expect("read");
        let (word, rest) = line.split_once(' ').unwrap_or((&line, ""));
        let mut data =
            NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 7, ..Default::default() };
        let answer = match word {
            "add" => {
                data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_STATE;
                data.uCallbackMessage = CALLED;
                (data.dwState, data.dwStateMask) = (NIS_HIDDEN, NIS_HIDDEN);
                icon = one_color(0xFF44_D62C);
                data.hIcon = icon;
                write(&mut data.szTip, rest);
                ask(NIM_ADD, &data)
            }
            "show" => {
                (data.uFlags, data.dwStateMask) = (NIF_STATE, NIS_HIDDEN);
                ask(NIM_MODIFY, &data)
            }
            "tip" => {
                data.uFlags = NIF_TIP;
                write(&mut data.szTip, rest);
                ask(NIM_MODIFY, &data)
            }
            "version" => {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                ask(NIM_SETVERSION, &data)
            }
            // SAFETY: the icon is this program's own, and is not used again.
            "forget" => unsafe { DestroyIcon(icon) }.is_ok().to_string(),
            "listen" => {
                let mut message = MSG::default();
                // SAFETY: the structure lives here.
                while unsafe { GetMessageW(&mut message, Some(window), 0, 0) }.as_bool() && message.message < WM_APP {}
                format!("{:#x} {:#x} {:#x}", message.message, message.wParam.0, message.lParam.0)
            }
            "delete" => ask(NIM_DELETE, &data),
            _ => "?".into(),
        };
        println_of(&answer);
    }
}

unsafe extern "system" fn plain(
    window: HWND,
    message: u32,
    wp: windows::Win32::Foundation::WPARAM,
    lp: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    // SAFETY: handed on as it came.
    unsafe { DefWindowProcW(window, message, wp, lp) }
}

fn println_of(answer: &str) {
    let _ = writeln!(io::stdout(), "answer: {answer}");
}

fn write(to: &mut [u16], text: &str) {
    for (to, unit) in to.iter_mut().zip(text.encode_utf16()) {
        *to = unit;
    }
}

fn ask(what: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> String {
    // SAFETY: the structure lives during the call and knows its size.
    unsafe {
        SetLastError(WIN32_ERROR(0));
        let taken = Shell_NotifyIconW(what, data).as_bool();
        format!("{taken} {}", GetLastError().0)
    }
}

fn one_color(color: u32) -> HICON {
    let (points, mask) = (vec![color; SIDE * SIDE], [0u8; SIDE * 4]);
    // SAFETY: both buffers have the size that is told.
    unsafe { CreateIcon(None, SIDE as i32, SIDE as i32, 1, 32, mask.as_ptr(), points.as_ptr().cast()) }
        .expect("an icon")
}

#[test]
fn an_icon_finds_only_the_taskbar_of_its_own_desktop() {
    hidden();
    // Without one nobody takes the icon. It is a hidden one all the same, should it ever get somewhere.
    assert_eq!(taskbar::found(), None, "nobody's taskbar is on this desktop");
    let mut other = Other::start();
    let id = other.process.id();
    let refused = other.does("add nobody's");
    assert!(refused.starts_with("false"), "{refused}");

    taskbar::put_up();
    assert_eq!(other.does("add Myelin Mouse \u{B7} Battery 41%"), "true 0");
    let icon = taskbar::icon_of(id).expect("it is there");
    assert_eq!((icon.tip.as_str(), icon.hidden), ("Myelin Mouse \u{B7} Battery 41%", true));
    assert_eq!((icon.side, icon.points.as_slice(), icon.drawn), (SIDE, [0xFF44_D62C; SIDE * SIDE].as_slice(), 1));

    // A program throws its icon away once the taskbar has it, and changes parts of it.
    assert_eq!(other.does("forget"), "true");
    assert_eq!((other.does("show").as_str(), other.does("tip Not answering").as_str()), ("true 0", "true 0"));
    let icon = taskbar::icon_of(id).expect("still there");
    assert_eq!((icon.tip.as_str(), icon.hidden, icon.drawn), ("Not answering", false, 1));

    // It hears of the pointer in both forms that Windows has.
    writeln!(other.process.stdin.as_mut().expect("open"), "listen").expect("asked");
    icon.tell(WM_LBUTTONUP, 30, 40);
    assert_eq!(other.hears(), format!("{CALLED:#x} 0x7 {WM_LBUTTONUP:#x}"));
    assert_eq!(other.does("version"), "true 0");
    writeln!(other.process.stdin.as_mut().expect("open"), "listen").expect("asked");
    until("its icon", || taskbar::icon_of(id)).tell(WM_CONTEXTMENU, 30, 40);
    assert_eq!(other.hears(), format!("{CALLED:#x} 0x28001e {:#x}", 7 << 16 | WM_CONTEXTMENU));

    // After Explorer has started again nobody knows the icon, and the program is told to bring it once more.
    // SAFETY: the text is a constant.
    let window = unsafe { FindWindowW(w!("MyelinTestIcon"), None) }.expect("its window");
    writeln!(other.process.stdin.as_mut().expect("open"), "listen").expect("asked");
    taskbar::comes_back(window, id);
    // SAFETY: the text is a constant.
    let created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    assert_eq!(other.hears(), format!("{created:#x} 0x0 0x0"));
    assert_eq!(taskbar::icon_of(id), None);
    assert!(other.does("tip lost").starts_with("false"));
    assert_eq!(other.does("add once more"), "true 0");

    assert_eq!(other.does("delete"), "true 0");
    until_so("it is gone", || taskbar::icon_of(id).is_none());
    assert!(other.does("tip nothing").starts_with("false"), "what is not there cannot be changed");
}
