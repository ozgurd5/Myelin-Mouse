//! The frame in the running program: window, bar, list, menu, Features, messages, how it starts and how it ends.

mod common;

use std::thread;
use std::time::{Duration, Instant};

use common::menu::Menu;
use common::picture::Picture;
use common::turn::Turn;
use common::{
    at, button, handles, hidden, hidden_to_minimize, inside, is_cloaked, is_visible, page_of, place, post,
    private_memory, send, start, start_shown, start_with, title, until, until_so, windows_of, App, Connection, Home,
    Pretend,
};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, FillRect, GdiFlush, GetDC, ReleaseDC};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The colors of the dark theme that the pictures are asked for.
const BAR: u32 = 0x2B2D31;
const HOT: u32 = 0x393C41;
const ON: u32 = 0x4B4F56;
const SELECTION: u32 = 0x234F1B;
const ACCENT: u32 = 0x44D62C;
const FRAME: u32 = 0x757C86;

/// The ground of a button of the bar, near its corner.
fn ground(app: &App, from_right: i32) -> u32 {
    let (x, y) = button(app, from_right);
    Picture::of(app.window, false).at(x - 14, y - 13)
}

/// The row of the list that is chosen, from 0.
fn chosen(app: &App) -> i32 {
    let picture = Picture::of(app.window, false);
    let rows: Vec<i32> = (0..6).filter(|i| picture.at(130, 41 + 6 + 28 * i + 4) == SELECTION).collect();
    assert_eq!(rows.len(), 1, "one row is chosen, not {rows:?}, in a picture of {} colors", picture.colors());
    rows[0]
}

fn row(i: i32) -> (i32, i32) {
    (60, 41 + 6 + 28 * i + 14)
}

/// Text, tick, grey or not, of every row of the open menu.
fn menu_rows(app: &App) -> Vec<(String, bool, bool)> {
    const MN_GETHMENU: u32 = 0x01E1;
    let menu = HMENU(send(app.menu().expect("a menu"), MN_GETHMENU, 0, 0) as *mut _);
    // SAFETY: the menu is open and the buffer lives here.
    unsafe {
        (0..GetMenuItemCount(Some(menu)))
            .map(|i| {
                let mut text = [0u16; 200];
                let long = GetMenuStringW(menu, i as u32, Some(&mut text), MF_BYPOSITION);
                let state = GetMenuState(menu, i as u32, MF_BYPOSITION);
                let text = String::from_utf16_lossy(&text[..long as usize]);
                (text, state & MF_CHECKED.0 != 0, state & MF_GRAYED.0 != 0)
            })
            .collect()
    }
}

fn open_menu(app: &App) {
    let (x, y) = button(app, 0);
    post(app.window, WM_LBUTTONDOWN, 1, at(x, y));
    until("the menu", || app.menu());
    // While the button is down, a menu takes no keys, and Windows counts that of the real mouse here too.
    app.up(app.window, x, y);
}

fn close_menu(app: &App) {
    send(app.window, WM_CANCELMODE, 0, 0);
    until_so("the menu closed", || app.menu().is_none());
    a_moment();
}

/// For a tenth of a second after a menu closed, a press on its button only closed it.
fn a_moment() {
    thread::sleep(Duration::from_millis(150));
}

#[test]
fn the_title_names_the_mouse_while_one_is_known() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    for (state, name) in [
        (Connection::Ready, true),
        (Connection::Looking, false),
        (Connection::NoMouse, false),
        (Connection::Asleep, false),
        (Connection::Synapse, false),
        (Connection::Lost, true),
    ] {
        app.pretend(Pretend::Connection(state));
        let wanted = if name { "Basilisk V3 X HyperSpeed - Myelin Mouse" } else { "Myelin Mouse" };
        until_so("the title", || title(app.window) == wanted);
        Picture::of(app.window, false).keep(&format!("state-{state:?}"));
    }
}

#[test]
fn it_opens_on_overview_and_the_list_is_moved_in_like_a_list() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    assert_eq!(chosen(&app), 0, "it opens on Overview");
    let (x, y) = row(3);
    app.down(app.window, x, y);
    assert_eq!(chosen(&app), 3, "a press chooses");
    app.up(app.window, x, y);
    for (key, to) in [(VK_DOWN, 4), (VK_END, 5), (VK_DOWN, 5), (VK_UP, 4), (VK_HOME, 0), (VK_UP, 0), (VK_DOWN, 1)] {
        app.press(key, &[]);
        assert_eq!(chosen(&app), to, "after {key:?}");
    }
}

#[test]
fn a_button_acts_on_release_and_shows_what_happens_to_it() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let (x, y) = button(&app, 1);
    assert_eq!(ground(&app, 1), BAR, "at rest");
    app.pretend(Pretend::Pointer(false, x, y));
    assert_eq!(ground(&app, 1), HOT, "under the pointer");
    app.down(app.window, x, y);
    assert_eq!(ground(&app, 1), ON, "pressed");
    assert!(app.features().is_none(), "nothing before it is released");
    app.pretend(Pretend::Pointer(false, x, y + 100));
    assert_eq!(ground(&app, 1), BAR, "dragged away");
    app.up(app.window, x, y + 100);
    assert!(app.features().is_none(), "dragged away it does nothing");

    app.pretend(Pretend::Pointer(false, x, y));
    app.down(app.window, x, y);
    send(app.window, WM_CAPTURECHANGED, 0, 0);
    app.settle();
    assert_ne!(ground(&app, 1), ON, "something took the pointer: not pressed any more");
    app.up(app.window, x, y);
    assert!(app.features().is_none(), "and it does nothing");

    app.click(app.window, x, y);
    until("Features", || app.features());
    let picture = Picture::of(app.window, false);
    assert_eq!(picture.at(x - 14, y - 13), ON, "the button of what is open is marked");
    let sign: Vec<u32> =
        (-8..9).flat_map(|dy| (-8..9).map(move |dx| (dx, dy))).map(|(dx, dy)| picture.at(x + dx, y + dy)).collect();
    assert!(sign.contains(&ACCENT), "in the accent: {sign:06x?}");
    app.click(app.window, x, y);
    until_so("Features closed", || app.features().is_none());

    app.pretend(Pretend::Connection(Connection::NoMouse));
    let (x, y) = button(&app, 2);
    app.pretend(Pretend::Pointer(false, x, y));
    assert_eq!(ground(&app, 2), BAR, "a grey one does not light up");
}

