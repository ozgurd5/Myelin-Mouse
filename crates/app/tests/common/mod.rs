//! Runs the program where nobody sees it, and does with it what a person does.
//!
//! Every test begins with `hidden()`: the whole test program is started again on a desktop of its own, inside a job, so
//! that everything it starts ends with it. The program gets a data folder of its own. Input comes as messages, never as
//! real input, so neither pointer, keyboard nor clipboard of whoever works here is touched.
#![allow(dead_code)]

pub mod care;
pub mod hand;
pub mod marks;
pub mod menu;
pub mod parts;
pub mod picture;
pub mod reader;
pub mod screen;
pub mod taskbar;
pub mod trial;
pub mod turn;
pub mod watcher;

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::io::{BufRead as _, BufReader, Write as _};
use std::os::windows::io::{AsHandle as _, AsRawHandle as _};
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use serde_json::Value as Json;
use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, RECT, WAIT_TIMEOUT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::System::StationsAndDesktops::{
    CreateDesktopW, CreateWindowStationW, GetProcessWindowStation, GetThreadDesktop, GetUserObjectInformationW,
    SetProcessWindowStation, DESKTOP_CONTROL_FLAGS, UOI_NAME,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, CreateProcessW, GetCurrentThreadId, GetExitCodeProcess, ResumeThread, TerminateProcess,
    WaitForSingleObject, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, PROCESS_INFORMATION, STARTF_USESHOWWINDOW,
    STARTUPINFOW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SetKeyboardState, MAPVK_VK_TO_VSC, VIRTUAL_KEY, VK_CONTROL, VK_F10, VK_F4, VK_LCONTROL, VK_LMENU,
    VK_LSHIFT, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GetClassNameW, GetClientRect, GetGUIThreadInfo, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SendMessageTimeoutW, GUITHREADINFO, GWL_STYLE,
    SMTO_ABORTIFHUNG, SMTO_NORMAL, WM_APP, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_SETTINGCHANGE,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WS_VISIBLE,
};

const DESKTOP: &str = "myelin-tests-";

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The name of a desktop or a window station.
fn name_of(object: HANDLE) -> String {
    let mut name = [0u16; 200];
    // SAFETY: the buffer lives here and its size goes with it.
    unsafe { GetUserObjectInformationW(object, UOI_NAME, Some(name.as_mut_ptr().cast()), 400, None) }
        .expect("its name");
    let long = name.iter().position(|c| *c == 0).unwrap_or(name.len());
    String::from_utf16_lossy(&name[..long])
}

fn is_hidden() -> bool {
    // SAFETY: only a number is passed; the desktop of a thread is not to be closed.
    let desktop = unsafe { GetThreadDesktop(GetCurrentThreadId()) }.expect("a desktop");
    name_of(HANDLE(desktop.0)).starts_with(DESKTOP)
}

/// Whether the clipboard here is one of the tests' own. It belongs to a window station, which has many desktops.
pub fn has_own_clipboard() -> bool {
    // SAFETY: nothing is passed; the station of a process is not to be closed.
    let station = unsafe { GetProcessWindowStation() }.expect("a station");
    !name_of(HANDLE(station.0)).eq_ignore_ascii_case("WinSta0")
}

/// Goes on only on a desktop that nobody sees. The first test that calls this runs all of them there and ends with
/// their result.
pub fn hidden() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if !is_hidden() {
            process::exit(run_hidden(false));
        }
        end_what_hangs();
    });
    Running::begin(false);
    PATIENT.set(false); // a thread can have had another test before
}

/// The same for a test beside which no other of its test program may run, as what it does reaches their programs too.
#[track_caller]
pub fn hidden_alone() {
    if is_hidden() {
        Running::begin(true);
    }
    hidden();
}

/// The same for a test that minimizes a window. Only one does so at a time, and it has patience: minimizing waits for
/// Windows' window manager, which may be busy for seconds with the windows of others.
#[track_caller]
pub fn hidden_to_minimize() {
    hidden();
    turn::take();
    PATIENT.set(true);
}

thread_local! {
    /// Whether this test waits longer than others for an answer. It goes on as soon as there is one.
    static PATIENT: Cell<bool> = const { Cell::new(false) };
}

const BUSY: Duration = Duration::from_secs(30);

fn patience() -> Duration {
    if PATIENT.get() {
        BUSY
    } else {
        Duration::from_secs(10)
    }
}

/// The same with a clipboard of the tests' own. All tests of a file call either this one or `hidden`. Windows calls no
/// window visible here, so `is_visible` asks the window for its own style.
pub fn hidden_with_clipboard() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if !(is_hidden() && has_own_clipboard()) {
            process::exit(run_hidden(true));
        }
        end_what_hangs();
    });
    Running::begin(false);
}

/// No test takes this long, also when the computer is busy: one that does waits for something that never comes.
const LONGEST: Duration = Duration::from_secs(240);

