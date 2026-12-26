//! A taskbar for a desktop that has none, so that the icon beside the clock can be tried where nobody sees it.
//!
//! `Shell_NotifyIcon` looks for a window of the class `Shell_TrayWnd` on the desktop of whoever calls it, and hands it
//! the icon in a `WM_COPYDATA`. That way is not documented. So the stand-in takes only what looks as it is known, and a
//! test that needs it fails, and does not pass for nothing, should Windows change it.

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_STATE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetIconInfo, GetMessageW, GetWindowThreadProcessId,
    RegisterClassW, RegisterWindowMessageW, HICON, ICONINFO, MSG, WINDOW_EX_STYLE, WM_COPYDATA, WNDCLASSW, WS_POPUP,
};

use super::{post, until};

/// What a program has beside the clock.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Icon {
    window: usize,
    id: u32,
    message: u32,
    version: u32,
    pub tip: String,
    /// Windows shows the tooltip. Without the flag for it, that of an icon of version 4 is never seen.
    pub shows_tip: bool,
    pub hidden: bool,
    /// Its side, and its points from the top left as `0xAARRGGBB`.
    pub side: usize,
    pub points: Vec<u32>,
    /// How often a picture was sent.
    pub drawn: usize,
}

static ICONS: Mutex<Vec<Icon>> = Mutex::new(Vec::new());
/// The programs that get no for an answer.
static REFUSED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn icons() -> MutexGuard<'static, Vec<Icon>> {
    ICONS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The taskbar of this desktop, whoever's it is.
pub fn found() -> Option<HWND> {
    // SAFETY: the text is a constant with a zero at its end.
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.ok()
}

/// Puts one up on the hidden desktop, once for all tests of a program.
pub fn put_up() {
    static UP: OnceLock<()> = OnceLock::new();
    UP.get_or_init(|| {
        assert!(super::is_hidden(), "a taskbar is made only where nobody sees it");
        thread::spawn(run);
        until("the taskbar", found);
    });
}

fn run() {
    // SAFETY: the texts are constants; the class and the window live as long as this thread, which never ends.
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(told),
            hInstance: GetModuleHandleW(None).expect("this program").into(),
            lpszClassName: w!("Shell_TrayWnd"),
            ..Default::default()
        };
        assert!(RegisterClassW(&class) != 0, "the class of a taskbar");
        let (name, style) = (class.lpszClassName, WINDOW_EX_STYLE(0));
        CreateWindowExW(style, name, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(class.hInstance), None).expect("it");
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn told(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if message != WM_COPYDATA {
        // SAFETY: handed on as it came.
        return unsafe { DefWindowProcW(window, message, wp, lp) };
    }
    // SAFETY: with this message Windows gives a structure and its bytes, which stay until the answer.
    let bytes = unsafe {
        let data = &*(lp.0 as *const COPYDATASTRUCT);
        if data.dwData != 1 || data.lpData.is_null() {
            return LRESULT(0);
        }
        std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize)
    };
    LRESULT(taken(bytes).is_some().into())
}