#[test]
fn the_menu_opens_on_press_and_keeps_its_shape() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    // Something that can be undone.
    app.pretend(Pretend::Pointer(false, 1, 1));
    while app.focus() != Some(app.page()) {
        app.press(VK_TAB, &[]);
    }
    app.press(VK_RIGHT, &[]);
    until_so("it is said", || app.pretend(Pretend::Notices) == 1);
    open_menu(&app);
    let (window, menu) = (inside(app.window), place(app.menu().expect("the menu")));
    assert!(menu.top >= window.top + 34 && menu.top <= window.top + 38, "below its button: {menu:?} in {window:?}");
    assert!((window.right - 6 - menu.right).abs() <= 1, "at its right edge: {menu:?} in {window:?}");
    assert_eq!(ground(&app, 0), ON, "its button is marked");
    let ready = menu_rows(&app);
    let texts: Vec<&str> = ready.iter().map(|(text, ..)| text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "Refresh\tF5",
            "",
            "Keep Myelin Mouse in the tray",
            "Start with Windows",
            "Low battery notification",
            "Tray icon",
            "",
            "Undo all changes...",
            "",
            "Features\tF1"
        ],
        "the rows"
    );
    assert!(ready.iter().all(|(text, _, grey)| !grey || text.is_empty()), "all can be used: {ready:?}");
    // The world goes on while it is open.
    app.pretend(Pretend::Connection(Connection::NoMouse));
    assert!(app.menu().is_some());
    close_menu(&app);
    assert_eq!(ground(&app, 0), BAR);

    open_menu(&app);
    let without = menu_rows(&app);
    assert_eq!(without.iter().map(|r| &r.0).collect::<Vec<_>>(), ready.iter().map(|r| &r.0).collect::<Vec<_>>());
    let grey: Vec<&str> = without.iter().filter(|r| r.2 && !r.0.is_empty()).map(|r| r.0.as_str()).collect();
    assert_eq!(grey, ["Refresh\tF5", "Undo all changes..."], "grey, never gone");
    close_menu(&app);
    for state in [Connection::Looking, Connection::Asleep, Connection::Synapse, Connection::Lost] {
        app.pretend(Pretend::Connection(state));
        open_menu(&app);
        assert_eq!(menu_rows(&app), without, "the same in {state:?}");
        close_menu(&app);
    }
    open_menu(&app);
    // The last row, by the keyboard as Windows' menus have it.
    let menu = app.menu().expect("the menu");
    for key in [VK_UP, VK_RETURN] {
        post(menu, WM_KEYDOWN, key.0 as usize, 1);
        app.settle();
    }
    until("Features from the menu", || app.features());
}

#[test]
fn a_press_on_the_button_of_the_open_menu_only_closes_it() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let (x, y) = button(&app, 0);
    open_menu(&app);
    // Made while it is open. Windows closes the menu at a press outside of it, and the press then reaches the button.
    post(app.window, WM_LBUTTONDOWN, 1, at(x, y));
    send(app.window, WM_CANCELMODE, 0, 0);
    until_so("the menu closed", || app.menu().is_none());
    app.settle();
    thread::sleep(Duration::from_millis(200));
    assert!(app.menu().is_none(), "it does not open again");
    open_menu(&app);
    close_menu(&app);
}

#[test]
fn a_ticked_row_stays_ticked() {
    hidden();
    let home = Home::new();
    let mut app = App::start(&home, &[]);
    open_menu(&app);
    let menu = app.menu().expect("the menu");
    for key in [VK_DOWN, VK_DOWN, VK_RETURN] {
        post(menu, WM_KEYDOWN, key.0 as usize, 1);
        app.settle();
    }
    until_so("the menu closed", || app.menu().is_none());
    a_moment();
    open_menu(&app);
    assert!(menu_rows(&app)[2].1, "ticked: {:?}", menu_rows(&app));
    close_menu(&app);
    // Now closing the window leaves the program there, and a second start brings the window back.
    post(app.window, WM_CLOSE, 0, 0);
    until_so("the window is gone", || app.main_window().is_none());
    thread::sleep(Duration::from_millis(200));
    assert!(!app.has_ended(), "it goes on");
    app.settle();
    let mut second = start(&home, &["--quiet"]);
    until_so("the second start ends", || second.try_wait().expect("it").is_some());
    app.window = until("the window again", || app.main_window());
    app.settle();
    assert_eq!(chosen(&app), 0, "on Overview");
}

#[test]
fn everything_follows_the_theme_at_once() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    app.press(VK_F1, &[]);
    let features = until("Features", || app.features());
    for (what, name, back) in
        [(Pretend::Light, "light", 0xFF_FFFF), (Pretend::Contrast, "contrast", 0), (Pretend::Dark, "dark", 0x1E1F22)]
    {
        app.pretend(what);
        assert_eq!(Picture::of(app.window, false).at(200, 700), back, "the window in {name}");
        let picture = Picture::of(features, false);
        assert_eq!(picture.at(5, 5), back, "Features in {name}");
        picture.keep(&format!("features-{name}"));
        Picture::of(features, true).keep(&format!("features-whole-{name}"));
        // The field is a window of Windows' own.
        let field = if name == "dark" { 0x242529 } else { back };
        assert!(Picture::of(app.page(), false).count(field) > 500, "the field in {name}");
        open_menu(&app);
        assert_eq!(app.state()["dark_menus"], name == "dark", "the menu in {name}");
        close_menu(&app);
    }
}

#[test]
fn without_the_font_it_still_opens() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &["--without-font"]);
    assert_eq!(app.pretend(Pretend::HasFont), 1, "from the folder beside the program");
    drop(app);
    let folder = std::path::Path::new(common::program()).parent().expect("a folder");
    let alone = Home::new();
    let copy = alone.path().join("MyelinMouse.exe");
    std::fs::copy(folder.join("MyelinMouse.exe"), &copy).expect("a copy without the folder");
    let process = std::process::Command::new(&copy)
        .args(["--quiet", "--dark", "--without-font"])
        .env("APPDATA", home.path())
        .spawn()
        .expect("it starts");
    let app = App::of(process);
    assert_eq!(app.pretend(Pretend::HasFont), 0, "another font takes its place");
    Picture::of(app.window, false).keep("without-font");
}

#[test]
fn features_opens_and_closes_by_every_way() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let open = |how: &str| until(how, || app.features());
    let closed = |how: &str| until_so(how, || app.features().is_none());
    app.press(VK_F1, &[]);
    let window = open("F1");
    assert_eq!(title(window), "Features");
    let (r, main) = (inside(window), place(app.window));
    assert_eq!((r.right - r.left + 17, r.bottom - r.top), (720, 620), "its size, with the scroll bar");
    let whole = place(window);
    assert!((whole.left + whole.right - main.left - main.right).abs() <= 2, "in the middle of the window");
    app.press_in(window, VK_F1, &[], false);
    closed("F1 from inside");
    app.press(VK_F1, &[]);
    app.press_in(open("F1 again"), VK_ESCAPE, &[], false);
    closed("Esc");
    let (x, y) = button(&app, 1);
    app.click(app.window, x, y);
    let window = open("its button");
    // Given to the window behind, that would come to the front in the middle of a press on the cross or the scroll bar.
    app.settle();
    assert_eq!(app.focus(), Some(window), "it has the keyboard");
    app.click(window, 50, 50);
    app.settle();
    assert_eq!(app.focus(), Some(window), "and keeps it");
    app.click(app.window, x, y);
    closed("its button");
    app.press(VK_F1, &[]);
    post(open("F1"), WM_CLOSE, 0, 0);
    closed("its cross");
    app.settle();
    assert_eq!(app.focus(), Some(app.window), "the keyboard is back");

    // Its smallest size, its keys and its end.
    app.press(VK_F1, &[]);
    let window = open("F1");
    // SAFETY: only numbers are passed.
    unsafe { SetWindowPos(window, None, 0, 0, 100, 100, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) }.expect("smaller");
    app.settle();
    let r = place(window);
    assert_eq!((r.right - r.left, r.bottom - r.top), (460, 240), "its smallest size");
    let top = Picture::of(window, false);
    app.press_in(window, VK_END, &[], false);
    let end = Picture::of(window, false);
    end.keep("features-small-end");
    let differs = (0..200).any(|y| (0..400).any(|x| top.at(x, y) != end.at(x, y)));
    assert!(differs, "End scrolls");
    app.press_in(window, VK_HOME, &[], false);
    let back = Picture::of(window, false);
    top.keep("features-top");
    back.keep("features-back");
    assert!((0..200).all(|y| (0..400).all(|x| top.at(x, y) == back.at(x, y))), "Home scrolls back");
}