/// The tests that have begun and not ended, and when they began.
static RUNNING: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

fn running() -> std::sync::MutexGuard<'static, Vec<(String, Instant)>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Held by every test, by one that runs alone for itself.
static BESIDE: RwLock<()> = RwLock::new(());

enum Beside {
    Others(#[allow(dead_code)] RwLockReadGuard<'static, ()>),
    Nobody(#[allow(dead_code)] RwLockWriteGuard<'static, ()>),
}

/// A test, until its thread ends.
struct Running(String, Beside);

thread_local! {
    static HERE: RefCell<Option<Running>> = const { RefCell::new(None) };
}

/// Whether no other test runs beside this one. One that runs on the first thread has none beside it.
pub fn is_alone() -> bool {
    HERE.with_borrow(|here| here.as_ref().is_none_or(|test| matches!(test.1, Beside::Nobody(_))))
}

impl Running {
    /// The programs without the harness of Rust have no test of their own thread, and are left alone: what is done with
    /// the real mouse must not end halfway.
    #[track_caller]
    fn begin(alone: bool) {
        let Some(name) = thread::current().name().filter(|name| *name != "main").map(str::to_owned) else { return };
        HERE.with_borrow_mut(|here| {
            if here.is_none() {
                let beside = if alone {
                    Beside::Nobody(BESIDE.write().unwrap_or_else(PoisonError::into_inner))
                } else {
                    Beside::Others(BESIDE.read().unwrap_or_else(PoisonError::into_inner))
                };
                // Not before its turn came: only what it does itself can hang.
                running().push((name.clone(), Instant::now()));
                *here = Some(Self(name, beside));
            }
        });
        assert!(!alone || is_alone(), "a test that runs alone begins with that");
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        running().retain(|(name, _)| *name != self.0);
    }
}

/// Ends all tests of this program as soon as one of them hangs, and says which ones had not ended.
fn end_what_hangs() {
    thread::spawn(|| loop {
        thread::sleep(Duration::from_secs(1));
        let running = running();
        if running.iter().any(|(_, begun)| begun.elapsed() > LONGEST) {
            let all: Vec<_> =
                running.iter().map(|(name, begun)| format!("{name}, {} s", begun.elapsed().as_secs())).collect();
            // Not `eprintln`, which the harness keeps for the test that began this thread.
            let _ =
                writeln!(std::io::stderr(), "ended: a test never comes to its end. Still running: {}", all.join("; "));
            process::exit(1);
        }
    });
}

/// A job whose processes end with its last handle, so with this process at the latest.
pub fn new_job() -> HANDLE {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: the structure lives here and its size goes with it.
    unsafe {
        let job = CreateJobObjectW(None, None).expect("a job");
        let size = size_of_val(&limits) as u32;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size)
            .expect("the job ends with this process");
        job
    }
}

fn run_hidden(own_clipboard: bool) -> i32 {
    let desktop = format!("{DESKTOP}{}", process::id());
    let quoted: Vec<String> = env::args().map(|a| format!("\"{a}\"")).collect();
    let mut line = wide(&quoted.join(" "));
    // SAFETY: every text has a zero at its end, every structure knows its size, and all of them live until the calls
    // return. The desktop and the job are held until this process ends.
    unsafe {
        const ALL: u32 = 0x1000_0000;
        let mut name = wide(&desktop);
        // A desktop is made in the station this process has at that moment.
        let before = GetProcessWindowStation().expect("a station");
        if own_clipboard {
            let station =
                CreateWindowStationW(None, 0, ALL, None).expect("the station that all tests of this sign-in share");
            SetProcessWindowStation(station).expect("the station");
            name = wide(&format!("{}\\{desktop}", name_of(HANDLE(station.0))));
        }
        let made = CreateDesktopW(PCWSTR(wide(&desktop).as_ptr()), None, None, DESKTOP_CONTROL_FLAGS(0), ALL, None);
        SetProcessWindowStation(before).expect("the station of before");
        let _desktop = made.expect("a desktop of its own");
        let job = new_job();
        let start = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(name.as_mut_ptr()),
            ..Default::default()
        };
        let mut made = PROCESS_INFORMATION::default();
        CreateProcessW(
            None,
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            true,
            CREATE_SUSPENDED,
            None,
            None,
            &start,
            &mut made,
        )
        .expect("the tests start again");
        AssignProcessToJobObject(job, made.hProcess).expect("they are in the job");
        ResumeThread(made.hThread);
        // This process stays where the person works, and looks that nothing of the tests comes there.
        while WaitForSingleObject(made.hProcess, 50) == WAIT_TIMEOUT {
            if let Some(what) = watcher::seen_here(job) {
                let _ = writeln!(std::io::stderr(), "ended: the tests came to the person at the computer: {what}");
                let _ = TerminateJobObject(job, 1);
                return 1;
            }
        }
        let mut code = 1;
        GetExitCodeProcess(made.hProcess, &mut code).expect("a result");
        let _ = CloseHandle(made.hProcess);
        code as i32
    }
}

