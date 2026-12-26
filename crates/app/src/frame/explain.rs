//! The text behind "?": a small window of its own, so that neither a field nor the edge of the page cuts it. It never
//! takes the keyboard.

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, ValidateRect, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::WindowsAndMessaging::{
    ShowWindow, MA_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

use super::draw::{self, Face, Side};
use super::state::{Input, Which};
use super::win::{self, New};
use super::{frame, Frame};
use crate::controls::node::{Id, Look};
use crate::controls::sizes::{AROUND, EXPLANATION, LINE};

const WM_MOUSELEAVE: u32 = 0x02A3;
/// In units, between "?" and the text.
const BELOW: i32 = 6;

#[derive(Debug, Default)]
pub struct Explanation {
    pub window: Option<HWND>,
    lines: Vec<String>,
}

pub fn register() {
    win::register(w!("MyelinMouseExplanation"), Some(proc));
}

impl Frame {
    /// Shows the text of this "?" below it, or hides what is shown.
    pub(super) fn explain(&self, id: Option<Id>) {
        let wanted = self.read(|s| {
            let main = s.main.as_ref()?;
            let node = main.page.node(id?)?;
            let Look::Help(left) = node.look else { return None };
            let text = node.help.clone()?;
            let px = |units| main.kit.px(units);
            let lines = main.kit.wrapped(&text, px(EXPLANATION) - 2 * px(AROUND.0), Face::Words);
            let wide = lines.iter().map(|line| main.kit.wide(line, Face::Words)).max()? + 2 * px(AROUND.0);
            let high = lines.len() as i32 * px(LINE) + 2 * px(AROUND.1);
            let (r, down, gap) = (node.place, main.page.down, px(BELOW));
            // Of the "?" itself: scrolled out of sight it explains nothing.
            let seen = r.bottom > down && r.top < down + main.page.seen;
            let from = |y: i32| win::on_screen(main.page_window, left, y - down);
            seen.then(|| (main.window, text, lines, wide, high, from(r.bottom + gap), from(r.top - gap)))
        });
        // Showing it sends messages of its own; none of them comes here.
        let Ok(mut explanation) = self.explanation.try_borrow_mut() else { return };
        let Some((owner, text, lines, wide, high, below, above)) = wanted.flatten() else {
            if let Some(window) = explanation.window {
                // SAFETY: only numbers are passed.
                let _ = unsafe { ShowWindow(window, SW_HIDE) };
            }
            return;
        };
        // SAFETY: only a number is passed.
        let work = win::work_area_of(unsafe { MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST) });
        let left = below.x.min(work.right - wide).max(work.left);
        let top = if below.y + high <= work.bottom { below.y } else { (above.y - high).max(work.top) };
        let place = RECT { left, top, right: left + wide, bottom: top + high };
        let window = explanation.window.or_else(|| {
            win::create(&New {
                class: w!("MyelinMouseExplanation"),
                title: "",
                style: WS_POPUP,
                extra: WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                place: Some(place),
                parent: Some(owner),
                number: 0,
            })
        });
        explanation.window = window;
        explanation.lines = lines;
        drop(explanation);
        let Some(window) = window else { return };
        // A screen reader finds the text as its name.
        win::set_text(window, &text);
        win::move_child(window, place);
        win::redraw(window, None);
        // SAFETY: only numbers are passed.
        let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
    }

    fn explanation_message(&self, window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match message {
            WM_PAINT => {
                let drawn = self.read(|s| {
                    let (Some(main), Ok(explanation)) = (&s.main, self.explanation.try_borrow()) else { return };
                    draw::paint(window, &main.kit, 0, |c| {
                        let r = win::place_of(window);
                        let r = RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top };
                        c.fill(r, s.theme.bar);
                        c.edge(r, c.kit.px(1), s.theme.frame);
                        let (left, high) = (c.kit.px(AROUND.0), c.kit.px(LINE));
                        for (n, line) in explanation.lines.iter().enumerate() {
                            let top = c.kit.px(AROUND.1) + n as i32 * high;
                            let place = RECT { left, top, right: r.right, bottom: top + high };
                            c.words(line, place, Side::Left, Face::Words, s.theme.text);
                        }
                    });
                });
                // Drawn or not, it must not be asked for over and over again.
                // SAFETY: only a number is passed.
                let _ = unsafe { ValidateRect(Some(window), None) };
                if drawn.is_none() {
                    self.waiting.borrow_mut().push_back(Input::LayOut);
                }
            }
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_MOUSEACTIVATE => return Some(LRESULT(MA_NOACTIVATE as isize)),
            WM_MOUSEMOVE => {
                win::track(window);
                self.input(Input::OnExplanation(true));
            }
            WM_LBUTTONDOWN => self.input(Input::ExplanationPressed),
            WM_MOUSELEAVE => self.input(Input::OnExplanation(false)),
            WM_MOUSEWHEEL => self.input(Input::Wheel(Which::Page, i32::from((wp.0 >> 16) as i16))),
            _ => return Some(win::default(window, message, wp, lp)),
        }
        Some(LRESULT(0))
    }
}

unsafe extern "system" fn proc(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    frame()
        .and_then(|frame| frame.explanation_message(window, message, wp, lp))
        .unwrap_or_else(|| win::default(window, message, wp, lp))
}