#[test]
fn features_leaves_nothing_behind() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let round = || {
        app.press(VK_F1, &[]);
        until("Features", || app.features());
        app.press(VK_F1, &[]);
        until_so("closed", || app.features().is_none());
        app.settle();
    };
    round();
    let before = handles(&app);
    for _ in 0..15 {
        round();
    }
    let after = handles(&app);
    assert!(after.0 <= before.0 + 1 && after.1 <= before.1 + 1, "before {before:?}, after {after:?}");
}

#[test]
fn only_the_keys_of_the_table_do_something() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let before = Picture::of(app.window, false);
    let quiet = |what: &str| {
        assert!(app.features().is_none() && app.dialog().is_none() && app.menu().is_none(), "{what} opens nothing");
        assert!(app.main_window().is_some(), "{what} closes nothing");
    };
    for n in (2..=24u16).filter(|n| ![5, 10].contains(n)) {
        app.press(VIRTUAL_KEY(VK_F1.0 + n - 1), &[]);
        quiet(&format!("F{n}"));
    }
    for (key, held) in
        [(VK_F1, VK_SHIFT), (VK_F1, VK_CONTROL), (VK_F5, VK_SHIFT), (VK_F5, VK_CONTROL), (VK_OEM_COMMA, VK_CONTROL)]
    {
        app.press(key, &[held]);
        quiet(&format!("{key:?} with {held:?}"));
    }
    app.press(VIRTUAL_KEY(b'W' as u16), &[VK_CONTROL]);
    app.press(VIRTUAL_KEY(b'R' as u16), &[VK_CONTROL]);
    app.press(VK_ESCAPE, &[]);
    quiet("Esc in the bare window");
    let after = Picture::of(app.window, false);
    assert!(
        (0..700).step_by(3).all(|y| (0..1000).step_by(3).all(|x| before.at(x, y) == after.at(x, y))),
        "all as before"
    );

    // Held, it does its work once.
    app.press(VK_F1, &[]);
    let features = until("Features", || app.features());
    for _ in 0..10 {
        app.press_in(features, VK_F1, &[], true);
    }
    assert_eq!(app.features(), Some(features), "a held key opens it once");
}

#[test]
fn after_alt_alone_or_f10_the_next_key_still_works() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    for key in [VK_MENU, VK_F10] {
        for open in [false, true] {
            let window = app.features().unwrap_or(app.window);
            assert_eq!(app.features().is_some(), open);
            // What Windows makes of the key when it is let go.
            app.press_in(window, key, &[], false);
            post(window, WM_SYSKEYUP, key.0 as usize, 1 | 0xC000_0000u32 as i32 as isize);
            app.settle();
            let info = common::gui(&app);
            assert_eq!(info & GUI_INMENUMODE.0, 0, "it does not wait for a menu");
            app.press_in(window, VK_F1, &[], false);
            until_so("F1 after it", || app.features().is_some() != open);
        }
    }
}

#[test]
fn the_window_comes_back_as_it_was_left() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let r = place(app.window);
    assert_eq!((r.right - r.left, r.bottom - r.top), (1080, 760), "the first size");
    // SAFETY: only numbers are passed.
    unsafe { SetWindowPos(app.window, None, 77, 33, 1001, 701, SWP_NOZORDER | SWP_NOACTIVATE) }.expect("moved");
    until_so("noted a moment later", || {
        std::fs::read_to_string(home.settings()).is_ok_and(|t| t.contains("last_place = 77 33 1001 701"))
    });
    let shown = |app: &App| {
        let r = place(app.window);
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    };
    let leave = |mut app: App| {
        post(app.window, WM_CLOSE, 0, 0);
        until_so("it ends", || app.has_ended());
    };
    leave(app);
    let app = App::start(&home, &[]);
    assert_eq!(shown(&app), (77, 33, 1001, 701));
    // SAFETY: only numbers are passed.
    unsafe { SetWindowPos(app.window, None, 0, 0, 200, 200, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) }
        .expect("small");
    assert_eq!((shown(&app).2, shown(&app).3), (960, 600), "the smallest size");
    // SAFETY: only numbers are passed.
    let _ = unsafe { ShowWindowAsync(app.window, SW_MAXIMIZE) };
    // SAFETY: only a number is passed.
    until_so("maximized", || unsafe { IsZoomed(app.window) }.as_bool());
    app.settle();
    leave(app);
    let text = std::fs::read_to_string(home.settings()).expect("the settings");
    assert!(text.contains("last_maximized = yes") && text.contains("last_place = 77 33 960 600"), "{text}");
    // As Explorer starts it: only then a maximized window comes back so.
    let app = App::of(start(&home, &["--dark"]));
    // SAFETY: only a number is passed.
    assert!(unsafe { IsZoomed(app.window) }.as_bool(), "maximized again");
    leave(app);

    for (place_was, why) in [
        ("90000 90000 1000 700", "its screen is gone"),
        ("10 10 30000 30000", "larger than any screen"),
        ("100 -650 1000 700", "its title cannot be reached"),
    ] {
        home.remember(&format!("last_place = {place_was}\r\n"));
        let app = App::start(&home, &[]);
        let (left, top, width, height) = shown(&app);
        let work = work_area();
        assert!(left >= work.left && top >= work.top, "{why}: {:?}", shown(&app));
        assert!(left + width <= work.right && top + height <= work.bottom, "{why}: {:?} in {work:?}", shown(&app));
        leave(app);
    }
}

fn work_area() -> RECT {
    let mut r = RECT::default();
    // SAFETY: the rectangle lives here.
    unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&raw mut r).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    }
    .expect("the work area");
    r
}

#[test]
fn every_scale_shows_the_same_window() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    app.press(VK_F1, &[]);
    let features = until("Features", || app.features());
    for dpi in [96u32, 120, 144, 192] {
        app.pretend(Pretend::Scale(dpi));
        let px = |units: i32| (units * dpi as i32 + 48) / 96;
        // What lies beyond the edge of the screen is in no picture.
        let work = work_area();
        let (wide, high) = (px(1000).min(work.right - work.left), px(700).min(work.bottom - work.top));
        // SAFETY: only numbers are passed.
        unsafe { SetWindowPos(app.window, None, 0, 0, wide, high, SWP_NOZORDER | SWP_NOACTIVATE) }.expect("moved");
        app.settle();
        let r = inside(app.window);
        let picture = Picture::of(app.window, false);
        let dots = (px(-8)..px(9)).any(|dx| picture.at(r.right - r.left - px(22) + dx, px(20)) != BAR);
        assert!(dots, "the menu button is at the right end at {dpi}");
        assert_eq!(picture.at(px(200), px(41) - px(1)), 0x3D444D, "the line below the bar at {dpi}");
        assert_eq!(picture.at(px(200), px(41) + 1), 0x1E1F22, "and right below it the page at {dpi}");
        picture.keep(&format!("scale-{dpi}"));
        let picture = Picture::of(features, false);
        picture.keep(&format!("features-scale-{dpi}"));
        let r = place(features);
        assert!(r.bottom <= work.bottom && r.right <= work.right && r.top >= work.top, "Features is whole at {dpi}");
    }
}

