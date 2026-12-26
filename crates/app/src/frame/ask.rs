//! Windows' own question.

use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::{
    TaskDialogIndirect, TASKDIALOGCONFIG, TASKDIALOG_BUTTON, TDCBF_CANCEL_BUTTON, TDCBF_CLOSE_BUTTON,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_POSITION_RELATIVE_TO_WINDOW,
};
use windows::Win32::UI::WindowsAndMessaging::IDCANCEL;

use super::{win, NAME};

/// The button besides those that say what they do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    /// Nothing happens. The keyboard begins there.
    Cancel,
    /// The program ends. The keyboard begins on the first of the others.
    Close,
}

/// Asks and waits. Which of the buttons was pressed; `None` for the one that says no, for Esc and for the cross.
pub fn ask(owner: Option<HWND>, title: &str, text: &str, buttons: &[String], no: No) -> Option<usize> {
    /// Of the first button; the others follow.
    const FIRST: i32 = 1000;
    let (title, text, name) = (win::wide(title), win::wide(text), win::wide(NAME));
    let words: Vec<Vec<u16>> = buttons.iter().map(|b| win::wide(b)).collect();
    let buttons: Vec<TASKDIALOG_BUTTON> = (FIRST..)
        .zip(&words)
        .map(|(id, text)| TASKDIALOG_BUTTON { nButtonID: id, pszButtonText: PCWSTR(text.as_ptr()) })
        .collect();
    let config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: owner.unwrap_or_default(),
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW,
        dwCommonButtons: if no == No::Cancel { TDCBF_CANCEL_BUTTON } else { TDCBF_CLOSE_BUTTON },
        pszWindowTitle: PCWSTR(name.as_ptr()),
        pszMainInstruction: PCWSTR(title.as_ptr()),
        pszContent: PCWSTR(text.as_ptr()),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        nDefaultButton: if no == No::Cancel { IDCANCEL.0 } else { FIRST },
        ..Default::default()
    };
    let mut chosen = 0;
    // SAFETY: every text and the buttons live until the call returns.
    let asked = unsafe { TaskDialogIndirect(&config, Some(&mut chosen), None, None) };
    asked.ok().and_then(|()| usize::try_from(chosen - FIRST).ok())
}