/// Asks again and again until it is so.
#[track_caller]
pub fn until<T>(what: &str, mut test: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + patience();
    loop {
        if let Some(got) = test() {
            return got;
        }
        assert!(Instant::now() < end, "waited in vain: {what}");
        thread::sleep(Duration::from_millis(3));
    }
}

#[track_caller]
pub fn until_so(what: &str, mut test: impl FnMut() -> bool) {
    until(what, || test().then_some(()));
}

/// What a test build can be told to pretend; the numbers are those of `frame/pretend.rs`.
#[derive(Debug, Clone, Copy)]
pub enum Pretend {
    Scale(u32),
    Light,
    Dark,
    Contrast,
    Connection(Connection),
    /// In the main window or, with `true`, on the page.
    Pointer(bool, i32, i32),
    /// It left the main window or, with `true`, the page. Windows tells this after the first move in the next window.
    PointerGone(bool),
    Confirmed,
    Failed,
    Question,
    /// Windows sends something while the state is held, with this theme; answers 1 when it was put off.
    InTheMiddle(bool),
    Notices,
    /// Those of them that say that something failed.
    Failures,
    HasFont,
    IsDark,
    /// The keyboard goes to the control with this number, which `Reader::number` gives. UI Automation itself needs two
    /// seconds for that in a window that is not in front.
    Focus(i32),
    /// A mouse that has nothing for this screen, counted from 0.
    Without(isize),
    /// Its upper right corner on the screen.
    TrayMenu(i32, i32),
    EndInTheMiddle,
}

#[derive(Debug, Clone, Copy)]
pub enum Connection {
    Looking,
    Ready,
    NoMouse,
    Asleep,
    Synapse,
    Lost,
}

const PRETEND: u32 = WM_APP + 3;

/// A data folder that goes with the test.
pub struct Home(PathBuf);

impl Home {
    pub fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let folder = env::temp_dir().join(format!("myelin-test-{}-{number}", process::id()));
        fs::create_dir_all(&folder).expect("a folder for the test");
        Self(folder)
    }

    pub fn settings(&self) -> PathBuf {
        self.0.join("Myelin Mouse").join("settings.ini")
    }

    pub fn remember(&self, lines: &str) {
        fs::create_dir_all(self.settings().parent().expect("a folder")).expect("a folder for the settings");
        fs::write(self.settings(), lines).expect("the settings");
    }

    pub fn path(&self) -> &PathBuf {
        &self.0
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        // The program may hold the folder for a moment after its end.
        let mut last = Ok(());
        for _ in 0..50 {
            last = fs::remove_dir_all(&self.0);
            if last.is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let why = format!("left behind: {}: {last:?}", self.0.display());
        // A second panic would hide the first one.
        if thread::panicking() {
            let _ = writeln!(std::io::stderr(), "{why}");
        } else {
            panic!("{why}");
        }
    }
}

pub struct App {
    pub process: Child,
    pub window: HWND,
    pub hidden: HWND,
    /// It is used as a build for the real mouse has to be, whichever build it is: that one does not tell when it has
    /// dealt with everything, pretends nothing, and knows no words for the mouse.
    pub for_a_trial: bool,
}

/// The program that was built with these tests, once it was seen that it cannot reach a real mouse.
pub fn program() -> &'static str {
    const PROGRAM: &str = env!("CARGO_BIN_EXE_MyelinMouse");
    marks::keep(Path::new(PROGRAM));
    PROGRAM
}

/// Starts it and does not wait for a window. The mouse is a recorded one, Windows a pretended one with dark programs.
pub fn start(home: &Home, words: &[&str]) -> Child {
    start_with(home, words, "")
}

/// The first page is the one made for the tests of the frame, unless `words` names the other.
///
/// `outside`: how the mouse and Windows are at the start, in the words of the host's `steer`.
pub fn start_with(home: &Home, words: &[&str], outside: &str) -> Child {
    let page = if words.contains(&"--controls") { None } else { Some("--trial") };
    let words: Vec<&str> = words.iter().copied().chain(page).collect();
    start_this(Path::new(program()), home, &words, outside)
}