#[test]
fn a_message_in_the_middle_of_a_change_waits_its_turn() {
    hidden();
    let home = Home::new();
    let mut app = App::start(&home, &[]);
    assert_eq!(app.pretend(Pretend::IsDark), 1);
    assert_eq!(app.pretend(Pretend::InTheMiddle(false)), 1, "nothing changes while it is held");
    assert_eq!(app.pretend(Pretend::IsDark), 0, "and then it is done");
    assert!(!app.has_ended(), "it did not panic");
    assert_eq!(Picture::of(app.window, false).at(200, 700), 0xFF_FFFF);
}

/// Its row goes, and when it was open, Overview stands there.
#[test]
fn a_screen_the_mouse_has_nothing_for_is_left_out() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let (x, y) = row(3);
    app.click(app.window, x, y);
    assert_eq!(chosen(&app), 3, "Lighting is open");
    let sign = |i: i32| {
        let picture = Picture::of(app.window, false);
        (0..28)
            .flat_map(|dy| (0..100).map(move |dx| (dx, dy)))
            .map(|(dx, dy)| picture.at(12 + dx, 47 + 28 * i + dy))
            .collect::<Vec<u32>>()
    };
    let power = sign(4);
    app.pretend(Pretend::Without(3));
    assert_eq!(chosen(&app), 0, "Overview is open");
    assert!(sign(3) == power, "Power has moved up");
    app.pretend(Pretend::Without(-1));
    assert!(sign(4) == power, "and is back");
}

/// The mouse falls asleep and wakes at any moment, and the page behind changes with it.
#[test]
fn features_keeps_the_keyboard_whatever_the_mouse_does() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Power");
    app.field("Sleep after, min").click();
    app.press(VK_F1, &[]);
    let features = until("Features", || app.features());
    for connection in [Connection::Lost, Connection::NoMouse, Connection::Ready] {
        app.pretend(Pretend::Connection(connection));
        assert_eq!(app.focus(), Some(features), "{connection:?}");
    }
    app.press(VK_ESCAPE, &[]);
    assert!(app.features().is_none(), "Esc closes it");
    assert!(app.field("Sleep after, min").has_keyboard(), "and the keyboard is where it was");
}

#[test]
fn a_question_starts_on_cancel_and_stops_everything_else() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    app.press(VK_F1, &[]);
    let features = until("Features", || app.features());
    app.pretend(Pretend::Question);
    let dialog = until("the question", || app.dialog());
    app.settle();
    // SAFETY: only numbers are passed.
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
        assert!(!IsWindowEnabled(app.window).as_bool(), "the window cannot be used");
        assert!(!IsWindowEnabled(features).as_bool(), "nor can Features");
    }
    let focus = app.focus().expect("the keyboard is in the question");
    assert_eq!(common::text(focus), "Cancel");
    Picture::of(dialog, true).keep("question");
    // The host goes on telling meanwhile.
    app.pretend(Pretend::Connection(Connection::NoMouse));
    assert_eq!(title(app.window), "Myelin Mouse");
    app.pretend(Pretend::Connection(Connection::Ready));
    post(app.window, WM_CLOSE, 0, 0);
    app.settle();
    assert!(app.main_window().is_some() && app.dialog().is_some(), "closing does not get through");
    let before = app.pretend(Pretend::Notices);
    post(dialog, WM_COMMAND, 2, 0);
    until_so("answered", || app.dialog().is_none());
    app.settle();
    assert_eq!(app.pretend(Pretend::Notices), before + 1, "the answer came back");
}

// --- The window as Windows has it

#[test]
fn the_window_is_minimized_maximized_and_brought_back() {
    hidden_to_minimize();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let (before, picture) = (place(app.window), Picture::of(app.window, false));
    let ask = |what: u32| {
        send(app.window, WM_SYSCOMMAND, what as usize, 0);
        app.settle();
    };
    ask(SC_MAXIMIZE);
    let (r, work) = (inside(app.window), work_area());
    assert_eq!((r.left, r.right, r.bottom), (work.left, work.right, work.bottom), "it fills the screen");
    let (x, y) = button(&app, 0);
    assert!((-8..9).any(|dx| Picture::of(app.window, false).at(x + dx, y) != BAR), "the buttons are at its right end");
    ask(SC_MINIMIZE);
    // SAFETY: only a number is passed.
    assert!(unsafe { IsIconic(app.window) }.as_bool());
    // What comes meanwhile is there afterwards.
    app.pretend(Pretend::Connection(Connection::NoMouse));
    app.pretend(Pretend::Connection(Connection::Ready));
    ask(SC_RESTORE);
    assert_eq!(inside(app.window), r, "maximized again");
    ask(SC_RESTORE);
    assert_eq!(place(app.window), before);
    assert!(Picture::of(app.window, false).is_like(&picture), "and nothing has moved");
}

/// Asked for its rows, Windows answers with a number that would pass for "it has every state there is".
#[test]
fn a_menu_that_has_closed_is_not_taken_for_an_open_one() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    open_menu(&app);
    let menu = Menu::opened(&app);
    assert!(!menu.rows().is_empty());
    close_menu(&app);
    let why = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| menu.rows())).expect_err("it is gone");
    let why = why.downcast_ref::<String>().expect("a sentence");
    assert!(why.contains("the menu is gone"), "{why}");
}

/// Tests of other programs wait like these threads. This turn is the test's own, so nobody waits for it.
#[test]
fn a_turn_belongs_to_one_and_comes_back_when_it_dies() {
    hidden();
    let name = format!("myelin-tests-try-{}", std::process::id());
    let wait = |longest: u64| Turn::wait(&name, Duration::from_millis(longest));
    let other = |longest: u64| thread::scope(|s| s.spawn(|| wait(longest).map(drop)).join().expect("it answers"));
    let mine = wait(0).expect("nobody has it");
    let why = other(50).expect_err("it is taken");
    assert!(why.contains(&name) && why.contains("in vain"), "{why}");
    drop(mine);
    assert_eq!(other(0), Ok(()));
    // Somebody dies and gives nothing back.
    thread::scope(|s| s.spawn(|| std::mem::forget(wait(0))).join().expect("it ends"));
    assert_eq!(other(0), Ok(()), "Windows gives it back");
}

/// Windows says that a picture of a window went well before it has one, and gives nothing but black. A window that was
/// made this moment is nearly always that new.
#[test]
fn a_picture_of_a_new_window_waits_until_windows_has_one() {
    hidden();
    const RED: u32 = 0xFF0000;
    for _ in 0..5 {
        // SAFETY: the names are literals; what is made here is deleted here.
        let window = unsafe {
            let (class, extra) = (windows::core::w!("STATIC"), WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW);
            let window = CreateWindowExW(extra, class, None, WS_POPUP, 0, 0, 900, 700, None, None, None, None);
            let window = window.expect("a window");
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            let (dc, brush) = (GetDC(Some(window)), CreateSolidBrush(COLORREF(0x0000FF)));
            FillRect(dc, &RECT { left: 0, top: 0, right: 900, bottom: 700 }, brush);
            let _ = DeleteObject(brush.into());
            ReleaseDC(Some(window), dc);
            let _ = GdiFlush();
            window
        };
        let picture = Picture::once_there(window, false);
        // SAFETY: only a number is passed.
        unsafe { DestroyWindow(window) }.expect("it goes");
        assert_eq!((picture.at(450, 350), picture.colors()), (RED, 1));
    }
}