/// Takes what `Shell_NotifyIcon` sends: a mark, what to do, and a `NOTIFYICONDATAW` with handles of 32 bits, whatever the
/// program is. `None`: it is not as it is known, or there is no such icon.
fn taken(bytes: &[u8]) -> Option<()> {
    const MARK: u32 = 0x3475_3423;
    let number = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let text = |at: usize, long: usize| {
        let units: Vec<u16> =
            bytes.get(at..at + long * 2)?.chunks(2).map(|two| u16::from_le_bytes([two[0], two[1]])).collect();
        Some(String::from_utf16_lossy(units.split(|unit| *unit == 0).next()?))
    };
    if number(0)? != MARK {
        return None;
    }
    let (what, window, id, flags) = (number(4)?, number(12)? as usize, number(16)?, number(20)?);
    if REFUSED.lock().unwrap_or_else(PoisonError::into_inner).contains(&owner(window)) {
        return None;
    }
    let mut icons = icons();
    let at = icons.iter().position(|icon| (icon.window, icon.id) == (window, id));
    match (what, at) {
        (what, None) if what == NIM_ADD.0 => icons.push(Icon { window, id, ..Icon::default() }),
        (what, Some(at)) if what == NIM_DELETE.0 => {
            icons.remove(at);
            return Some(());
        }
        (what, Some(at)) if what == NIM_SETVERSION.0 => {
            icons[at].version = number(808)?;
            return Some(());
        }
        (what, Some(_)) if what == NIM_MODIFY.0 => {}
        _ => return None,
    }
    let icon = match at {
        Some(at) => &mut icons[at],
        None => icons.last_mut()?,
    };
    if flags & NIF_MESSAGE.0 != 0 {
        icon.message = number(24)?;
    }
    if flags & NIF_ICON.0 != 0 {
        (icon.side, icon.points) = picture(HICON(number(28)? as usize as *mut _))?;
        icon.drawn += 1;
    }
    if flags & NIF_TIP.0 != 0 {
        icon.tip = text(32, 128)?;
        icon.shows_tip = flags & NIF_SHOWTIP.0 != 0;
    }
    if flags & NIF_STATE.0 != 0 && number(292)? & 1 != 0 {
        icon.hidden = number(288)? & 1 != 0;
    }
    Some(())
}

/// The points of an icon of another program. It may throw its icon away once it has its answer, so they are taken before.
fn picture(icon: HICON) -> Option<(usize, Vec<u32>)> {
    // SAFETY: every structure and buffer lives here and has the size that is told; what Windows gives is given back.
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let screen = GetDC(None);
        let mut head = BITMAPINFO::default();
        head.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        // Asked without a buffer, it tells the size.
        let asked = GetDIBits(screen, info.hbmColor, 0, 0, None, &mut head, DIB_RGB_COLORS);
        let (wide, high) = (head.bmiHeader.biWidth, head.bmiHeader.biHeight.abs());
        let mut points = vec![0u32; (wide * high) as usize];
        head = BITMAPINFO::default();
        head.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: wide,
            biHeight: -high,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let to = Some(points.as_mut_ptr().cast());
        let lines = GetDIBits(screen, info.hbmColor, 0, high as u32, to, &mut head, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        (asked != 0 && lines == high && wide == high).then_some((wide as usize, points))
    }
}

/// From now on this program is refused whatever it asks, as at sign-in while the taskbar is too busy; or no longer.
pub fn refuse(process: u32, on: bool) {
    let mut refused = REFUSED.lock().unwrap_or_else(PoisonError::into_inner);
    refused.retain(|&other| other != process);
    if on {
        refused.push(process);
    }
}

/// The icon of this program, if it has one.
pub fn icon_of(process: u32) -> Option<Icon> {
    icons().iter().find(|icon| owner(icon.window) == process).cloned()
}

fn owner(window: usize) -> u32 {
    let mut process = 0;
    // SAFETY: only a number is passed, and the other one lives here.
    unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut process)) };
    process
}

impl Icon {
    /// Tells the program what the pointer does with its icon, as Windows does: `WM_LBUTTONUP`, `WM_CONTEXTMENU`.
    pub fn tell(&self, event: u32, x: i32, y: i32) {
        let place = super::at(x, y);
        let window = HWND(self.window as *mut _);
        if self.version >= 4 {
            post(window, self.message, place as usize, (self.id << 16 | event) as isize);
        } else {
            post(window, self.message, self.id as usize, event as isize);
        }
    }
}

/// The taskbar has gone and come back: it knows no icon any more, and tells this window so.
pub fn comes_back(window: HWND, process: u32) {
    icons().retain(|icon| owner(icon.window) != process);
    // SAFETY: the text is a constant.
    let created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    post(window, created, 0, 0);
}