/// Another build of the program, which has to hold the recorded mouse too. Its words are only those given here.
///
/// The variable `MYELIN_TESTS_PACE` gives the mouse of every test the times of a real one: `takes 20`. A test that
/// falls only so counts on an answer that comes at once.
pub fn start_this(program: &Path, home: &Home, words: &[&str], outside: &str) -> Child {
    marks::keep(program);
    let pace = env::var("MYELIN_TESTS_PACE").unwrap_or_default();
    Command::new(program)
        .env("MYELIN_RECORDED", format!("light apps off;{pace};{outside}"))
        // On a busy computer a test would come too late for one that goes by itself.
        .env("MYELIN_MESSAGES", "stay")
        .args(words)
        .env("APPDATA", home.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .creation_flags(0)
        .spawn()
        .expect("the program starts")
}

/// Starts it as a shortcut does that asks for a certain window, and gives its number. It ends with the tests at the
/// latest.
pub fn start_shown(home: &Home, show: u16) -> u32 {
    let mut line = wide(&format!("\"{}\" --dark --trial", program()));
    // The surroundings of this program, with another data folder.
    let mut around: Vec<u16> = Vec::new();
    for (name, value) in env::vars().filter(|(name, _)| !name.eq_ignore_ascii_case("APPDATA")) {
        around.extend(wide(&format!("{name}={value}")));
    }
    around.extend(wide(&format!("APPDATA={}", home.path().display())));
    around.push(0);
    let info = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        dwFlags: STARTF_USESHOWWINDOW,
        wShowWindow: show,
        ..Default::default()
    };
    let mut made = PROCESS_INFORMATION::default();
    // SAFETY: the texts have a zero at their end, and like the structures they live until the call returns.
    unsafe {
        CreateProcessW(
            None,
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_UNICODE_ENVIRONMENT,
            Some(around.as_ptr().cast()),
            None,
            &info,
            &mut made,
        )
        .expect("the program starts");
        let _ = CloseHandle(made.hThread);
        let _ = CloseHandle(made.hProcess);
    }
    made.dwProcessId
}

fn pipe_of(process: u32) -> String {
    format!(r"\\.\pipe\MyelinMouse.{process}")
}

#[track_caller]
fn steer(pipe: &str, words: &str) -> String {
    let pipe = until("the pipe", || fs::OpenOptions::new().read(true).write(true).open(pipe).ok());
    (&pipe).write_all(format!("{words}\n").as_bytes()).expect("sent");
    let mut answer = String::new();
    BufReader::new(&pipe).read_line(&mut answer).expect("answered");
    // The pipe of a program that ends meanwhile just ends too.
    assert!(answer.ends_with('\n'), "{words}: the program ended without an answer");
    let answer = answer.trim_end().to_owned();
    assert!(!answer.starts_with("error"), "{words}: {answer}");
    answer
}

/// The windows of a process with this class, seen or not.
pub fn windows_of(process: u32, class: &str) -> Vec<HWND> {
    struct Search<'a> {
        process: u32,
        class: &'a str,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn each(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: the number is the address of the search below, which lives until EnumWindows returns.
        let search = unsafe { &mut *(search.0 as *mut Search) };
        let (mut process, mut name) = (0, [0u16; 100]);
        // SAFETY: both live here.
        let long = unsafe {
            GetWindowThreadProcessId(window, Some(&mut process));
            GetClassNameW(window, &mut name)
        };
        if process == search.process && String::from_utf16_lossy(&name[..long as usize]) == search.class {
            search.found.push(window);
        }
        true.into()
    }
    let mut search = Search { process, class, found: Vec::new() };
    // SAFETY: as said in `each`.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut search as isize)) };
    search.found
}

impl App {
    /// With a window, as a person starts it, but without taking the keyboard.
    /// The mouse is found and read.
    #[track_caller]
    pub fn start(home: &Home, words: &[&str]) -> Self {
        Self::start_outside(home, words, "")
    }

    /// The same with another mouse or another Windows around it, in the words of the host's `steer`.
    #[track_caller]
    pub fn start_outside(home: &Home, words: &[&str], outside: &str) -> Self {
        let mut all = vec!["--quiet"];
        all.extend(words);
        let app = Self::of(start_with(home, &all, outside));
        until_so("the mouse is read", || app.is_read());
        app.settle();
        app
    }

    /// The program as it is for a trial: it changes the mouse that is attached to this computer, and of Windows only
    /// what the host pretends. Only `trial.rs` calls this.
    #[cfg(not(feature = "recorded"))]
    pub fn on_the_real_mouse(home: &Home, longest: Duration) -> Self {
        let program = Path::new(env!("CARGO_BIN_EXE_MyelinMouse"));
        let _kept = marks::for_a_trial(program).unwrap_or_else(|why| panic!("{why}"));
        let mut command = Command::new(program);
        command.arg("--quiet").env("APPDATA", home.path()).stdin(Stdio::null()).stdout(Stdio::null());
        let app = Self::of_a_trial(command.spawn().expect("the program starts"));
        app.end_after(longest);
        app
    }

    /// Waits for the window of a program that was started.
    #[track_caller]
    pub fn of(process: Child) -> Self {
        Self::with_its_window(process, false)
    }

