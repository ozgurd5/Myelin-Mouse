//! Windows' own menu, made from rows.

use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT};
use windows::Win32::Graphics::Gdi::{RedrawWindow, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW};
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, EnumThreadWindows, KillTimer, SetTimer, TrackPopupMenu,
    EVENT_SYSTEM_MENUPOPUPSTART, HMENU, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
    TPM_LEFTALIGN, TPM_NOANIMATION, TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_TOPALIGN, WINEVENT_OUTOFCONTEXT,
};

use super::draw::Side;
use super::win;
use crate::controls::node::Id;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// `None` for a line between groups.
    pub id: Option<Id>,
    pub text: String,
    /// Stands at the right.
    pub key: String,
    pub ticked: bool,
    pub enabled: bool,
    /// A row with rows of its own opens them.
    pub rows: Vec<Row>,
}

impl Row {
    pub fn new(id: Id, text: impl Into<String>) -> Self {
        Self { id: Some(id), text: text.into(), key: String::new(), ticked: false, enabled: true, rows: Vec::new() }
    }

    pub fn line() -> Self {
        Self { id: None, ..Self::new(Id("", 0), "") }
    }
}

/// Longer than Windows takes to fade a menu in.
const FADED: u32 = 250;

/// From now on every menu of this thread is drawn when it opens: those of the program, those in them, and those that
/// Windows opens itself, at the title, a scroll bar or a field. On some computers Windows shows a menu without drawing
/// it, and it stays white until the pointer goes over its rows.
pub fn draw_all() {
    unsafe extern "system" fn opened(_: HWINEVENTHOOK, _: u32, menu: HWND, _: i32, _: i32, _: u32, _: u32) {
        draw(menu);
        // SAFETY: without a window the time comes to the function, which lives as long as the program.
        unsafe { SetTimer(None, 0, FADED, Some(faded)) };
    }
    unsafe extern "system" fn faded(_: HWND, _: u32, timer: usize, _: u32) {
        // SAFETY: only numbers are passed.
        let _ = unsafe { KillTimer(None, timer) };
        unsafe extern "system" fn each(window: HWND, _: LPARAM) -> BOOL {
            if win::is_visible(window) && win::class_of(window) == "#32768" {
                draw(window);
            }
            true.into()
        }
        // SAFETY: the function above is given nothing but handles.
        let _ = unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(each), LPARAM(0)) };
    }
    // SAFETY: the function lives as long as the program, and Windows calls it in this thread, between its messages.
    unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_MENUPOPUPSTART,
            EVENT_SYSTEM_MENUPOPUPSTART,
            None,
            Some(opened),
            GetCurrentProcessId(),
            GetCurrentThreadId(),
            WINEVENT_OUTOFCONTEXT,
        )
    };
}

fn draw(menu: HWND) {
    // SAFETY: only numbers are passed.
    let _ = unsafe { RedrawWindow(Some(menu), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_UPDATENOW) };
}

/// Shows the menu with its upper corner there, on this side of it, and waits. `None` when nothing was chosen.
pub fn choose(owner: HWND, rows: &[Row], at: POINT, side: Side) -> Option<Id> {
    let mut ids = Vec::new();
    let menu = make(rows, &mut ids)?;
    // SAFETY: the menu was made just now and is destroyed right here, with those inside it.
    let chosen = unsafe {
        // Fading in, it could only be drawn afterwards: see `draw_all`.
        let how = TPM_TOPALIGN
            | TPM_RETURNCMD
            | TPM_NOANIMATION
            | if side == Side::Right { TPM_RIGHTALIGN } else { TPM_LEFTALIGN };
        let chosen = TrackPopupMenu(menu, how, at.x, at.y, None, owner, None);
        let _ = DestroyMenu(menu);
        chosen.0
    };
    // They are numbered from 1; 0 is nothing.
    ids.get(usize::try_from(chosen).ok()?.checked_sub(1)?).copied()
}

fn make(rows: &[Row], ids: &mut Vec<Id>) -> Option<HMENU> {
    // SAFETY: every text has a zero at its end and lives until the call that takes it returns; Windows copies it.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for row in rows {
            let Some(id) = row.id else {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                continue;
            };
            // A single & would underline the letter behind it.
            let mut text = row.text.replace('&', "&&");
            if !row.key.is_empty() {
                text = format!("{text}\t{}", row.key);
            }
            let text = win::wide(&text);
            let how =
                if row.ticked { MF_CHECKED } else { MF_UNCHECKED } | if row.enabled { MF_STRING } else { MF_GRAYED };
            if row.rows.is_empty() {
                ids.push(id);
                let _ = AppendMenuW(menu, how, ids.len(), PCWSTR(text.as_ptr()));
            } else {
                let inner = make(&row.rows, ids)?;
                let _ = AppendMenuW(menu, how | MF_POPUP, inner.0 as usize, PCWSTR(text.as_ptr()));
            }
        }
        Some(menu)
    }
}
