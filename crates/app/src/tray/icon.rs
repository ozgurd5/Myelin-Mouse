//! The icon beside the clock as Windows has it. Everything the tray asks of Windows itself is in here.
//!
//! Windows can say no: at sign-in the taskbar may not be there yet, or be too busy to answer. Then the program goes on
//! without its icon. It is asked for again when the taskbar tells that it is there, and with the next change of what the
//! icon shows.

use windows::core::w;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NOTIFYICONDATAW, NOTIFYICON_VERSION_4, NOTIFY_ICON_DATA_FLAGS, NOTIFY_ICON_MESSAGE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateIcon, DestroyIcon, RegisterWindowMessageW, HICON, MSGFLT_ALLOW, WM_APP,
};

/// The message in which the taskbar tells what the pointer and the keyboard do with the icon. The numbers before it
/// are the frame's own (`frame/hidden.rs`).
pub const USED: u32 = WM_APP + 6;
/// The number of the icon among those of its window.
const NUMBER: u32 = 1;

/// The message that tells every window of a new taskbar: Explorer started again, or the scale of its screen changed.
pub fn new_taskbar(window: HWND) -> u32 {
    // SAFETY: the text is a literal, and only numbers are passed besides.
    unsafe {
        let message = RegisterWindowMessageW(w!("TaskbarCreated"));
        // Without this a program that runs as administrator does not get it.
        let _ = ChangeWindowMessageFilterEx(window, message, MSGFLT_ALLOW, None);
        message
    }
}

/// The scale of the screen where the clock is, as Windows counts it: 96 for 100%.
pub fn dpi() -> u32 {
    let (mut x, mut y) = (96, 96);
    // SAFETY: both numbers are written to and live here. The first screen always has the point 0, 0.
    unsafe {
        let screen = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x
}

/// A picture as Windows takes it. It goes with this.
struct Picture(HICON);

impl Picture {
    /// Of `size × size` pixels: red, green, blue and how much each covers, row by row.
    fn of(pixels: &[u8], size: u32) -> Option<Self> {
        let side = size as usize;
        if pixels.len() != 4 * side * side {
            return None;
        }
        let colors: Vec<u8> = pixels.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
        // One bit for each pixel that is not there, in rows of whole words. Windows looks at it only where it cannot
        // draw what covers a part.
        let row = side.div_ceil(16) * 2;
        let mut gone = vec![0u8; row * side];
        for (at, _) in pixels.chunks_exact(4).enumerate().filter(|(_, p)| p[3] == 0) {
            let (x, y) = (at % side, at / side);
            gone[y * row + x / 8] |= 0x80 >> (x % 8);
        }
        // SAFETY: both buffers have the size that is told, and Windows copies them.
        let icon = unsafe { CreateIcon(None, size as i32, size as i32, 1, 32, gone.as_ptr(), colors.as_ptr()) };
        icon.ok().map(Self)
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: the icon was made here and nobody else has it: the taskbar makes a copy of its own.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

/// It is beside the clock as long as this lives, if Windows lets it.
pub struct Icon {
    window: HWND,
    pixels: Vec<u8>,
    picture: Option<Picture>,
    tip: String,
    /// Windows has taken it.
    there: bool,
}

impl Icon {
    /// An icon that is not there yet: it comes with the first [`show`](Self::show).
    pub fn new(window: HWND) -> Self {
        Self { window, pixels: Vec::new(), picture: None, tip: String::new(), there: false }
    }

    /// Shows this picture of `size × size` pixels and this tooltip. What is shown already is not sent again.
    pub fn show(&mut self, pixels: Vec<u8>, size: u32, tip: String) {
        let news = self.take(pixels, size, tip);
        if news.0 != 0 && !(self.there && self.ask(NIM_MODIFY, news)) {
            self.come();
        }
    }

    /// The same for a new taskbar, which knows nothing of the icon yet.
    pub fn renew(&mut self, pixels: Vec<u8>, size: u32, tip: String) {
        self.take(pixels, size, tip);
        self.come();
    }

    /// Keeps what is to be shown. What of it is new?
    fn take(&mut self, pixels: Vec<u8>, size: u32, tip: String) -> NOTIFY_ICON_DATA_FLAGS {
        let mut news = NOTIFY_ICON_DATA_FLAGS(0);
        if pixels != self.pixels {
            // When Windows has no room for another one, the last one stays, and the next change tries again.
            if let Some(picture) = Picture::of(&pixels, size) {
                (self.picture, self.pixels) = (Some(picture), pixels);
                news |= NIF_ICON;
            }
        }
        if tip != self.tip {
            self.tip = tip;
            news |= NIF_TIP | NIF_SHOWTIP;
        }
        news
    }

    fn come(&mut self) {
        let all = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        // A taskbar that was too busy to answer may have it all the same, and one whose scale changed still has it.
        self.there = self.ask(NIM_ADD, all) || self.ask(NIM_MODIFY, all);
        if self.there {
            // From then on it tells where on the screen the icon was used, also by the keyboard.
            self.ask(NIM_SETVERSION, NOTIFY_ICON_DATA_FLAGS(0));
        }
    }

    fn ask(&self, what: NOTIFY_ICON_MESSAGE, flags: NOTIFY_ICON_DATA_FLAGS) -> bool {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: NUMBER,
            uFlags: flags,
            uCallbackMessage: USED,
            hIcon: self.picture.as_ref().map(|picture| picture.0).unwrap_or_default(),
            ..Default::default()
        };
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        // The last place stays zero, which ends the text.
        let room = data.szTip.len() - 1;
        for (to, unit) in data.szTip[..room].iter_mut().zip(self.tip.encode_utf16()) {
            *to = unit;
        }
        // SAFETY: the structure knows its size and lives until the call returns, and so does the picture.
        unsafe { Shell_NotifyIconW(what, &data) }.as_bool()
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        // Also when Windows said no: it may have been only too busy to answer.
        self.ask(NIM_DELETE, NOTIFY_ICON_DATA_FLAGS(0));
    }
}