    /// The same for one that a trial goes through with.
    #[track_caller]
    pub fn of_a_trial(process: Child) -> Self {
        Self::with_its_window(process, true)
    }

    #[track_caller]
    fn with_its_window(process: Child, for_a_trial: bool) -> Self {
        // From here on it ends with this, also when no window comes.
        let mut app = Self { process, window: HWND::default(), hidden: HWND::default(), for_a_trial };
        let id = app.id();
        app.hidden = until("the hidden window", || windows_of(id, "MyelinMouseHidden").first().copied());
        app.window = until("the window", || app.main_window());
        app.hold(&[]);
        app.settle();
        app
    }

    /// The same for one that was started for the tray and has no window: `window` is its hidden one.
    #[track_caller]
    pub fn in_the_tray(process: Child) -> Self {
        let mut app = Self { process, window: HWND::default(), hidden: HWND::default(), for_a_trial: false };
        let id = app.id();
        app.hidden = until("the hidden window", || windows_of(id, "MyelinMouseHidden").first().copied());
        app.window = app.hidden;
        app.hold(&[]);
        app.settle();
        app
    }

    /// Ends the program after this time if it still runs. One that hangs would keep a question to it waiting for ever,
    /// and the mouse with it.
    pub fn end_after(&self, longest: Duration) {
        let process = self.process.as_handle().try_clone_to_owned().expect("its handle");
        thread::spawn(move || {
            let process = HANDLE(process.as_raw_handle());
            // SAFETY: the handle is this thread's own, and open until it ends.
            unsafe {
                if WaitForSingleObject(process, longest.as_millis() as u32) == WAIT_TIMEOUT {
                    let _ = TerminateProcess(process, 1);
                }
            }
        });
    }

    pub fn id(&self) -> u32 {
        self.process.id()
    }

    pub fn main_window(&self) -> Option<HWND> {
        windows_of(self.id(), "MyelinMouse").into_iter().find(|&w| is_visible(w))
    }

    pub fn features(&self) -> Option<HWND> {
        windows_of(self.id(), "MyelinMouseFeatures").into_iter().find(|&w| is_visible(w))
    }

    /// Windows' own menu while it is open.
    pub fn menu(&self) -> Option<HWND> {
        windows_of(self.id(), "#32768").into_iter().find(|&w| is_visible(w))
    }

    pub fn dialog(&self) -> Option<HWND> {
        windows_of(self.id(), "#32770").into_iter().find(|&w| is_visible(w))
    }

    pub fn tip(&self) -> Option<HWND> {
        windows_of(self.id(), "tooltips_class32").into_iter().find(|&w| is_visible(w))
    }

    pub fn page(&self) -> HWND {
        page_of(self.window)
    }

    /// Tells the recorded mouse or the pretended Windows something, in the words of the host's `steer`.
    #[track_caller]
    pub fn steer(&self, words: &str) -> String {
        assert!(!self.for_a_trial || ["state", "parts"].contains(&words), "the program of a trial knows no {words:?}");
        steer(&pipe_of(self.id()), words)
    }

    /// What the program says of itself, in the words of `frame/asked.rs`.
    #[track_caller]
    pub fn asks(&self, words: &str) -> Json {
        let answer = self.steer(words);
        serde_json::from_str(&answer).unwrap_or_else(|why| panic!("{words}: {why}: {answer}"))
    }

    #[track_caller]
    pub fn state(&self) -> Json {
        self.asks("state")
    }

    /// The mouse was found and everything read from it. It knows its first values long before, and shows them only then.
    #[track_caller]
    pub fn is_read(&self) -> bool {
        let state = self.state();
        state["read"] == true && state["connection"] != "looking"
    }

    /// The same for later, when the program may have no window any more.
    pub fn steering(&self) -> impl Fn(&str) -> String {
        let name = pipe_of(self.id());
        move |words| steer(&name, words)
    }

    /// Windows has other colors now, and tells so.
    fn theme(&self, words: &str) -> isize {
        self.steer(words);
        send(self.hidden, WM_SETTINGCHANGE, 0, 0);
        self.settle();
        0
    }

