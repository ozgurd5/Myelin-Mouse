//! What Windows itself draws for the program: menus and questions. They are not among the parts of the window.

use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_RETURN, VK_RIGHT};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetMenuItemCount, GetMenuState, GetMenuStringW, GetSubMenu, HMENU, IDCANCEL, MF_BYPOSITION,
    MF_CHECKED, MF_GRAYED, MF_HILITE, MF_POPUP, MF_SEPARATOR, WM_CANCELMODE,
};

use super::reader::{name, role, Reader};
use super::*;

/// The open menu of the program, also that of the tray.
pub struct Menu<'a> {
    app: &'a App,
    window: HWND,
    menu: HMENU,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MenuRow {
    pub text: String,
    /// Shown at the right.
    pub key: String,
    pub ticked: bool,
    pub grey: bool,
}

/// How a row is: Windows' `MF_` bits.
#[track_caller]
fn state_of(menu: HMENU, at: u32) -> u32 {
    // SAFETY: only numbers are passed, and Windows knows whether there is such a menu.
    let state = unsafe { GetMenuState(menu, at, MF_BYPOSITION) };
    // With every bit set it would pass for each state there is.
    assert_ne!(state, u32::MAX, "the menu is gone, or has no row {at}");
    state
}

/// Every row with its number in the menu, without the lines between them.
#[track_caller]
fn rows_of(menu: HMENU) -> Vec<(u32, MenuRow)> {
    // SAFETY: Windows knows whether there is such a menu, and the buffer lives here.
    unsafe {
        let count = u32::try_from(GetMenuItemCount(Some(menu))).expect("the menu is gone");
        let state = |i| state_of(menu, i);
        // Of a row with rows of its own the higher byte is their number.
        let is_line = |i| state(i) & MF_SEPARATOR.0 != 0 && state(i) & MF_POPUP.0 == 0;
        (0..count)
            .filter(|&i| !is_line(i))
            .map(|i| {
                let mut buffer = [0u16; 300];
                let long = GetMenuStringW(menu, i, Some(&mut buffer), MF_BYPOSITION);
                let whole = String::from_utf16_lossy(&buffer[..long as usize]);
                let (text, key) = whole.split_once('\t').unwrap_or((&whole, ""));
                // "&&" is how a menu is given one of them.
                let (text, key) = (text.replace("&&", "&"), key.to_owned());
                (i, MenuRow { text, key, ticked: state(i) & MF_CHECKED.0 != 0, grey: state(i) & MF_GRAYED.0 != 0 })
            })
            .collect()
    }
}

impl<'a> Menu<'a> {
    /// The one that is open, as soon as it is.
    #[track_caller]
    pub fn opened(app: &'a App) -> Self {
        const MN_GETHMENU: u32 = 0x01E1;
        let window = until("the menu", || app.menu());
        app.settle();
        // When whoever works here holds the left button at that moment, the menu takes it for held and hears no key until
        // it is let go, which never comes to this desktop. On the edge of the menu it chooses nothing.
        post(window, WM_LBUTTONUP, 0, at(1, 1));
        app.settle();
        Self { app, window, menu: HMENU(send(window, MN_GETHMENU, 0, 0) as *mut _) }
    }

    pub fn rows(&self) -> Vec<MenuRow> {
        rows_of(self.menu).into_iter().map(|(_, row)| row).collect()
    }

    #[track_caller]
    pub fn row(&self, text: &str) -> MenuRow {
        self.rows()
            .into_iter()
            .find(|row| row.text == text)
            .unwrap_or_else(|| panic!("no row {text:?} in {:#?}", self.rows()))
    }

    /// The rows behind the row with this text.
    #[track_caller]
    pub fn rows_in(&self, text: &str) -> Vec<MenuRow> {
        let (_, inner) = self.find(self.menu, text);
        rows_of(inner.unwrap_or_else(|| panic!("{text:?} has no rows of its own"))).into_iter().map(|r| r.1).collect()
    }

    #[track_caller]
    fn find(&self, menu: HMENU, text: &str) -> (u32, Option<HMENU>) {
        let rows = rows_of(menu);
        let row = rows.iter().find(|(_, row)| row.text == text);
        let (at, _) = row.unwrap_or_else(|| panic!("no row {text:?} in {rows:#?}"));
        // SAFETY: the menu is open.
        let inner = unsafe { GetSubMenu(menu, *at as i32) };
        (*at, Some(inner).filter(|inner| !inner.is_invalid()))
    }

    fn press(&self, key: VIRTUAL_KEY) {
        post(self.window, WM_KEYDOWN, key.0 as usize, 1);
        self.app.settle();
    }

