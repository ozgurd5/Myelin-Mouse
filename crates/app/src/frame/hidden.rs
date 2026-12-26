//! The hidden window, which lives as long as the program: it hears of the host, of Windows, of the setup, and of a
//! second start. And there is only one program for one data folder.

use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, RECT, WAIT_ABANDONED, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, SendMessageTimeoutW, DBT_DEVNODES_CHANGED,
    PBT_APMRESUMEAUTOMATIC, SMTO_ABORTIFHUNG, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_DEVICECHANGE, WM_DISPLAYCHANGE,
    WM_ENDSESSION, WM_POWERBROADCAST, WM_QUERYENDSESSION, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED,
    WM_TIMER, WM_USER, WS_POPUP,
};

use myelin_host::System;

use super::state::Input;
use super::theme::{Theme, DARK, LIGHT};
use super::win::{self, New};
use super::{frame, Frame};
use crate::controls::node::{Action, What};

const CLASS: PCWSTR = w!("MyelinMouseHidden");
/// The host has something to tell. Many of them count as one.
pub const WAKE: u32 = WM_APP + 1;
/// A second start wants the window; the answer is 1.
const SHOW: u32 = WM_APP + 2;
#[cfg(feature = "recorded")]
pub const PRETEND: u32 = WM_APP + 3;
/// A test asks something; `lp` points to an `Asked`.
#[cfg(any(feature = "recorded", feature = "dev-faults"))]
pub const ASKED: u32 = WM_APP + 5;
/// A screen reader pressed a button.
pub const PRESS: u32 = WM_APP + 4;
/// Longer than the program ever takes to end.
const LONGEST: Duration = Duration::from_secs(15);

/// Held as long as the program runs: whoever has it is the one.
pub struct Only(#[allow(dead_code)] HANDLE);

/// Makes this the one program for this data folder. `None` when there was one already, which shows its window now,
/// unless this start wants none.
pub fn be_the_only(name: &str, quiet: bool) -> Option<Only> {
    let (lock, title) = (win::wide(&format!("Local\\{name}")), win::wide(name));
    // SAFETY: the name has a zero at its end and lives until the call returns.
    let Ok(lock) = (unsafe { CreateMutexW(None, false, PCWSTR(lock.as_ptr())) }) else {
        return Some(Only(HANDLE(std::ptr::null_mut())));
    };
    let end = Instant::now() + LONGEST;
    let mut wait = 0;
    loop {
        // SAFETY: only a handle of our own and a number are passed.
        let got = unsafe { WaitForSingleObject(lock, wait) };
        // The other one ended, however it did, or there was none.
        if got == WAIT_OBJECT_0 || got == WAIT_ABANDONED {
            return Some(Only(lock));
        }
        if quiet {
            return None;
        }
        // It is there, or just starting, or just ending. An ending one is not found any more.
        // SAFETY: the texts have a zero at their end and live until the calls return; the number lives here.
        unsafe {
            if let Ok(window) = FindWindowW(CLASS, PCWSTR(title.as_ptr())) {
                let (mut process, mut answer) = (0u32, 0usize);
                GetWindowThreadProcessId(window, Some(&mut process));
                // Only who has the foreground can give it away, and that is the one that was just started.
                let _ = AllowSetForegroundWindow(process);
                SendMessageTimeoutW(window, SHOW, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 2000, Some(&mut answer));
                if answer == 1 {
                    return None;
                }
            }
        }
        if Instant::now() > end {
            return None;
        }
        wait = 50;
    }
}

/// `name` is what a second start looks for.
pub fn make(name: &str) -> Option<HWND> {
    win::register(CLASS, Some(proc));
    win::create(&New {
        class: CLASS,
        title: name,
        // Not a message-only one: that would not hear what Windows tells everybody.
        style: WS_POPUP,
        extra: WINDOW_EX_STYLE::default(),
        place: Some(RECT::default()),
        parent: None,
        number: 0,
    })
}

/// The colors that Windows wants now, as far as nobody forced others.
pub fn theme_now(system: &dyn System, forced: Option<bool>) -> Theme {
    if system.high_contrast().is_some() {
        return Theme::contrast(win::contrast_colors());
    }
    if forced.unwrap_or_else(|| !system.apps_use_light_theme()) {
        DARK
    } else {
        LIGHT
    }
}

impl Frame {
    /// From now on it hears.
    pub fn listen(&self, window: HWND) {
        self.hidden.set(window);
        #[cfg(any(feature = "recorded", feature = "dev-faults"))]
        super::asked::listen_in(window);
    }

    fn theme_may_have_changed(&self) {
        self.input(Input::Theme(theme_now(&*self.system, self.forced.get())));
    }

    fn hidden_message(&self, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match message {
            WAKE => self.input(Input::Wake),
            PRESS => {
                for (which, id) in self.soon.take() {
                    self.input(Input::Acted(which, Action { id, what: What::Pressed }));
                }
            }
            SHOW => {
                self.open_window(None);
                return Some(LRESULT(1));
            }
            #[cfg(feature = "recorded")]
            PRETEND => return Some(LRESULT(self.pretend(wp.0, lp.0))),
            #[cfg(any(feature = "recorded", feature = "dev-faults"))]
            ASKED => {
                // SAFETY: only `asked` sends this message, from a thread that waits for the answer and holds what the
                // number points to until then.
                self.asked(unsafe { &mut *(lp.0 as *mut super::asked::Asked) });
            }
            // Whatever Windows says has changed: it costs nothing to look, and nothing is done when it is as before.
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
                self.theme_may_have_changed();
                self.to_background(message, wp, lp);
            }
            // A mouse may have come or gone, or the computer was asleep. Windows says it several times in a row.
            WM_DEVICECHANGE | WM_POWERBROADCAST => {
                let news = if message == WM_DEVICECHANGE { DBT_DEVNODES_CHANGED } else { PBT_APMRESUMEAUTOMATIC };
                if wp.0 as u32 == news {
                    self.input(Input::LookNow);
                }
                return Some(LRESULT(1));
            }
            WM_QUERYENDSESSION => return Some(LRESULT(1)),
            WM_ENDSESSION => self.end_session(wp, lp),
            WM_CLOSE => self.input(Input::End(Duration::from_secs(10))),
            _ => return self.to_background(message, wp, lp),
        }
        Some(LRESULT(0))
    }

    /// Everything else is the tray's.
    fn to_background(&self, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        if self.state.try_borrow_mut().is_ok() {
            return self.with(|s| s.tell_background(message, wp, lp)).flatten();
        }
        // In the middle of a change: Windows goes on as with any window, and the tray hears of it afterwards.
        if let Some(lp) = for_later(message, lp) {
            self.input(Input::ToBackground(message, wp, lp));
        }
        None
    }
}

/// What of a message can still be told when it is over; `None` for one that only means something at once. Those of
/// programs, registered ones as that of a new taskbar among them, carry numbers.
fn for_later(message: u32, lp: LPARAM) -> Option<LPARAM> {
    match message {
        // A name that lives no longer than the message.
        WM_SETTINGCHANGE => Some(LPARAM(0)),
        WM_SYSCOLORCHANGE | WM_THEMECHANGED | WM_DISPLAYCHANGE | WM_TIMER | WM_USER.. => Some(lp),
        _ => None,
    }
}

unsafe extern "system" fn proc(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    frame()
        .and_then(|frame| frame.hidden_message(message, wp, lp))
        .unwrap_or_else(|| win::default(window, message, wp, lp))
}