    pub fn pretend(&self, what: Pretend) -> isize {
        use Pretend as P;
        assert!(!self.for_a_trial, "the program of a trial pretends nothing");
        let messages = |kind: &str| {
            let state = self.state();
            let all = state["messages"].as_array().expect("the messages");
            all.iter().filter(|message| kind.is_empty() || message["kind"] == kind).count() as isize
        };
        let (number, value) = match what {
            // Not pretended but asked.
            P::Notices => return messages(""),
            P::Failures => return messages("failed"),
            P::HasFont => {
                return isize::from(self.state()["font"].as_str().is_some_and(|f| f.starts_with("JetBrains")))
            }
            P::IsDark => return isize::from(self.state()["theme"] == "dark"),
            P::Scale(dpi) => (1, dpi as isize),
            P::Light => return self.theme("light apps on"),
            P::Dark => {
                self.steer("contrast off");
                return self.theme("light apps off");
            }
            P::Contrast => return self.theme("contrast on"),
            P::Connection(connection) => (3, connection as isize),
            P::Pointer(page, x, y) => (5, isize::from(page) << 32 | ((y as u16 as isize) << 16) | x as u16 as isize),
            P::Confirmed => (6, 0),
            P::Failed => (7, 0),
            // These wait for an answer or for the end, so nobody can wait for them.
            P::Question | P::TrayMenu(..) | P::EndInTheMiddle => {
                let (number, value) = match what {
                    P::TrayMenu(x, y) => (15, at(x, y)),
                    P::EndInTheMiddle => (16, 0),
                    _ => (8, 0),
                };
                post(self.hidden, PRETEND, number, value);
                return 0;
            }
            P::InTheMiddle(dark) => (10, isize::from(dark)),
            P::Without(screen) => (19, screen),
            P::PointerGone(page) => (23, isize::from(page)),
            P::Focus(number) => (18, number as isize),
        };
        let answer = send(self.hidden, PRETEND, number, value);
        self.settle();
        answer
    }

    /// Everything that was posted has been dealt with. The program of a trial cannot tell: there every step has to wait
    /// for what comes of it.
    pub fn settle(&self) {
        if self.for_a_trial {
            return;
        }
        // What is dealt with last may post something more.
        for _ in 0..2 {
            let end = Instant::now() + patience();
            loop {
                let waits = send(self.hidden, PRETEND, 17, 0);
                if waits == 0 {
                    break;
                }
                assert!(Instant::now() < end, "the program never comes to rest: {waits:#x}");
                thread::sleep(Duration::from_millis(1));
            }
        }
    }

    /// The keys that the program takes for held from now on. The real keyboard reaches this desktop too, at any moment,
    /// and whoever works here types while the tests run: without this the program would ask it.
    fn hold(&self, keys: &[VIRTUAL_KEY]) {
        let keys: Vec<String> = keys.iter().map(|key| key.0.to_string()).collect();
        steer(&pipe_of(self.id()), &format!("keys {}", keys.join(" ")));
    }

    fn with_keys(&self, held: &[VIRTUAL_KEY], then: impl FnOnce()) {
        // It asks for them when it reads the message, and the program of a trial cannot tell when that was.
        assert!(held.is_empty() || !self.for_a_trial, "a trial holds no key");
        if !held.is_empty() {
            self.hold(held);
        }
        // Windows' own fields and menus ask Windows.
        let mut state = [0u8; 256];
        for key in held {
            state[key.0 as usize] = 0x80;
        }
        // SAFETY: only this thread's input is tied to the program's, for that moment, on a desktop of their own.
        unsafe {
            let theirs = GetWindowThreadProcessId(self.hidden, None);
            let mine = GetCurrentThreadId();
            assert!(AttachThreadInput(mine, theirs, true).as_bool(), "the keys of the program");
            SetKeyboardState(&state).expect("the keys");
            then();
            self.settle();
            SetKeyboardState(&[0; 256]).expect("the keys");
            let _ = AttachThreadInput(mine, theirs, false);
        }
        self.settle();
        if !held.is_empty() {
            self.hold(&[]);
        }
    }

    /// Somebody types beside the test, until this is dropped: modifiers go down and up at no set moment in what Windows
    /// tells the program of the keyboard.
    pub fn somebody_types(&self) -> Typing {
        // SAFETY: only a number is passed.
        let theirs = unsafe { GetWindowThreadProcessId(self.hidden, None) };
        let ends = Arc::new(AtomicBool::new(false));
        let over = Arc::clone(&ends);
        let thread = thread::spawn(move || {
            let mut random = 0x2545_F491_4F6C_DD1D_u64;
            let mut next = |below: u64| {
                random ^= random << 13;
                random ^= random >> 7;
                random ^= random << 17;
                random % below
            };
            while !over.load(Ordering::Relaxed) {
                let mut state = [0u8; 256];
                for keys in [[VK_SHIFT, VK_LSHIFT], [VK_CONTROL, VK_LCONTROL], [VK_MENU, VK_LMENU]] {
                    let is_down = next(2) == 0;
                    keys.iter().for_each(|key| state[key.0 as usize] = if is_down { 0x80 } else { 0 });
                }
                // SAFETY: only this thread's input is tied to the program's, on a desktop of their own.
                unsafe {
                    let mine = GetCurrentThreadId();
                    if !AttachThreadInput(mine, theirs, true).as_bool() {
                        return; // the program has ended
                    }
                    let _ = SetKeyboardState(&state);
                    thread::sleep(Duration::from_millis(1 + next(20)));
                    let _ = AttachThreadInput(mine, theirs, false);
                }
                thread::sleep(Duration::from_millis(next(5)));
            }
        });
        Typing { ends, thread: Some(thread) }
    }

