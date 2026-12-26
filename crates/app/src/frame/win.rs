//! What the frame asks of Windows, in small safe functions. Handles are only numbers to Windows: one that is not valid
//! any more makes a call fail and nothing else, so none of these asks its caller for more than that.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use windows::core::{w, BOOL, PCSTR, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_CLOAK, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWINDOWATTRIBUTE,
};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, CombineRgn, CreateRectRgn, CreateRectRgnIndirect, DeleteObject, EnumDisplayMonitors, GdiFlush,
    GetMonitorInfoW, InvalidateRect, MonitorFromWindow, RedrawWindow, SetWindowRgn, HDC, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, RDW_ALLCHILDREN, RDW_UPDATENOW, RGN_DIFF,
};
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows::Win32::UI::Controls::SetWindowTheme;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetActiveWindow, GetDoubleClickTime, GetKeyState, MapVirtualKeyW, SetFocus, TrackMouseEvent, MAPVK_VK_TO_VSC_EX,
    TME_HOVER, TME_LEAVE, TRACKMOUSEEVENT, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetForegroundWindow, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    IsIconic, IsWindowVisible, KillTimer, LoadCursorW, LoadIconW, MoveWindow, PostMessageW, RegisterClassExW,
    SendMessageW, SetTimer, SetWindowPos, SetWindowTextW, ShowWindow, SystemParametersInfoW, CW_USEDEFAULT, HMENU,
    IDC_ARROW, SPI_GETCLIENTAREAANIMATION, SPI_GETWHEELSCROLLLINES, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_NCACTIVATE, WNDCLASSEXW, WNDPROC,
};

use super::theme::System;

/// Text as Windows wants it: UTF-16 with a zero at its end.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn instance() -> HINSTANCE {
    // SAFETY: asks for the program itself; no pointer is passed.
    unsafe { GetModuleHandleW(None) }.map(Into::into).unwrap_or_default()
}

/// Makes a kind of window known. `name` is a word that Windows keeps a copy of.
pub fn register(name: PCWSTR, proc: WNDPROC) {
    // SAFETY: `name` is a literal with a zero at its end at every caller, and `proc` lives as long as the program.
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: proc,
            hInstance: instance(),
            hIcon: LoadIconW(Some(instance()), PCWSTR(std::ptr::without_provenance(1))).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: name,
            ..Default::default()
        };
        RegisterClassExW(&class);
    }
}

pub struct New<'a> {
    pub class: PCWSTR,
    pub title: &'a str,
    pub style: WINDOW_STYLE,
    pub extra: WINDOW_EX_STYLE,
    /// `None` leaves it to Windows.
    pub place: Option<RECT>,
    pub parent: Option<HWND>,
    /// The number of a child window among its siblings.
    pub number: usize,
}

/// `None` when Windows has no room for another window.
pub fn create(new: &New) -> Option<HWND> {
    let title = wide(new.title);
    let (left, top, wide, high) = new.place.map_or((CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT), |r| {
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    });
    // SAFETY: both texts live until the call returns, and nothing is passed on to the window.
    unsafe {
        CreateWindowExW(
            new.extra,
            new.class,
            PCWSTR(title.as_ptr()),
            new.style,
            left,
            top,
            wide,
            high,
            new.parent,
            (new.number > 0).then_some(HMENU(new.number as *mut c_void)),
            Some(instance()),
            None,
        )
    }
    .ok()
}

/// What Windows does with a message that the program leaves to it.
pub fn default(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: called with the parameters of a message that this window just got.
    unsafe { DefWindowProcW(window, message, wp, lp) }
}

pub fn post(window: HWND, message: u32, wp: usize, lp: isize) {
    // SAFETY: only numbers are passed at every caller. A window that is gone does not get it, which is right.
    let _ = unsafe { PostMessageW(Some(window), message, WPARAM(wp), LPARAM(lp)) };
}

pub fn send(window: HWND, message: u32, wp: usize, lp: isize) -> isize {
    // SAFETY: a pointer in `lp` points to something that lives until this returns, at every caller.
    unsafe { SendMessageW(window, message, Some(WPARAM(wp)), Some(LPARAM(lp))) }.0
}

