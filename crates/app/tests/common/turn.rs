//! Tests that need something of which there is only one take turns, over all programs and all copies of the project on
//! this computer: whoever minimizes a window, and whoever uses the clipboard of the tests (`copying.rs`).
//!
//! Minimizing waits for Windows' window manager, which serves every desktop and does one thing after the other. While
//! many tests open and close windows, that takes seconds, and several that minimize would add up.

use std::cell::RefCell;
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

use super::wide;

/// Whose turn it is. Windows gives it back when the thread or the program that has it ends, however that happens.
pub struct Turn(HANDLE);

impl Turn {
    /// Waits for it. Everybody in this session of Windows shares it who names it alike.
    pub fn wait(name: &str, longest: Duration) -> Result<Self, String> {
        let whole = wide(&format!("Local\\{name}"));
        // SAFETY: the name has a zero at its end and lives until the call returns.
        let turn = Self(unsafe { CreateMutexW(None, false, PCWSTR(whole.as_ptr())) }.expect("the turn"));
        // SAFETY: the handle is open.
        let got = unsafe { WaitForSingleObject(turn.0, longest.as_millis() as u32) };
        // The one before may have died with it.
        if got == WAIT_OBJECT_0 || got == WAIT_ABANDONED {
            return Ok(turn);
        }
        Err(format!("waited {longest:?} in vain for the turn {name:?}, which another test still has"))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        // SAFETY: the handle is this one's own. A turn stays with the thread that waited for it; one that was not got
        // is not given back, which Windows sees by itself.
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

/// Waits until no other test minimizes, and keeps the turn until this test ends.
#[track_caller]
pub fn take() {
    thread_local! {
        static MINE: RefCell<Option<Turn>> = const { RefCell::new(None) };
    }
    MINE.with_borrow_mut(|mine| {
        if mine.is_none() {
            let turn = Turn::wait("myelin-tests-minimize", Duration::from_secs(300));
            *mine = Some(turn.unwrap_or_else(|why| panic!("{why}")));
        }
    });
}
