//! The tooltip: Windows' own, placed by the program.

use windows::core::PWSTR;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, TOOLTIPS_CLASSW, TTF_ABSOLUTE, TTF_TRACK,
    TTF_TRANSPARENT, TTM_ADDTOOLW, TTM_TRACKACTIVATE, TTM_TRACKPOSITION, TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP,
    TTS_NOANIMATE, TTS_NOFADE, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{WINDOW_STYLE, WM_SETFONT, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP};

use super::draw::{Face, Kit};
use super::win::{self, New};

#[derive(Debug, Default)]
pub struct Tip {
    window: Option<HWND>,
    shown: bool,
}

impl Tip {
    /// Above everything, its middle at `at`, whole on the screen.
    pub fn show(&mut self, owner: HWND, kit: &Kit, dark: bool, text: &str, at: POINT) {
        let mut text = win::wide(text);
        let mut tool = TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_TRACK | TTF_ABSOLUTE | TTF_TRANSPARENT,
            hwnd: owner,
            lpszText: PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        let tool = &raw mut tool as isize;
        if self.window.is_none() {
            let kinds =
                INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_BAR_CLASSES };
            // SAFETY: the structure knows its size and lives here.
            let _ = unsafe { InitCommonControlsEx(&kinds) };
            let style = TTS_NOPREFIX | TTS_ALWAYSTIP | TTS_NOANIMATE | TTS_NOFADE;
            self.window = win::create(&New {
                class: TOOLTIPS_CLASSW,
                title: "",
                style: WS_POPUP | WINDOW_STYLE(style),
                extra: WS_EX_TOPMOST | WS_EX_TRANSPARENT,
                place: Some(RECT::default()),
                parent: Some(owner),
                number: 0,
            });
            let Some(window) = self.window else { return };
            win::send(window, TTM_ADDTOOLW, 0, tool);
        }
        let Some(window) = self.window else { return };
        win::dark_parts(window, dark);
        win::send(window, WM_SETFONT, kit.font(Face::Words).0 as usize, 0);
        win::send(window, TTM_UPDATETIPTEXTW, 0, tool);
        if !self.shown {
            // It knows its size only once it is there: out of sight first.
            win::send(window, TTM_TRACKPOSITION, 0, point(-32000, -32000));
            win::send(window, TTM_TRACKACTIVATE, 1, tool);
        }
        let r = win::place_of(window);
        let (wide, high) = (r.right - r.left, r.bottom - r.top);
        // SAFETY: only numbers are passed.
        let work = win::work_area_of(unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST) });
        let x = (at.x - wide / 2).min(work.right - wide).max(work.left);
        let y = at.y.min(work.bottom - high).max(work.top);
        win::send(window, TTM_TRACKPOSITION, 0, point(x, y));
        self.shown = true;
    }

    pub fn hide(&mut self, owner: HWND) {
        let Some(window) = self.window.filter(|_| self.shown) else { return };
        let tool = TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, hwnd: owner, ..Default::default() };
        win::send(window, TTM_TRACKACTIVATE, 0, &raw const tool as isize);
        self.shown = false;
    }
}

fn point(x: i32, y: i32) -> isize {
    ((y as u16 as u32) << 16 | x as u16 as u32) as i32 as isize
}