/// The same with a limit. `false` when there was no answer by then: the message may still be dealt with later.
#[cfg(any(feature = "recorded", feature = "dev-faults"))]
pub fn send_within(window: HWND, message: u32, wp: usize, lp: isize, longest: Duration) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, SMTO_NORMAL};
    let longest = longest.as_millis().max(1) as u32;
    // SAFETY: what `lp` points to lives until the answer, or for ever when there is none, at the one caller.
    unsafe { SendMessageTimeoutW(window, message, WPARAM(wp), LPARAM(lp), SMTO_NORMAL, longest, None) }.0 != 0
}

/// The number of a message that programs know by its name.
#[cfg(feature = "recorded")]
pub fn registered(name: &str) -> u32 {
    let name = wide(name);
    // SAFETY: the name has a zero at its end and lives until the call returns.
    unsafe { windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(PCWSTR(name.as_ptr())) }
}

/// Puts a text on the clipboard, in the name of this window. `false` when Windows does not let it.
pub fn copy(owner: HWND, text: &str) -> bool {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    // The ends of lines that every program understands.
    let text = wide(&text.replace("\r\n", "\n").replace('\n', "\r\n"));
    // Others look into it for an instant whenever something was copied.
    let opened = (0..10).any(|n| {
        if n > 0 {
            std::thread::sleep(Duration::from_millis(10));
        }
        // SAFETY: only a number is passed.
        unsafe { OpenClipboard(Some(owner)) }.is_ok()
    });
    if !opened {
        return false;
    }
    // SAFETY: the clipboard is ours until it is closed. The memory is as long as the text, is written only while it is
    // locked, and belongs to Windows once it took it.
    unsafe {
        let done = EmptyClipboard().and_then(|()| {
            let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(text.as_slice()))?;
            let to = GlobalLock(memory).cast::<u16>();
            if !to.is_null() {
                to.copy_from_nonoverlapping(text.as_ptr(), text.len());
                // That nobody holds it any more is told as an error without one.
                let _ = GlobalUnlock(memory);
            }
            let given = SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(memory.0)));
            if given.is_err() {
                let _ = GlobalFree(Some(memory));
            }
            given
        });
        let _ = CloseClipboard();
        done.is_ok()
    }
}

pub fn place_of(window: HWND) -> RECT {
    let mut r = RECT::default();
    // SAFETY: the rectangle is written to and lives here.
    let _ = unsafe { GetWindowRect(window, &mut r) };
    r
}

pub fn on_screen(window: HWND, x: i32, y: i32) -> POINT {
    let mut p = POINT { x, y };
    // SAFETY: `p` is written to and lives here.
    let _ = unsafe { ClientToScreen(window, &mut p) };
    p
}

pub fn move_to(window: HWND, r: RECT) {
    // SAFETY: only numbers are passed.
    let _ = unsafe {
        SetWindowPos(window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE)
    };
}

/// As `move_to`, for a child window, which is drawn again at its new place.
pub fn move_child(window: HWND, r: RECT) {
    // SAFETY: only numbers are passed.
    let _ = unsafe { MoveWindow(window, r.left, r.top, r.right - r.left, r.bottom - r.top, true) };
}

/// Leaves this part of a window of this size open: what lies behind it is seen there, and gets what is pressed.
pub fn open_at(window: HWND, size: SIZE, part: Option<RECT>) {
    // SAFETY: only numbers are passed. The part is given back here, the whole belongs to Windows from the last call on,
    // or is given back when that one refuses it.
    unsafe {
        let Some(part) = part else {
            SetWindowRgn(window, None, true);
            return;
        };
        let whole = CreateRectRgn(0, 0, size.cx, size.cy);
        let hole = CreateRectRgnIndirect(&part);
        CombineRgn(Some(whole), Some(whole), Some(hole), RGN_DIFF);
        let _ = DeleteObject(hole.into());
        if SetWindowRgn(window, Some(whole), true) == 0 {
            let _ = DeleteObject(whole.into());
        }
    }
}

pub fn redraw(window: HWND, part: Option<RECT>) {
    // SAFETY: the rectangle lives until the call returns.
    let _ = unsafe { InvalidateRect(Some(window), part.as_ref().map(|r| &raw const *r), false) };
}