/// Alt+Space is Windows' own: nobody takes it away from it.
#[test]
fn alt_space_opens_the_menu_of_the_window() {
    hidden_to_minimize();
    let home = Home::new();
    let app = App::start(&home, &[]);
    // Shown quietly it has no keyboard yet, and without that Windows opens no such menu.
    for what in [SC_MINIMIZE, SC_RESTORE] {
        send(app.window, WM_SYSCOMMAND, what as usize, 0);
        app.settle();
    }
    for window in [app.window, app.page()] {
        app.press_in(window, VK_SPACE, &[VK_MENU], false);
        until("the menu of the window", || app.menu());
        assert!(menu_rows(&app).iter().any(|(text, ..)| text.contains("Alt+F4")), "{:?}", menu_rows(&app));
        close_menu(&app);
    }
}

#[test]
fn a_shortcut_can_ask_for_a_minimized_or_a_maximized_window() {
    hidden_to_minimize();
    for (show, maximized) in [(SW_SHOWMINNOACTIVE, false), (SW_SHOWMINNOACTIVE, true), (SW_SHOWMAXIMIZED, false)] {
        let home = Home::new();
        let word = if maximized { "yes" } else { "no" };
        home.remember(&format!("last_maximized = {word}\r\nlast_place = 40 30 1000 700\r\n"));
        let process = start_shown(&home, show.0 as u16);
        let window = until("the window", || windows_of(process, "MyelinMouse").into_iter().find(|&w| is_visible(w)));
        send(window, 0, 0, 0);
        let small = show == SW_SHOWMINNOACTIVE;
        // SAFETY: only numbers are passed.
        unsafe {
            assert_eq!(IsIconic(window).as_bool(), small);
            if small {
                send(window, WM_SYSCOMMAND, SC_RESTORE as usize, 0);
            }
            assert_eq!(IsZoomed(window).as_bool(), maximized || !small);
        }
        if small && !maximized {
            assert_eq!(place(window), RECT { left: 40, top: 30, right: 1040, bottom: 730 });
        }
        until_so("its picture", || Picture::of(window, false).at(130, 41 + 6 + 4) == SELECTION);
        post(window, WM_CLOSE, 0, 0);
        until_so("it ends", || windows_of(process, "MyelinMouseHidden").is_empty());
    }
}

/// What stands on the screen is looked at, without asking the window to draw.
#[test]
fn the_window_is_never_seen_before_its_picture_is_there() {
    hidden();
    for theme in ["--dark", "--light"] {
        let home = Home::new();
        let process = start_with(&home, &["--quiet", theme], "unplugged");
        let id = process.id();
        let begun = Instant::now();
        let window = loop {
            let seen = windows_of(id, "MyelinMouse").into_iter().find(|&w| is_visible(w) && !is_cloaked(w));
            if let Some(window) = seen {
                break window;
            }
            assert!(begun.elapsed() < Duration::from_secs(20), "no window");
        };
        let page = page_of(window);
        let first = [Picture::seen(window), Picture::seen(page)];
        let app = App::of(process);
        // At first the mouse was not looked for yet, or just not found; between the two pictures that can change.
        let lasts = [Connection::Looking, Connection::NoMouse].map(|state| {
            app.pretend(Pretend::Connection(state));
            [Picture::seen(app.window), Picture::seen(page)]
        });
        // The outline of a page without values has only three colors.
        let colors = lasts.each_ref().map(|last| (last[0].colors(), last[1].colors()));
        assert!(colors.iter().all(|c| c.0 > 20 && c.1 >= 3), "a picture can be taken this way: {colors:?}");
        // The page lies in the picture of the window too, and may be one state ahead there: each is looked at alone.
        let (whole, corner, inner) = (inside(app.window), inside(app.window), inside(page));
        let bar = RECT { left: 0, top: 0, right: whole.right - corner.left, bottom: inner.top - corner.top };
        let list = RECT { top: bar.bottom, right: inner.left - corner.left, bottom: whole.bottom - corner.top, ..bar };
        let own = |last: &[Picture; 2]| first[0].same_in(&last[0], bar) && first[0].same_in(&last[0], list);
        let same = lasts.iter().any(own) && lasts.iter().any(|last| first[1].is_like(&last[1]));
        assert!(same, "the first picture is the whole one, {theme}");
    }
}

// --- The end, and a second start

#[test]
fn a_second_start_shows_the_window_of_the_first() {
    hidden();
    let (home, other) = (Home::new(), Home::new());
    let app = App::start(&home, &[]);
    let mut second = start(&home, &["--quiet"]);
    until_so("it ends", || second.try_wait().expect("it").is_some());
    assert_eq!(windows_of(app.id(), "MyelinMouse").len(), 1);
    // At sign-in nothing happens, and another data folder is another program.
    let mut third = start(&home, &["--tray"]);
    until_so("it ends", || third.try_wait().expect("it").is_some());
    let beside = App::start(&other, &[]);
    assert_ne!(beside.id(), app.id());
}

#[test]
fn started_for_the_tray_it_shows_no_window() {
    hidden();
    let home = Home::new();
    home.remember("keep_in_tray = yes\n");
    let mut process = start(&home, &["--tray", "--dark"]);
    let hidden = until("the hidden window", || windows_of(process.id(), "MyelinMouseHidden").first().copied());
    thread::sleep(Duration::from_millis(300));
    assert!(windows_of(process.id(), "MyelinMouse").is_empty());
    post(hidden, WM_CLOSE, 0, 0);
    until_so("asked to close, it ends", || process.try_wait().expect("it").is_some());
}

/// An entry of Windows can be left from before, when the settings were changed by hand.
#[test]
fn started_for_the_tray_while_that_is_off_it_ends_at_once() {
    hidden();
    for settings in ["", "keep_in_tray = no\n"] {
        let home = Home::new();
        home.remember(settings);
        let mut process = start(&home, &["--tray"]);
        until_so("it ends", || process.try_wait().expect("it").is_some());
        assert_eq!(process.wait().expect("it").code(), Some(0));
        // Somebody who starts it gets the window.
        let app = App::of(start(&home, &["--quiet"]));
        assert!(app.main_window().is_some(), "{settings}");
    }
}

/// No window was open yet, and Windows' menus are light until somebody asks for dark ones.
#[test]
fn the_menu_of_the_tray_has_the_theme_before_any_window_was_open() {
    hidden();
    for (theme, is_dark) in [("--dark", true), ("--light", false)] {
        let home = Home::new();
        home.remember("keep_in_tray = yes\n");
        let process = start(&home, &["--tray", theme]);
        let app = App::in_the_tray(process);
        app.pretend(Pretend::TrayMenu(900, 500));
        until("the menu", || app.menu());
        app.settle();
        assert_eq!(app.state()["dark_menus"], is_dark, "{theme}");
        send(app.hidden, WM_CANCELMODE, 0, 0);
        until_so("it closes", || app.menu().is_none());
    }
}