    /// Goes to a row with the arrow and takes it with `Enter`; `way` leads through the rows with rows of their own.
    #[track_caller]
    pub fn choose(self, way: &[&str]) {
        let mut menu = self.menu;
        for (depth, text) in way.iter().enumerate() {
            let (at, inner) = self.find(menu, text);
            let is_on = || state_of(menu, at) & MF_HILITE.0 != 0;
            // SAFETY: the menu is open.
            let most = unsafe { GetMenuItemCount(Some(menu)) };
            for _ in 0..=most {
                if !is_on() {
                    self.press(VK_DOWN);
                }
            }
            assert!(is_on(), "the arrows never come to {text:?}");
            if depth + 1 < way.len() {
                menu = inner.unwrap_or_else(|| panic!("{text:?} has no rows of its own"));
                self.press(VK_RIGHT);
            } else {
                let row = rows_of(menu).into_iter().find(|(i, _)| *i == at).expect("still there").1;
                assert!(!row.grey, "{text:?} is grey");
            }
        }
        post(self.window, WM_KEYDOWN, VK_RETURN.0 as usize, 1);
        self.is_gone();
    }

    #[track_caller]
    pub fn close(self) {
        send(self.app.hidden, WM_CANCELMODE, 0, 0);
        if let Some(window) = self.app.main_window() {
            send(window, WM_CANCELMODE, 0, 0);
        }
        self.is_gone();
    }

    #[track_caller]
    fn is_gone(&self) {
        until_so("the menu closed", || self.app.menu().is_none());
        self.app.settle();
        // For a tenth of a second after the program heard of it, a press on its button only closed it.
        thread::sleep(Duration::from_millis(150));
        self.app.settle();
    }
}

/// The open question.
pub struct Question<'a> {
    app: &'a App,
    window: HWND,
}

impl App {
    /// The question, as soon as it is open. While it is, the window behind it takes nothing.
    #[track_caller]
    pub fn question(&self) -> Question<'_> {
        let window = until("the question", || self.dialog());
        until_so("its buttons", || !buttons_of(window).is_empty());
        Question { app: self, window }
    }
}

/// The buttons of a dialog, in order.
fn buttons_of(dialog: HWND) -> Vec<(HWND, String)> {
    unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: the number is the address of the list below, which lives until EnumChildWindows returns.
        let found = unsafe { &mut *(found.0 as *mut Vec<HWND>) };
        found.push(window);
        true.into()
    }
    let mut found: Vec<HWND> = Vec::new();
    // SAFETY: as said in `each`.
    let _ = unsafe { EnumChildWindows(Some(dialog), Some(each), LPARAM(&raw mut found as isize)) };
    let is_button = |window: &HWND| {
        let mut class = [0u16; 30];
        // SAFETY: the buffer lives here.
        let long = unsafe { GetClassNameW(*window, &mut class) };
        String::from_utf16_lossy(&class[..long as usize]) == "Button" && !title(*window).is_empty()
    };
    found.into_iter().filter(is_button).map(|window| (window, title(window).replace('&', ""))).collect()
}

impl Question<'_> {
    pub fn buttons(&self) -> Vec<String> {
        buttons_of(self.window).into_iter().map(|(_, name)| name).collect()
    }

    /// Everything it says, in order, without its buttons.
    pub fn texts(&self) -> Vec<String> {
        use windows::Win32::UI::Accessibility::UIA_TextControlTypeId;
        let reader = Reader::new();
        let texts = reader.all(self.window).into_iter().filter(|part| role(part) == UIA_TextControlTypeId);
        texts.map(|part| name(&part)).filter(|text| !text.is_empty()).collect()
    }

    /// Where the button with this name lies on the screen.
    #[track_caller]
    pub fn place_of(&self, button: &str) -> RECT {
        let buttons = buttons_of(self.window);
        let found = buttons.iter().find(|(_, name)| name == button);
        place(found.unwrap_or_else(|| panic!("no button {button:?} among {:?}", self.buttons())).0)
    }

    /// Presses the button with this name.
    #[track_caller]
    pub fn answer(self, button: &str) {
        let buttons = buttons_of(self.window);
        let found = buttons.iter().find(|(_, name)| name == button);
        let (window, _) = found.unwrap_or_else(|| panic!("no button {button:?} among {:?}", self.buttons()));
        for (message, held) in [(WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)] {
            post(*window, message, held, at(10, 10));
        }
        self.is_gone();
    }

    /// `Esc`, which is always Cancel.
    #[track_caller]
    pub fn cancel(self) {
        post(self.window, windows::Win32::UI::WindowsAndMessaging::WM_COMMAND, IDCANCEL.0 as usize, 0);
        self.is_gone();
    }

    #[track_caller]
    fn is_gone(&self) {
        until_so("the question closed", || self.app.dialog().is_none());
        self.app.settle();
    }
}