/// Windows' clock in milliseconds, which begins at 0 again after 49 days.
pub fn now() -> u32 {
    // SAFETY: no parameters.
    unsafe { windows::Win32::System::SystemInformation::GetTickCount() }
}

/// When the message that is dealt with was made, by the same clock.
pub fn message_time() -> u32 {
    // SAFETY: no parameters.
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetMessageTime() as u32 }
}

pub fn timer(window: HWND, id: usize, after: u32) {
    // SAFETY: without a function of ours: the time comes as a message.
    unsafe { SetTimer(Some(window), id, after, None) };
}

pub fn stop_timer(window: HWND, id: usize) {
    // SAFETY: only numbers are passed.
    let _ = unsafe { KillTimer(Some(window), id) };
}

pub fn focus(window: HWND) {
    // SAFETY: only a number is passed.
    let _ = unsafe { SetFocus(Some(window)) };
}

pub fn hide(window: HWND) {
    // SAFETY: only numbers are passed.
    let _ = unsafe { ShowWindow(window, SW_HIDE) };
}

pub fn is_front(window: HWND) -> bool {
    // SAFETY: no parameters.
    unsafe { GetForegroundWindow() == window }
}

pub fn is_visible(window: HWND) -> bool {
    // SAFETY: only a number is passed.
    unsafe { IsWindowVisible(window) }.as_bool()
}

/// What kind of window it is.
pub fn class_of(window: HWND) -> String {
    let mut name = [0u16; 32];
    // SAFETY: the buffer lives here, and Windows gets its length with it.
    let long = unsafe { windows::Win32::UI::WindowsAndMessaging::GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..long as usize])
}

pub fn is_small(window: HWND) -> bool {
    // SAFETY: only a number is passed.
    unsafe { IsIconic(window) }.as_bool()
}

pub fn set_text(window: HWND, text: &str) {
    let text = wide(text);
    // SAFETY: the text has a zero at its end and lives until the call returns.
    let _ = unsafe { SetWindowTextW(window, PCWSTR(text.as_ptr())) };
}

pub fn text_of(window: HWND) -> String {
    // SAFETY: the buffer lives here and Windows gets its length with it.
    unsafe {
        let mut text = vec![0u16; GetWindowTextLengthW(window) as usize + 1];
        let long = GetWindowTextW(window, &mut text);
        String::from_utf16_lossy(&text[..long as usize])
    }
}

/// The keys that a test says are held. Until it says so, the real keyboard counts.
#[cfg(any(feature = "recorded", feature = "dev-faults"))]
static HELD: std::sync::Mutex<Option<Vec<u16>>> = std::sync::Mutex::new(None);

/// From now on these keys are held and no others, whatever the real keyboard does; with `None` that counts again.
#[cfg(any(feature = "recorded", feature = "dev-faults"))]
pub fn hold(keys: Option<Vec<u16>>) {
    *HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = keys;
}

pub fn is_held(key: VIRTUAL_KEY) -> bool {
    #[cfg(any(feature = "recorded", feature = "dev-faults"))]
    if let Some(held) = &*HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner) {
        return held.contains(&key.0);
    }
    // SAFETY: only a number is passed.
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

/// The places of `Ctrl`, `Shift`, `Alt` and `Win` that are down, the left ones and the right ones.
pub fn modifiers_held() -> Vec<u16> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN,
    };
    let all = [VK_LCONTROL, VK_RCONTROL, VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN];
    all.into_iter().filter(|&key| is_held(key)).map(place_of_key).collect()
}

/// Where a key is on the keyboard: its scan code, and `0xE000` with it for an extended one.
pub fn place_of_key(key: VIRTUAL_KEY) -> u16 {
    // SAFETY: only a number is passed.
    unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC_EX) as u16 }
}

/// The lines that a step of the wheel moves, as it is set in Windows; `None` for a whole page.
pub fn wheel_lines() -> Option<i32> {
    let mut lines = 3u32;
    // SAFETY: the number is written to and lives here.
    let _ =
        unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some((&raw mut lines).cast()), Default::default()) };
    i32::try_from(lines).ok()
}