#[test]
fn windows_and_the_setup_can_end_it_in_any_state() {
    hidden();
    for (question, setup) in [(false, true), (true, true), (false, false), (true, false)] {
        let home = Home::new();
        let mut app = App::start(&home, &[]);
        // SAFETY: only numbers are passed.
        unsafe { SetWindowPos(app.window, None, 55, 44, 1000, 700, SWP_NOZORDER | SWP_NOACTIVATE) }.expect("moved");
        if question {
            app.pretend(Pretend::Question);
            until("the question", || app.dialog());
        }
        let why = if setup { ENDSESSION_CLOSEAPP as isize } else { 0 };
        for window in [app.hidden, app.window] {
            assert_eq!(send(window, WM_QUERYENDSESSION, 0, why), 1, "yes, whatever is open");
        }
        // Somebody else said no: nothing happens.
        send(app.hidden, WM_ENDSESSION, 0, why);
        assert!(!app.has_ended() && is_visible(app.window));
        post(app.hidden, WM_ENDSESSION, 1, why);
        until_so("it ends", || app.has_ended());
        let text = std::fs::read_to_string(home.settings()).expect("the settings");
        assert!(text.contains("last_place = 55 44 1000 700"), "the place is saved: {text}");
    }
}

#[test]
fn an_end_in_the_middle_of_a_change_loses_nothing() {
    hidden();
    let home = Home::new();
    let mut app = App::start(&home, &[]);
    // SAFETY: only numbers are passed.
    unsafe { SetWindowPos(app.window, None, 66, 55, 1000, 700, SWP_NOZORDER | SWP_NOACTIVATE) }.expect("moved");
    app.pretend(Pretend::EndInTheMiddle);
    until_so("it ends", || app.has_ended());
    let text = std::fs::read_to_string(home.settings()).expect("the settings");
    assert!(text.contains("last_place = 66 55 1000 700"), "the place is saved: {text}");
}

#[test]
fn the_menu_of_the_tray_opens_where_the_tray_wants_it() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    app.pretend(Pretend::TrayMenu(900, 500));
    // Windows shows a menu a moment before it puts it into its place. The window of the program is open too.
    until_so("the menu, with its upper right corner there", || {
        app.menu().map(place).is_some_and(|menu| (menu.right, menu.top) == (900, 500))
    });
    send(app.hidden, WM_CANCELMODE, 0, 0);
    send(app.window, WM_CANCELMODE, 0, 0);
    until_so("it closes", || app.menu().is_none());
}

/// Where the keyboard is, is shown while it is used, and once.
#[test]
fn the_ring_of_the_keyboard_goes_with_the_first_press() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    // SAFETY: the texts are literals.
    let field = unsafe { FindWindowExW(Some(app.page()), None, windows::core::w!("EDIT"), None) }.expect("the field");
    for on_field in [false, true] {
        app.click(app.page(), 600, 560);
        let without = Picture::of(app.window, false);
        app.press(VK_TAB, &[]);
        let bar = RECT { left: 700, top: 0, right: without.width, bottom: 40 };
        while Picture::of(app.window, false).same_in(&without, bar) {
            app.press(VK_TAB, &[]);
        }
        if on_field {
            app.click(field, 5, 5);
        } else {
            app.click(app.page(), 600, 560);
        }
        assert!(Picture::of(app.window, false).same_in(&without, bar), "nothing is left of it, {on_field}");
    }
}

#[test]
fn the_bar_has_the_measures_of_the_design() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let without = Picture::of(app.window, false);
    let (x, y) = button(&app, 1);
    app.pretend(Pretend::Pointer(false, x, y));
    let with = Picture::of(app.window, false);
    let extent = |holds: &dyn Fn(i32, i32) -> bool| {
        let dots: Vec<(i32, i32)> =
            (0..45).flat_map(|y| (x - 40..x + 17).map(move |x| (x, y))).filter(|&(x, y)| holds(x, y)).collect();
        let (left, right) = (dots.iter().map(|d| d.0).min(), dots.iter().map(|d| d.0).max());
        let (top, bottom) = (dots.iter().map(|d| d.1).min(), dots.iter().map(|d| d.1).max());
        (right.zip(left).map(|(r, l)| r - l + 1), bottom.zip(top).map(|(b, t)| b - t + 1), top)
    };
    let ground = extent(&|x, y| with.at(x, y) != without.at(x, y));
    assert_eq!(ground, (Some(32), Some(30), Some(5)), "the ground of a button, in the middle of the 40");
    // Its soft edge may need a pixel more.
    let sign = extent(&|dx, y| dx > x - 16 && y < 40 && without.at(dx, y) != BAR);
    assert!(
        sign.0.is_some_and(|w| (15..=17).contains(&w)) && sign.1.is_some_and(|h| (15..=17).contains(&h)),
        "{sign:?}"
    );
    assert_eq!((without.at(500, 39), without.at(500, 41)), (BAR, 0x1E1F22), "the bar is 40 high, then comes a line");
}

// --- With the mouse

fn device_news(app: &App) {
    const DBT_DEVNODES_CHANGED: usize = 7;
    send(app.hidden, WM_DEVICECHANGE, DBT_DEVNODES_CHANGED, 0);
}

#[test]
fn a_mouse_that_comes_and_goes_is_noticed_at_once() {
    hidden();
    let home = Home::new();
    let app = App::of(start_with(&home, &["--quiet"], "unplugged"));
    thread::sleep(Duration::from_millis(500));
    assert_eq!(title(app.window), "Myelin Mouse");
    app.steer("receiver");
    device_news(&app);
    until_so("the mouse", || title(app.window) == "Basilisk V3 X HyperSpeed - Myelin Mouse");
    until_so("it is read", || app.is_read());
    app.steer("unplugged");
    device_news(&app);
    until_so("it is gone", || title(app.window) == "Myelin Mouse");
}

#[test]
fn a_change_reaches_the_mouse_and_can_be_taken_back() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let held = || app.steer("holds 04/86");
    let before = held();
    while app.focus() != Some(app.page()) {
        app.press(VK_TAB, &[]);
    }
    app.press(VK_RIGHT, &[]);
    until_so("it is said", || app.pretend(Pretend::Notices) == 1);
    let after = held();
    assert_ne!(after, before, "the mouse holds another value");
    assert!(after.replace(' ', "").contains("067206"), "1650 in the active stage: {after}");
    // Back from the slider: the cross, then Undo.
    app.press(VK_TAB, &[VK_SHIFT]);
    app.press(VK_TAB, &[VK_SHIFT]);
    app.press(VK_RETURN, &[]);
    until_so("it is as before", || held() == before);
    assert_eq!(app.focus(), Some(app.page()), "the keyboard is back at the slider");
    until_so("that is said too", || app.pretend(Pretend::Notices) == 1);

    // A mouse that does not answer: the message stays, and its button does it once more.
    app.steer("refuse 04/06");
    app.press(VK_RIGHT, &[]);
    until_so("it is said", || app.pretend(Pretend::Failures) == 1);
    assert_eq!(held(), before);
    app.steer("accept 04/06");
    let (window, r) = (app.window, inside(app.window));
    let (x, y) = (r.right - r.left - 5 - 32 - 8 - 40, 81 + 22);
    until_so("done once more", || {
        app.click(window, x, y);
        app.pretend(Pretend::Failures) == 0
    });
    until_so("the mouse has it", || held() == after);
}