    /// A key, down and up, for whoever has the keyboard in the program.
    pub fn press(&self, key: VIRTUAL_KEY, held: &[VIRTUAL_KEY]) {
        self.press_in(self.focus().unwrap_or(self.window), key, held, false);
        self.lift_key(key);
    }

    /// It comes up, for whoever has the keyboard by now.
    pub fn lift_key(&self, key: VIRTUAL_KEY) {
        // The program may have ended with it.
        let Some(window) = self.focus().or_else(|| is_there(self.window).then_some(self.window)) else { return };
        // SAFETY: only a number is passed.
        let scan = unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) };
        post(window, WM_KEYUP, key.0 as usize, (0xC000_0001 | scan << 16) as i32 as isize);
        self.settle();
    }

    /// The key goes down. `again`: as Windows sends it while it stays down.
    pub fn press_in(&self, window: HWND, key: VIRTUAL_KEY, held: &[VIRTUAL_KEY], again: bool) {
        let system = held.contains(&VK_MENU) || key == VK_F10 || key == VK_MENU;
        // SAFETY: only a number is passed.
        let scan = unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) } as isize;
        let lp = isize::from(again) << 30 | isize::from(held.contains(&VK_MENU)) << 29 | scan << 16 | 1;
        self.with_keys(held, || post(window, if system { WM_SYSKEYDOWN } else { WM_KEYDOWN }, key.0 as usize, lp));
    }

    /// A key by its place on the keyboard, down or up, as Windows sends it. Nothing else is held.
    pub fn stroke(&self, key: VIRTUAL_KEY, place: u16, down: bool) {
        let window = self.focus().unwrap_or(self.window);
        let extended = isize::from(place >= 0xE000) << 24;
        let way = if down { 1 } else { 0xC000_0001u32 as i32 as isize };
        let message = match (down, matches!(key, VK_MENU | VK_F10)) {
            (true, false) => WM_KEYDOWN,
            (true, true) => WM_SYSKEYDOWN,
            (false, false) => WM_KEYUP,
            (false, true) => WM_SYSKEYUP,
        };
        post(window, message, key.0 as usize, isize::from(place as u8) << 16 | extended | way);
        self.settle();
    }

    /// The program ends with it, so nothing more is asked.
    pub fn press_alt_f4(&self) {
        post(self.focus().unwrap_or(self.window), WM_SYSKEYDOWN, VK_F4.0 as usize, 1 << 29 | 0x3E << 16 | 1);
    }

    /// The window of the program that has the keyboard, as Windows sees it.
    pub fn focus(&self) -> Option<HWND> {
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        // SAFETY: the structure knows its size and lives here.
        unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(self.hidden, None), &mut info) }.ok()?;
        Some(info.hwndFocus).filter(|w| !w.is_invalid())
    }

    pub fn down(&self, window: HWND, x: i32, y: i32) {
        post(window, WM_LBUTTONDOWN, 1, at(x, y));
        self.settle();
    }

    pub fn up(&self, window: HWND, x: i32, y: i32) {
        post(window, WM_LBUTTONUP, 0, at(x, y));
        self.settle();
    }

    pub fn click(&self, window: HWND, x: i32, y: i32) {
        self.down(window, x, y);
        self.up(window, x, y);
    }

    pub fn has_ended(&mut self) -> bool {
        self.process.try_wait().expect("the program").is_some()
    }
}