/// Whether whoever uses this computer lets things in windows move.
#[cfg_attr(feature = "recorded", expect(dead_code, reason = "a test says it"))]
pub fn moves() -> bool {
    let mut moves = BOOL(1);
    // SAFETY: the number is written to and lives here.
    let _ = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut moves).cast()), Default::default())
    };
    moves.as_bool()
}

/// The time after which Windows' own tooltips come, in milliseconds.
pub fn hover_time() -> u32 {
    // SAFETY: no parameters.
    unsafe { GetDoubleClickTime() }
}

/// Asks to be told when the pointer rests, and when it leaves.
pub fn track(window: HWND) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE | TME_HOVER,
        hwndTrack: window,
        dwHoverTime: hover_time(),
    };
    // SAFETY: the structure is filled in and lives until the call returns.
    let _ = unsafe { TrackMouseEvent(&mut track) };
}

/// The part of the window's screen that the taskbar leaves free.
pub fn work_area(window: HWND) -> RECT {
    // SAFETY: only numbers are passed.
    work_area_of(unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) })
}

pub fn work_area_of(screen: HMONITOR) -> RECT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: the structure knows its size and lives here.
    let _ = unsafe { GetMonitorInfoW(screen, &mut info) };
    info.rcWork
}

/// Puts a window where it is wanted, moved and made smaller as far as it must be to stay whole on that screen.
pub fn place_whole(window: HWND, left: i32, top: i32, size: SIZE, work: RECT) {
    let wide = size.cx.min(work.right - work.left);
    let high = size.cy.min(work.bottom - work.top);
    let left = left.min(work.right - wide).max(work.left);
    let top = top.min(work.bottom - high).max(work.top);
    move_to(window, RECT { left, top, right: left + wide, bottom: top + high });
}

fn attribute(window: HWND, which: DWMWINDOWATTRIBUTE, on: bool) {
    let on = BOOL::from(on);
    // SAFETY: the value lives until the call returns, and its size goes with it.
    let _ = unsafe { DwmSetWindowAttribute(window, which, (&raw const on).cast(), size_of::<BOOL>() as u32) };
}

/// Appear and vanish at once.
pub fn no_animation(window: HWND) {
    attribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, true);
}

/// Shows a window that nobody sees until its first picture is drawn: before that parts of it are white, whatever its
/// colors.
pub fn show_drawn(window: HWND, show: impl FnOnce()) {
    attribute(window, DWMWA_CLOAK, true);
    show();
    draw_now(window);
    attribute(window, DWMWA_CLOAK, false);
}

pub fn draw_now(window: HWND) {
    // SAFETY: only numbers are passed.
    unsafe {
        let _ = RedrawWindow(Some(window), None, None, RDW_UPDATENOW | RDW_ALLCHILDREN);
        let _ = GdiFlush();
    }
}

/// The title bar, dark or light.
pub fn dark_title(window: HWND, dark: bool) {
    attribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, dark);
    if is_visible(window) {
        // Windows 10 draws the title in its new color only when the window becomes active or not.
        // SAFETY: no parameters.
        let active = is_front(window) && unsafe { GetActiveWindow() } == window;
        send(window, WM_NCACTIVATE, usize::from(!active), 0);
        send(window, WM_NCACTIVATE, usize::from(active), 0);
    }
}

/// Scroll bars, tooltips and fields, dark or light.
pub fn dark_parts(window: HWND, dark: bool) {
    let name = if dark { w!("DarkMode_Explorer") } else { w!("Explorer") };
    // SAFETY: the names are literals.
    let _ = unsafe { SetWindowTheme(window, name, None) };
}

/// What Windows was last told, for the tests: a menu on their desktop can't be looked at.
#[cfg(any(feature = "recorded", feature = "dev-faults"))]
pub static MENUS_ARE_DARK: AtomicBool = AtomicBool::new(false);