#[test]
fn it_measures_itself_and_ends() {
    hidden();
    let home = Home::new();
    let said = common::said(start(&home, &["--quiet", "--bench"]));
    let lines: Vec<&str> = said.lines().collect();
    assert!(lines.len() == 2 && lines[0].ends_with("first picture") && lines[1].ends_with("with the mouse"), "{said}");
}

/// The page shows the mouse only when everything of it is read, so the time to that has every exchange in it. They take
/// long here: the first values come so late in the reading that little is left after them.
#[test]
fn what_it_measures_with_the_mouse_is_the_whole_reading() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let serde_json::Value::Array(exchanges) = app.asks("exchanges") else { panic!("no list") };
    drop(app);
    let home = Home::new();
    let said = common::said(start_with(&home, &["--quiet", "--bench"], "takes 100"));
    let last = said.lines().last().expect("the time with the mouse");
    let needed: f64 = last.split_whitespace().next().and_then(|time| time.parse().ok()).expect("a time");
    assert!(needed >= 100.0 * exchanges.len() as f64, "{} exchanges of 100 ms: {said}", exchanges.len());
}

// --- Closed into the tray, and opened again

/// Closes the window, which leaves the program in the tray, and opens it again as a second start and the icon do. Gives
/// what stood there in its first moment.
fn again(app: &mut App, home: &Home) -> Picture {
    post(app.window, WM_CLOSE, 0, 0);
    until_so("the window is gone", || app.main_window().is_none());
    let mut second = start(home, &["--quiet"]);
    let window = until("the window again", || app.main_window().filter(|&w| !is_cloaked(w)));
    let first = Picture::seen(window);
    until_so("the second start ends", || second.try_wait().expect("it").is_some());
    app.window = window;
    app.settle();
    first
}

#[test]
fn opened_again_from_the_tray_it_is_as_at_the_start() {
    hidden();
    let home = Home::new();
    home.remember("keep_in_tray = yes\r\nlast_place = 77 33 1001 701\r\n");
    let mut app = App::on(&home, "Overview");
    app.pretend(Pretend::Pointer(false, 1, 1));
    let (was, picture) = (place(app.window), Picture::of(app.window, false));
    app.go_to("Device");
    app.press(VK_TAB, &[]);
    send(app.page(), WM_VSCROLL, SB_BOTTOM.0 as usize, 0);
    app.press(VK_F1, &[]);
    until("Features", || app.features());
    let first = again(&mut app, &home);
    let state = app.state();
    assert_eq!((&state["screen"], &state["keyboard"]["shown"]), (&"Overview".into(), &false.into()), "{state:#}");
    assert!(app.features().is_none(), "it went with the window");
    assert_eq!(place(app.window), was);
    let now = Picture::of(app.window, false);
    now.keep("opened-again");
    assert!(now.is_like(&picture), "it looks as at the start");
    assert!(first.is_like(&picture), "from its first moment on");
}

#[test]
fn opening_it_again_and_again_leaves_nothing_behind() {
    hidden();
    let home = Home::new();
    home.remember("keep_in_tray = yes\r\n");
    let mut app = App::on(&home, "Overview");
    for _ in 0..2 {
        again(&mut app, &home);
    }
    let before = (handles(&app), private_memory(&app));
    for _ in 0..15 {
        again(&mut app, &home);
    }
    let after = (handles(&app), private_memory(&app));
    let is_same = after.0 .0 <= before.0 .0 + 1 && after.0 .1 <= before.0 .1 + 1 && after.1 < before.1 + 300_000;
    assert!(is_same, "handles and memory before {before:?}, after {after:?}");
}

/// The confirmation over the page, in the main window.
fn card(app: &App) -> RECT {
    let parts = app.parts();
    let note = parts.iter().find(|part| part["role"] == "note").expect("the confirmation");
    let (of, side) = (inside(app.window), |i: usize| note["place"][i].as_i64().expect("a place") as i32);
    RECT { left: side(0) - of.left, top: side(1) - of.top, right: side(2) - of.left, bottom: side(3) - of.top }
}

fn time_left(app: &App) -> Option<f64> {
    app.state()["time_left"].as_f64()
}

#[test]
fn a_confirmation_lies_over_the_corner_and_the_page_keeps_its_place() {
    hidden();
    let home = Home::new();
    home.remember("last_place = 0 0 960 600\n");
    let app = App::on(&home, "Overview");
    let page = |app: &App| inside(app.page());
    let (at, before) = (page(&app), Picture::of(app.window, false));
    app.pretend(Pretend::Confirmed);
    let (r, inner) = (card(&app), inside(app.window));
    assert_eq!(page(&app), at, "nothing moves");
    assert!(app.has("words", "Your mouse as it is right now."), "the sentence stays");
    // Before the scroll bar, whether there is one or not.
    assert_eq!((r.right, r.bottom), (inner.right - inner.left - 29, inner.bottom - inner.top - 12));
    let with = Picture::of(app.window, false);
    with.keep("confirmation");
    // It is seen where the page was, and what is beside it is as it was.
    assert_eq!((with.at(r.left, r.top + 5), with.at(r.left + 3, r.top + 3)), (FRAME, BAR));
    assert_eq!(with.at(r.left - 1, r.top + 5), before.at(r.left - 1, r.top + 5));
    let line = |picture: &Picture| (r.left..r.right).filter(|&x| picture.at(x, r.bottom - 2) == ACCENT).count() as i32;
    assert_eq!(line(&with), r.right - r.left - 2, "its time has not begun");
    app.button("Close").click();
    until_so("it is closed", || app.messages().is_empty());
    assert_eq!(Picture::of(app.window, false).others(&before), 0, "nothing of it is left");
}

/// On every screen, in the smallest window, in both themes and at the largest scale: whole, inside the page, in front of
/// it, and its buttons are pressed instead of what is behind them.
#[test]
fn a_confirmation_is_whole_and_in_front_on_every_screen() {
    hidden();
    let home = Home::new();
    home.remember("last_place = 0 0 960 600\n");
    let app = App::on(&home, "Overview");
    let theme = |light: bool| app.pretend(if light { Pretend::Light } else { Pretend::Dark });
    for (scale, light) in [(96, false), (96, true), (288, false)] {
        theme(light);
        if scale != 96 {
            app.pretend(Pretend::Scale(scale));
        }
        for screen in ["Overview", "Performance", "Buttons", "Lighting", "Power", "Device"] {
            app.go_to(screen);
            // Also where the page is scrolled to its end.
            for end in [SB_TOP, SB_BOTTOM] {
                send(app.page(), WM_VSCROLL, end.0 as usize, 0);
                app.pretend(Pretend::Confirmed);
                app.settle();
                let (r, main, page) = (card(&app), inside(app.window), inside(app.page()));
                let on = |x: i32, y: i32| POINT { x: main.left + x, y: main.top + y };
                assert!(on(r.left, r.top).y >= page.top && on(r.right, r.bottom).x <= page.right, "{screen}: {r:?}");
                assert!(on(r.left, r.top).x >= page.left && on(r.right, r.bottom).y <= page.bottom, "{screen}: {r:?}");
                // What Windows finds there is the window that the card is in, and beside it the page.
                assert_eq!(window_at(app.window, on(r.left + 2, r.top + 2)), app.window, "{screen}");
                assert_eq!(window_at(app.window, on(r.left - 2, r.top + 2)), app.page(), "{screen}");
                let name = format!("confirmation-{screen}-{scale}-{light}-{}", end.0);
                Picture::of(app.window, false).keep(&name.to_lowercase());
                app.button("Close").click();
                until_so("it is closed", || app.messages().is_empty());
                assert_eq!(window_at(app.window, on(r.left + 2, r.top + 2)), app.page(), "{screen}: the page is whole");
            }
        }
    }
}