/// See [`App::somebody_types`].
pub struct Typing {
    ends: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for Typing {
    fn drop(&mut self) {
        self.ends.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Everything a program writes until its end.
pub fn said(process: Child) -> String {
    let written = process.wait_with_output().expect("the program");
    String::from_utf8_lossy(&written.stdout).into_owned()
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

pub fn at(x: i32, y: i32) -> isize {
    (y as u16 as isize) << 16 | x as u16 as isize
}

pub fn post(window: HWND, message: u32, wp: usize, lp: isize) {
    // SAFETY: only numbers are passed.
    unsafe { PostMessageW(Some(window), message, WPARAM(wp), LPARAM(lp)) }.expect("the window is there");
}

/// Fails when the program does not answer.
#[track_caller]
pub fn send(window: HWND, message: u32, wp: usize, lp: isize) -> isize {
    // A program that waits for the window manager is one that hangs, as Windows sees it.
    let (how, longest) = if PATIENT.get() { (SMTO_NORMAL, BUSY) } else { (SMTO_ABORTIFHUNG, Duration::from_secs(8)) };
    let (mut answer, begun) = (0usize, Instant::now());
    // SAFETY: only numbers are passed, or a pointer of this process with a message that Windows carries over itself.
    let done = unsafe {
        let longest = longest.as_millis() as u32;
        SendMessageTimeoutW(window, message, WPARAM(wp), LPARAM(lp), how, longest, Some(&mut answer))
    };
    if done.0 == 0 {
        // It says whether the time was over or the window was gone.
        let why = windows::core::Error::from_thread();
        panic!("the program does not answer to {message:#x}, after {:?}: {why:?}", begun.elapsed());
    }
    answer as isize
}

pub fn is_there(window: HWND) -> bool {
    // SAFETY: only a number is passed.
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(window)) }.as_bool()
}

pub fn is_visible(window: HWND) -> bool {
    // SAFETY: only numbers are passed.
    unsafe {
        if has_own_clipboard() {
            return GetWindowLongPtrW(window, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0;
        }
        IsWindowVisible(window).as_bool()
    }
}

pub fn page_of(window: HWND) -> HWND {
    let name = wide("MyelinMousePage");
    // SAFETY: the text has a zero at its end and lives until the call returns.
    unsafe { FindWindowExW(Some(window), None, PCWSTR(name.as_ptr()), None) }.expect("the page")
}

/// Whether it is kept from sight although it is there.
pub fn is_cloaked(window: HWND) -> bool {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    let mut cloaked = 0u32;
    // SAFETY: the number lives here, and its size goes with it.
    unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4) }.expect("the window is there");
    cloaked != 0
}

pub fn title(window: HWND) -> String {
    let mut text = [0u16; 300];
    // SAFETY: the buffer lives here. This one reads the title without asking the window.
    let long = unsafe { windows::Win32::UI::WindowsAndMessaging::InternalGetWindowText(window, &mut text) };
    String::from_utf16_lossy(&text[..long as usize])
}

pub fn place(window: HWND) -> RECT {
    let mut r = RECT::default();
    // SAFETY: the rectangle lives here.
    unsafe { GetWindowRect(window, &mut r) }.expect("the window is there");
    r
}

/// The inside of a window, on the screen.
pub fn inside(window: HWND) -> RECT {
    let (mut r, mut p) = (RECT::default(), POINT::default());
    // SAFETY: both live here.
    unsafe {
        GetClientRect(window, &mut r).expect("the window is there");
        let _ = ClientToScreen(window, &mut p);
    }
    RECT { left: p.x, top: p.y, right: p.x + r.right, bottom: p.y + r.bottom }
}

/// Numbers of a process: GDI objects and windows with their like.
pub fn handles(app: &App) -> (u32, u32) {
    use std::os::windows::io::AsRawHandle as _;
    use windows::Win32::System::Threading::{GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS};
    let process = HANDLE(app.process.as_raw_handle().cast::<c_void>());
    // SAFETY: the handle is the one of the process we started.
    unsafe { (GetGuiResources(process, GR_GDIOBJECTS), GetGuiResources(process, GR_USEROBJECTS)) }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> BOOL;
}

/// How much the processor has done for a process, in its own cycles.
pub fn cycles(app: &App) -> u64 {
    use std::os::windows::io::AsRawHandle as _;
    let process = HANDLE(app.process.as_raw_handle().cast::<c_void>());
    let mut cycles = 0;
    // SAFETY: the handle is the one of the process we started, the number lives here.
    assert!(unsafe { QueryProcessCycleTime(process, &mut cycles) }.as_bool(), "a number");
    cycles
}

/// The memory that belongs to a process alone, in bytes.
pub fn private_memory(app: &App) -> usize {
    use std::os::windows::io::AsRawHandle as _;
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    let process = HANDLE(app.process.as_raw_handle().cast::<c_void>());
    let mut memory = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    // SAFETY: the handle is the one of the process we started; the structure lives here and its size goes with it.
    assert!(unsafe { K32GetProcessMemoryInfo(process, (&raw mut memory).cast(), size) }.as_bool(), "its memory");
    memory.PrivateUsage
}

/// What the thread of the window is in the middle of, as Windows sees it.
pub fn gui(app: &App) -> u32 {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // SAFETY: the structure knows its size and lives here.
    unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(app.hidden, None), &mut info) }.expect("the thread");
    info.flags.0
}

pub fn text(window: HWND) -> String {
    let mut text = [0u16; 300];
    // SAFETY: Windows carries this message over; the buffer lives here.
    let long = send(window, windows::Win32::UI::WindowsAndMessaging::WM_GETTEXT, 300, text.as_mut_ptr() as isize);
    String::from_utf16_lossy(&text[..long as usize])
}

/// The middle of a button of the bar, counted from its right end: 0 is "...", 1 Features, 2 Refresh.
pub fn button(app: &App, from_right: i32) -> (i32, i32) {
    button_in(app.window, from_right)
}

pub fn button_in(window: HWND, from_right: i32) -> (i32, i32) {
    let r = inside(window);
    (r.right - r.left - 6 - 16 - from_right * 34, 20)
}