/// Menus, dark or light, the window's own too. Windows has this for its own programs, under numbers only; without them
/// they stay light. Nothing is loaded as long as everything is light.
pub fn dark_menus(dark: bool) {
    type Prefer = unsafe extern "system" fn(i32) -> i32;
    type Flush = unsafe extern "system" fn();
    static FOUND: OnceLock<Option<(Prefer, Flush)>> = OnceLock::new();
    static ARE_DARK: AtomicBool = AtomicBool::new(false);
    // Only when it changes, and never while a menu opens: Windows would forget how to draw the one that is coming.
    if ARE_DARK.swap(dark, Ordering::Relaxed) == dark {
        return;
    }
    // SAFETY: from build 18362 on, uxtheme.dll has these two functions under the numbers 135 and 136, with these
    // parameters.
    let found = FOUND.get_or_init(|| unsafe {
        if !windows_is_at_least(18_362) {
            return None;
        }
        let ux = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let prefer = GetProcAddress(ux, PCSTR(135 as *const u8))?;
        let flush = GetProcAddress(ux, PCSTR(136 as *const u8))?;
        Some((
            std::mem::transmute::<unsafe extern "system" fn() -> isize, Prefer>(prefer),
            std::mem::transmute::<unsafe extern "system" fn() -> isize, Flush>(flush),
        ))
    });
    if let Some((prefer, flush)) = found {
        // SAFETY: as above. 2 forces dark, 3 forces light.
        unsafe {
            prefer(if dark { 2 } else { 3 });
            flush();
        }
        #[cfg(any(feature = "recorded", feature = "dev-faults"))]
        MENUS_ARE_DARK.store(dark, Ordering::Relaxed);
    }
}

fn windows_is_at_least(build: u32) -> bool {
    use windows::Win32::System::SystemInformation::{
        VerSetConditionMask, VerifyVersionInfoW, OSVERSIONINFOEXW, VER_BUILDNUMBER,
    };
    const GREATER_OR_EQUAL: u8 = 3;
    let mut version = OSVERSIONINFOEXW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOEXW>() as u32,
        dwBuildNumber: build,
        ..Default::default()
    };
    // SAFETY: the structure knows its size and lives here.
    unsafe {
        VerifyVersionInfoW(&mut version, VER_BUILDNUMBER, VerSetConditionMask(0, VER_BUILDNUMBER, GREATER_OR_EQUAL))
    }
    .is_ok()
}

/// The colors of Windows' high contrast.
#[cfg(not(feature = "recorded"))]
pub fn contrast_colors() -> System {
    use windows::Win32::Graphics::Gdi::{
        GetSysColor, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT, COLOR_WINDOW,
        COLOR_WINDOWTEXT, SYS_COLOR_INDEX,
    };
    let color = |which: SYS_COLOR_INDEX| {
        // SAFETY: only a number is passed.
        let c = unsafe { GetSysColor(which) };
        (c & 255) << 16 | c & 0xFF00 | (c >> 16) & 255
    };
    System {
        window: color(COLOR_WINDOW),
        text: color(COLOR_WINDOWTEXT),
        highlight: color(COLOR_HIGHLIGHT),
        highlight_text: color(COLOR_HIGHLIGHTTEXT),
        grey: color(COLOR_GRAYTEXT),
        hot: color(COLOR_HOTLIGHT),
    }
}

/// Those of the black theme, whatever the person at the computer has.
#[cfg(feature = "recorded")]
pub fn contrast_colors() -> System {
    super::theme::BLACK
}

/// The free part of every screen: left, top, width and height.
pub fn screens() -> Vec<[i32; 4]> {
    unsafe extern "system" fn each(screen: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
        let r = work_area_of(screen);
        // SAFETY: the number is the address of the list below, which lives until EnumDisplayMonitors returns.
        unsafe { &mut *(found.0 as *mut Vec<[i32; 4]>) }.push([r.left, r.top, r.right - r.left, r.bottom - r.top]);
        true.into()
    }
    let mut found = Vec::new();
    // SAFETY: as said in `each`.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut found as isize)) };
    found
}

/// Until something comes for this thread, or so long at most.
pub fn wait_for_message(within: Duration) {
    use windows::Win32::UI::WindowsAndMessaging::{MsgWaitForMultipleObjects, QS_ALLINPUT};
    // SAFETY: no handles are passed.
    unsafe { MsgWaitForMultipleObjects(None, false, within.as_millis() as u32, QS_ALLINPUT) };
}