/// The window that gets a press at this place of the screen, of this one and those inside it.
fn window_at(window: HWND, p: POINT) -> HWND {
    let r = inside(window);
    // SAFETY: only numbers are passed.
    unsafe { ChildWindowFromPointEx(window, POINT { x: p.x - r.left, y: p.y - r.top }, CWP_ALL) }
}

#[test]
fn the_time_of_a_confirmation_stands_still_under_the_pointer_and_then_goes_on() {
    hidden();
    let home = Home::new();
    home.remember("last_place = 0 0 960 600\n");
    let app = App::on(&home, "Overview");
    app.pretend(Pretend::Pointer(false, 5, 5));
    app.steer("messages go");
    app.pretend(Pretend::Confirmed);
    let r = card(&app);
    until_so("its time runs", || time_left(&app).expect("its time") < 0.95);
    app.pretend(Pretend::Pointer(false, r.left + 5, r.top + 5));
    let held = time_left(&app).expect("its time");
    let line = |app: &App| {
        let picture = Picture::of(app.window, false);
        (r.left..r.right).filter(|&x| picture.at(x, r.bottom - 2) == ACCENT).count() as f64
    };
    let wide = f64::from(r.right - r.left - 2);
    assert!((line(&app) - held * wide).abs() <= 1.0, "{} of {wide} for {held}", line(&app));
    // Longer than all of its time.
    thread::sleep(Duration::from_millis(3300));
    assert_eq!(time_left(&app), Some(held), "it stands still");
    assert!((line(&app) - held * wide).abs() <= 1.0, "and so does its line");
    let on = Instant::now();
    app.pretend(Pretend::Pointer(false, 5, 5));
    until_so("its line goes on", || line(&app) < held * wide - 3.0);
    until_so("it goes", || app.messages().is_empty());
    let took = on.elapsed().as_secs_f64();
    assert!(took > held * 3.0 - 0.1, "it went on from where it was: {took} s for {held} of its time");
}

/// Only the pointer of a person goes from the page to the card, and Windows tells the page last that it left.
#[test]
fn a_confirmation_waits_for_a_pointer_that_comes_from_the_page() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Overview");
    let tracking = || app.state()["tracking"].as_str().map(str::to_owned);
    app.pretend(Pretend::Pointer(true, 1, 1));
    assert_eq!(tracking().as_deref(), Some("page"));
    app.steer("messages go");
    app.pretend(Pretend::Confirmed);
    let r = card(&app);
    app.pretend(Pretend::Pointer(false, r.left + 5, r.top + 5));
    app.pretend(Pretend::PointerGone(true));
    let held = time_left(&app).expect("its time");
    thread::sleep(Duration::from_millis(400));
    assert_eq!(time_left(&app), Some(held), "it stands still");
    assert_eq!(tracking().as_deref(), Some("main"), "it is told too when the pointer leaves the card");
    app.pretend(Pretend::PointerGone(false));
    until_so("its time goes on", || time_left(&app).is_none_or(|left| left < held));
    until_so("it goes", || app.messages().is_empty());
}

/// Whoever changes one thing after another in the corner would press on it instead.
#[test]
fn a_confirmation_does_not_come_under_the_pointer_or_the_keyboard() {
    hidden();
    let home = Home::new();
    home.remember("last_place = 0 0 960 600\n");
    let app = App::on(&home, "Overview");
    app.pretend(Pretend::Confirmed);
    let right = card(&app);
    let (main, page) = (inside(app.window), inside(app.page()));
    let (x, y) = (right.left + 20 + main.left - page.left, right.top + 20 + main.top - page.top);
    app.pretend(Pretend::Pointer(true, x, y));
    assert_eq!(card(&app), right, "it stays where it came");
    app.pretend(Pretend::Confirmed);
    let left = card(&app);
    assert_eq!((left.left, left.bottom), (page.left - main.left + 20, right.bottom), "the next one comes at the left");
    // Nor over the row below the pointer.
    let above = right.top + main.top - page.top;
    app.pretend(Pretend::Pointer(true, x, above - 40));
    app.pretend(Pretend::Confirmed);
    assert_eq!(card(&app), left);
    app.pretend(Pretend::Pointer(true, x, above - 60));
    app.pretend(Pretend::Confirmed);
    assert_eq!(card(&app), right);

    // The last choice of a list in the smallest window, and one far above it.
    app.go_to("Buttons");
    app.part("option", "Media and apps").click();
    let choice = |name: &str| app.group("Media and apps").choice(name);
    choice("Browser home").focus();
    app.press(VK_UP, &[]);
    app.pretend(Pretend::Confirmed);
    assert_eq!(card(&app), left, "the keyboard is there");
    choice("Play / pause").focus();
    app.press(VK_DOWN, &[]);
    app.pretend(Pretend::Confirmed);
    assert_eq!(card(&app), right);
}

#[test]
fn where_nothing_is_to_move_a_confirmation_has_no_line() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Overview");
    app.steer("messages still");
    app.pretend(Pretend::Confirmed);
    let (r, picture) = (card(&app), Picture::of(app.window, false));
    if app.messages().is_empty() {
        return; // it went while it was looked at, on a very busy computer
    }
    assert!((r.left + 1..r.right - 1).all(|x| picture.at(x, r.bottom - 2) == BAR), "no line");
    until_so("it goes all the same", || app.messages().is_empty());
}

/// The time of a confirmation runs in its window. Without one it would stand for ever, or tell of what was long ago.
#[test]
fn a_confirmation_goes_with_its_window_and_a_failure_stays() {
    hidden();
    let home = Home::new();
    home.remember("keep_in_tray = yes\r\n");
    let mut app = App::on(&home, "Overview");
    let kinds = |app: &App| {
        let state = app.state();
        let messages = state["messages"].as_array().expect("a list");
        messages.iter().map(|m| m["kind"].as_str().expect("a word").to_owned()).collect::<Vec<_>>()
    };
    app.pretend(Pretend::Failed);
    app.pretend(Pretend::Confirmed);
    assert_eq!(kinds(&app).len(), 2);
    again(&mut app, &home);
    assert_eq!(kinds(&app), ["failed"]);
    // One that came while there was no window.
    post(app.window, WM_CLOSE, 0, 0);
    until_so("the window is gone", || app.main_window().is_none());
    app.pretend(Pretend::Confirmed);
    let mut second = start(&home, &["--quiet"]);
    app.window = until("the window again", || app.main_window());
    until_so("the second start ends", || second.try_wait().expect("it").is_some());
    assert_eq!(kinds(&app), ["failed"]);
    // And a new one has its time again.
    app.steer("messages go");
    app.pretend(Pretend::Confirmed);
    assert_eq!(kinds(&app).len(), 2);
    until_so("it goes by itself", || kinds(&app) == ["failed"]);
}
