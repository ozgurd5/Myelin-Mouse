//! The icon beside the clock with its menu, and what the program does while no window is open.

mod common;

use std::fs;

use common::menu::{Menu, MenuRow};
use common::taskbar::{comes_back, icon_of, put_up, refuse, Icon};
use common::{
    hidden, is_visible, place, post, send, start_this, until, until_so, windows_of, App, Connection, Home, Pretend,
};
use myelin_host::system::HighContrast;
use myelin_host::tray_draw::{draw, Colours, Look, Mark, Shows};
use serde_json::Value as Json;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetPixel, ReleaseDC, SelectObject,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{SetKeyboardState, VK_F5, VK_LBUTTON, VK_RETURN, VK_UP};
use windows::Win32::UI::Shell::{NINF_KEY, NIN_SELECT};
use windows::Win32::UI::WindowsAndMessaging::*;

const KEEP: &str = "Keep Myelin Mouse in the tray";
const START: &str = "Start with Windows";
const LOW: &str = "Low battery notification";
const ICON: &str = "Tray icon";
const OPEN: &str = "Open Myelin Mouse";
const QUIT: &str = "Quit";
const NOT_SAVED: &str = "Couldn't change this setting of Myelin Mouse. Windows didn't let Myelin Mouse save it, so \
                         nothing was changed.";
const NEEDS: &str = "Keep Myelin Mouse in the tray?";
const GOES: &str = "Switch off what needs the tray?";
/// What the row of the taskbar's own choice stands for in the settings, in the order of the rows.
const CHOICES: [(&str, Shows); 6] = [
    ("Mouse", Shows::Mouse),
    ("Battery", Shows::Battery),
    ("Battery number", Shows::Number),
    ("Mouse and battery", Shows::MouseBattery),
    ("Active stage", Shows::Stage),
    ("Stage and battery", Shows::StageBattery),
];

/// The program with its window and these settings, and a taskbar.
fn with_window(home: &Home, settings: &str, outside: &str) -> App {
    put_up();
    home.remember(settings);
    App::on_outside(home, "Overview", outside)
}

/// The program as Windows starts it at sign-in: `window` is only the hidden one.
fn in_tray(home: &Home, settings: &str, outside: &str) -> App {
    put_up();
    home.remember(settings);
    let app = App::in_the_tray(start_this(common::program().as_ref(), home, &["--tray"], outside));
    icon(&app);
    app
}

/// The icon, ready to be used. A program brings it first and says then in which form it wants to hear of clicks. It tells
/// nothing of itself before both are done.
#[track_caller]
fn icon(app: &App) -> Icon {
    until("the icon", || icon_of(app.id()));
    app.state();
    until("the icon", || icon_of(app.id()))
}

#[track_caller]
fn tells(app: &App, tip: &str) {
    until_so(tip, || icon_of(app.id()).is_some_and(|icon| icon.tip == tip && icon.shows_tip));
}

/// What the recorded mouse has at the start, white on a dark taskbar at 100%.
fn usual(shows: Shows) -> Look {
    Look { size: 16, shows, colours: Colours::on_taskbar(false), battery: 41, stage: 3, mark: None }
}

/// The points of a picture as the taskbar has them.
fn points(look: &Look) -> Vec<u32> {
    draw(look).chunks_exact(4).map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])).collect()
}

/// Where nothing is, the color does not matter.
fn seen(points: &[u32]) -> Vec<u32> {
    points.iter().map(|&point| if point >> 24 == 0 { 0 } else { point }).collect()
}

#[track_caller]
fn looks(app: &App, look: &Look, what: &str) {
    let wanted = seen(&points(look));
    until_so(what, || {
        icon_of(app.id()).is_some_and(|icon| icon.side == look.size as usize && seen(&icon.points) == wanted)
    });
}

/// Opens the menu of the icon, there on the screen.
#[track_caller]
fn menu(app: &App) -> Menu<'_> {
    icon(app).tell(WM_CONTEXTMENU, 900, 500);
    Menu::opened(app)
}

/// The rows of the menu as a person reads them: "-" before a grey one, "✓" before a ticked one.
#[track_caller]
fn read(app: &App) -> Vec<String> {
    let menu = menu(app);
    let rows = menu.rows().iter().map(written).collect();
    menu.close();
    rows
}

fn written(row: &MenuRow) -> String {
    let marks = match (row.grey, row.ticked) {
        (false, false) => "",
        (true, false) => "- ",
        (false, true) => "✓ ",
        (true, true) => "- ✓ ",
    };
    format!("{marks}{}", row.text)
}

/// The three switches of "...", in their order.
#[track_caller]
fn switches(app: &App) -> [bool; 3] {
    let menu = app.button("Menu").menu();
    let rows = [KEEP, START, LOW].map(|row| menu.row(row));
    assert!(rows.iter().all(|row| !row.grey), "always to be used: {rows:?}");
    menu.close();
    rows.map(|row| row.ticked)
}

#[track_caller]
fn choose(app: &App, way: &[&str]) {
    app.button("Menu").menu().choose(way);
}

fn asked(app: &App) -> Vec<String> {
    let Json::Array(all) = app.asks("asked") else { panic!("a list") };
    all.iter().map(|one| one.as_str().expect("words").to_owned()).collect()
}

fn notified(app: &App) -> Vec<String> {
    asked(app).iter().filter_map(|one| one.strip_prefix("notify ")).map(str::to_owned).collect()
}

/// What Windows is to start at sign-in.
fn entry() -> String {
    format!("run entry \"{}\" --tray", common::program().replace('/', "\\"))
}

fn saved(home: &Home) -> String {
    fs::read_to_string(home.settings()).unwrap_or_default()
}

/// Reads everything again, the battery too.
fn refresh(app: &App) {
    app.press(VK_F5, &[]);
}

// --- The icon

#[test]
fn nothing_stands_beside_the_clock_until_somebody_wants_it() {
    hidden();
    put_up();
    let home = Home::new();
    let app = App::on(&home, "Overview");
    assert_eq!(switches(&app), [false; 3]);
    assert_eq!(icon_of(app.id()), None);

    choose(&app, &[KEEP]);
    assert_eq!(icon(&app).tip, "Myelin Mouse \u{B7} Battery 41% \u{B7} Stage 3, 1600 DPI");
    assert!(!icon(&app).hidden && switches(&app) == [true, false, false]);
    assert!(app.dialog().is_none(), "nothing needs an answer");
    choose(&app, &[KEEP]);
    until_so("it is gone", || icon_of(app.id()).is_none());
    assert_eq!(switches(&app), [false; 3]);
    choose(&app, &[KEEP]);
    looks(&app, &usual(Shows::Mouse), "it is back");
}

#[test]
fn it_shows_what_was_chosen_at_once() {
    hidden();
    let home = Home::new();
    let app = with_window(&home, "keep_in_tray = yes\n", "");
    looks(&app, &usual(Shows::Mouse), "the mouse at first");
    for (name, shows) in CHOICES.into_iter().rev() {
        choose(&app, &[ICON, name]);
        looks(&app, &usual(shows), name);
        assert!(saved(&home).contains(&format!("tray_icon = {}\r\n", shows.name())), "{}", saved(&home));
        let menu = app.button("Menu").menu();
        let rows: Vec<_> = menu.rows_in(ICON).iter().map(written).collect();
        menu.close();
        let wanted = CHOICES.map(|(other, _)| if other == name { format!("✓ {other}") } else { other.to_owned() });
        assert_eq!(rows, wanted);
    }
    // It can be chosen while no icon is there, and holds for the next one.
    choose(&app, &[KEEP]);
    until_so("it is gone", || icon_of(app.id()).is_none());
    choose(&app, &[ICON, "Active stage"]);
    assert_eq!(app.state()["settings"]["icon_shows"], "stage");
    assert_eq!(icon_of(app.id()), None);
    choose(&app, &[KEEP]);
    looks(&app, &usual(Shows::Stage), "the stage");
}

#[test]
fn it_is_drawn_for_the_scale_of_the_screen() {
    hidden();
    let home = Home::new();
    let app = with_window(&home, "keep_in_tray = yes\ntray_icon = number\n", "");
    for (dpi, size) in [(120, 20), (144, 24), (192, 32), (96, 16)] {
        // With the place that Windows would like: it carries it over, and does not send the message without one.
        let place = RECT::default();
        send(app.hidden, WM_DPICHANGED, dpi << 16 | dpi, &raw const place as isize);
        looks(&app, &Look { size, ..usual(Shows::Number) }, "a picture of its own");
    }
    // Three digits have no room: the full battery stands there.
    app.steer("battery 254");
    refresh(&app);
    let full = Look { battery: 100, ..usual(Shows::Number) };
    looks(&app, &full, "the full battery");
    assert_eq!(points(&full), points(&Look { shows: Shows::Battery, ..full }));
}

#[test]
fn its_color_is_that_of_the_taskbar_and_changes_when_windows_tells() {
    hidden();
    let home = Home::new();
    let app = with_window(&home, "keep_in_tray = yes\ntray_icon = mouse-battery\n", "");
    let white = usual(Shows::MouseBattery);
    let black = Look { colours: Colours::on_taskbar(true), ..white };
    let mode = HighContrast { background: [0; 3], text: [255; 3] };
    looks(&app, &white, "white on a dark taskbar");
    let drawn = icon(&app).drawn;
    app.steer("light taskbar on");
    // Something else happens, and Windows has told nothing: nobody looks.
    refresh(&app);
    app.settle();
    assert_eq!(icon(&app).drawn, drawn, "not looked at again and again");
    send(app.hidden, WM_SETTINGCHANGE, 0, 0);
    looks(&app, &black, "black on a light one");
    app.steer("contrast on");
    send(app.hidden, WM_SYSCOLORCHANGE, 0, 0);
    looks(&app, &Look { colours: Colours::high_contrast(mode), ..white }, "the colors of high contrast");
    app.steer("asleep");
    app.pretend(Pretend::Connection(Connection::Asleep));
    let away = Look { mark: Some(Mark::Unreachable), colours: Colours::high_contrast(mode), ..white };
    looks(&app, &away, "in high contrast also the mark");
    let colors: std::collections::BTreeSet<u32> = seen(&icon(&app).points).into_iter().map(|p| p & 0xFF_FFFF).collect();
    assert_eq!(colors.into_iter().collect::<Vec<_>>(), [0, 0xFF_FFFF], "only the two of the mode");
    app.pretend(Pretend::Connection(Connection::Ready));
    app.steer("contrast off");
    send(app.hidden, WM_THEMECHANGED, 0, 0);
    looks(&app, &black, "as before");
    app.steer("light taskbar off");
    send(app.hidden, WM_SETTINGCHANGE, 0, 0);
    looks(&app, &white, "as at first");
}

#[test]
fn a_low_battery_has_its_mark_also_without_the_notification() {
    hidden();
    let home = Home::new();
    let app = with_window(&home, "keep_in_tray = yes\n", "battery 41");
    let without = usual(Shows::Mouse);
    let low = Look { mark: Some(Mark::Low), ..without };
    tells(&app, "Myelin Mouse \u{B7} Battery 16% \u{B7} Stage 3, 1600 DPI");
    looks(&app, &without, "above the level");
    app.steer("battery 38");
    refresh(&app);
    tells(&app, "Myelin Mouse \u{B7} Battery 15% \u{B7} Stage 3, 1600 DPI");
    looks(&app, &low, "at the level");
    assert!(notified(&app).is_empty(), "the notification is off");
    app.steer("battery 105");
    refresh(&app);
    looks(&app, &without, "charged");
    // The level is a setting, and another one counts at once.
    choose(&app, &[LOW]);
    app.go_to("Power");
    let level = app.field("Notify me at, %");
    level.enter("41");
    looks(&app, &low, "at the new level");
    level.enter("40");
    looks(&app, &without, "above it again");
}

#[test]
fn it_is_drawn_again_only_when_it_looks_different() {
    hidden();
    let home = Home::new();
    let app = with_window(&home, "keep_in_tray = yes\n", "");
    looks(&app, &usual(Shows::Mouse), "the mouse");
    let drawn = icon(&app).drawn;
    // Much happens, and the plain mouse stays the plain mouse.
    app.steer("battery 100");
    for _ in 0..3 {
        refresh(&app);
        send(app.hidden, WM_SETTINGCHANGE, 0, 0);
        send(app.hidden, WM_DISPLAYCHANGE, 32, 0);
    }
    app.group("Active stage").choose("2, 800");
    tells(&app, "Myelin Mouse \u{B7} Battery 39% \u{B7} Stage 2, 800 DPI");
    app.go_to("Power");
    app.settle();
    assert_eq!(icon(&app).drawn, drawn);
    // The number of the stage does change.
    choose(&app, &[ICON, "Active stage"]);
    looks(&app, &Look { stage: 2, ..usual(Shows::Stage) }, "the stage");
    assert_eq!(icon(&app).drawn, drawn + 1);
    choose(&app, &[ICON, "Active stage"]);
    app.settle();
    assert_eq!(icon(&app).drawn, drawn + 1, "chosen already");
}

#[test]
fn it_is_back_when_the_taskbar_is_a_new_one() {
    hidden();
    let home = Home::new();
    let app = in_tray(&home, "keep_in_tray = yes\ntray_icon = stage\n", "");
    looks(&app, &usual(Shows::Stage), "the stage");
    let before = icon(&app);
    for _ in 0..2 {
        comes_back(app.hidden, app.id());
        looks(&app, &usual(Shows::Stage), "the same");
        assert_eq!(icon(&app).tip, before.tip);
    }
    // It can still be used.
    menu(&app).close();
    // Explorer tells the same when only the scale of its screen changed, and still has the icon.
    let created = common::wide("TaskbarCreated");
    // SAFETY: the text has a zero at its end and lives until the call returns.
    let created = unsafe { RegisterWindowMessageW(windows::core::PCWSTR(created.as_ptr())) };
    send(app.hidden, created, 0, 0);
    looks(&app, &usual(Shows::Stage), "there is one, as before");
    menu(&app).close();
}

/// As at sign-in, when the taskbar is not there yet or too busy. The switch stays on, the program can be reached, and
/// the icon comes by itself.
#[test]
fn when_windows_refuses_the_icon_the_program_goes_on_and_the_icon_comes_later() {
    hidden();
    let home = Home::new();
    let mut app = with_window(&home, "", "");
    let refused = |app: &App| {
        app.state();
        icon_of(app.id()).is_none()
    };
    refuse(app.id(), true);
    choose(&app, &[KEEP]);
    assert_eq!(switches(&app), [true, false, false]);
    assert!(refused(&app) && app.messages().is_empty(), "nobody could do anything about it");
    // Without window and icon it is still there, and another start brings the window.
    post(app.window, WM_CLOSE, 0, 0);
    until_so("the window is gone", || app.main_window().is_none());
    assert!(!app.has_ended() && refused(&app));
    let mut second = start_this(common::program().as_ref(), &home, &["--quiet"], "");
    until("the second one ends", || second.try_wait().expect("it"));
    app.window = until("the window", || app.main_window());
    // A taskbar that comes tells so.
    refuse(app.id(), false);
    app.settle();
    assert!(refused(&app), "nobody asks again and again");
    comes_back(app.hidden, app.id());
    looks(&app, &usual(Shows::Mouse), "it has come");
    tells(&app, "Myelin Mouse \u{B7} Battery 41% \u{B7} Stage 3, 1600 DPI");
    menu(&app).close();
    choose(&app, &[KEEP]);
    until_so("it is gone", || icon_of(app.id()).is_none());

    // One that was only too busy tells nothing: the icon comes with the next thing it has to show.
    refuse(app.id(), true);
    choose(&app, &[KEEP]);
    assert!(refused(&app));
    refuse(app.id(), false);
    app.group("Active stage").choose("1, 400");
    looks(&app, &usual(Shows::Mouse), "it has come");
    tells(&app, "Myelin Mouse \u{B7} Battery 41% \u{B7} Stage 1, 400 DPI");
}

// --- Tooltip and menu

#[test]
fn tooltip_and_menu_say_what_the_mouse_does_or_why_it_cannot_be_reached() {
    hidden();
    let home = Home::new();
    let app = in_tray(&home, "keep_in_tray = yes\ntray_icon = battery\n", "");
    tells(&app, "Myelin Mouse \u{B7} Battery 41% \u{B7} Stage 3, 1600 DPI");
    assert_eq!(read(&app), ["- Battery 41%", OPEN, QUIT]);
    let look = usual(Shows::Battery);
    looks(&app, &look, "the battery");
    let away = Look { mark: Some(Mark::Unreachable), ..look };
    for (state, why, shows) in [
        (Connection::Looking, "Looking for the mouse...", Shows::Battery),
        (Connection::Asleep, "Mouse asleep", Shows::Battery),
        (Connection::Synapse, "Synapse running", Shows::Battery),
        (Connection::Lost, "Not answering", Shows::Battery),
        // Then nothing is known of it any more.
        (Connection::NoMouse, "No mouse", Shows::Mouse),
    ] {
        app.pretend(Pretend::Connection(state));
        tells(&app, &format!("Myelin Mouse \u{B7} {why}"));
        looks(&app, &Look { shows, ..away }, why);
        assert_eq!(read(&app), [&format!("- {why}"), OPEN, QUIT]);
    }
    app.pretend(Pretend::Connection(Connection::Ready));
    looks(&app, &look, "as before");
    assert_eq!(read(&app), ["- Battery 41%", OPEN, QUIT]);
}

#[test]
fn before_a_mouse_was_found_nothing_is_told_of_it() {
    hidden();
    let home = Home::new();
    let app = in_tray(&home, "keep_in_tray = yes\ntray_icon = stage-battery\n", "unplugged");
    tells(&app, "Myelin Mouse \u{B7} No mouse");
    assert_eq!(read(&app), ["- No mouse", OPEN, QUIT]);
    let mouse = Look { mark: Some(Mark::Unreachable), ..usual(Shows::Mouse) };
    looks(&app, &mouse, "no stage that nobody read");
    // It comes, and Windows tells so.
    app.steer("receiver");
    send(app.hidden, WM_DEVICECHANGE, DBT_DEVNODES_CHANGED as usize, 0);
    looks(&app, &usual(Shows::StageBattery), "everything is read");
    assert_eq!(read(&app), ["- Battery 41%", OPEN, QUIT]);
}

#[test]
fn a_battery_that_was_not_read_is_not_told() {
    hidden();
    let home = Home::new();
    put_up();
    home.remember("keep_in_tray = yes\ntray_icon = number\n");
    let app = App::of(start_this(common::program().as_ref(), &home, &["--quiet"], "refuse 07/80"));
    tells(&app, "Myelin Mouse \u{B7} Stage 3, 1600 DPI");
    looks(&app, &usual(Shows::Mouse), "the plain mouse, and not 0");
    assert_eq!(read(&app)[0], "- Battery unknown");
    choose(&app, &[ICON, "Stage and battery"]);
    looks(&app, &usual(Shows::Stage), "the stage alone");
}

#[test]
fn synapse_is_told_by_itself() {
    hidden();
    let home = Home::new();
    let app = with_window(&home, "keep_in_tray = yes\n", "");
    looks(&app, &usual(Shows::Mouse), "the mouse");
    app.steer("synapse on");
    tells(&app, "Myelin Mouse \u{B7} Synapse running");
    looks(&app, &Look { mark: Some(Mark::Unreachable), ..usual(Shows::Mouse) }, "hollow");
    app.steer("synapse off");
    tells(&app, "Myelin Mouse \u{B7} Battery 41% \u{B7} Stage 3, 1600 DPI");
    looks(&app, &usual(Shows::Mouse), "as before");
}

#[test]
fn a_click_opens_the_window_and_only_the_right_button_the_menu() {
    hidden();
    let home = Home::new();
    let mut app = in_tray(&home, "keep_in_tray = yes\n", "");
    // The wheel pressed, the pointer over it, the buttons as such: nothing.
    for event in [WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_RBUTTONUP] {
        icon(&app).tell(event, 900, 500);
        app.settle();
        assert!(app.main_window().is_none() && app.menu().is_none(), "{event:#x}");
    }
    for click in [NIN_SELECT, NIN_SELECT | NINF_KEY] {
        icon(&app).tell(click, 900, 500);
        app.window = until("the window", || app.main_window());
        app.settle();
        assert_eq!(app.state()["screen"], "Overview");
        // Behind another program, or minimized: it comes to the front, and stays one.
        // Without `NOACTIVE` Windows makes the next window on the desktop the active one, which can be that of another
        // test, and closes the menu that test has open.
        // SAFETY: only a number is passed.
        let _ = unsafe { ShowWindow(app.window, SW_SHOWMINNOACTIVE) };
        until_so("it is minimized", || is_small(app.window));
        icon(&app).tell(click, 900, 500);
        until_so("it is back", || !is_small(app.window));
        app.settle();
        assert_eq!(windows_of(app.id(), "MyelinMouse").len(), 1);
        assert_eq!(app.focus(), Some(app.window), "it has the keyboard");
        post(app.window, WM_CLOSE, 0, 0);
        until_so("the window is gone", || app.main_window().is_none());
    }
    menu(&app).choose(&[OPEN]);
    until("the window", || app.main_window());
}

/// Windows once left a window unseen that the program had opened. Whoever asks for the window then has to get it.
#[test]
fn a_window_that_is_open_and_not_seen_comes_back() {
    hidden();
    let home = Home::new();
    let app = with_window(&home, "keep_in_tray = yes\n", "");
    let click = || icon(&app).tell(NIN_SELECT, 900, 500);
    let start = || {
        let mut second = start_this(common::program().as_ref(), &home, &["--quiet"], "");
        until("the second one ends", || second.try_wait().expect("it"));
    };
    let ways: [(&str, &dyn Fn()); 2] = [("a click on the icon", &click), ("a second start", &start)];
    for (what, asks) in ways {
        // SAFETY: only a number is passed.
        let _ = unsafe { ShowWindow(app.window, SW_HIDE) };
        assert!(!is_visible(app.window) && app.state()["open"] == true);
        asks();
        app.settle();
        assert!(is_visible(app.window), "{what}");
        assert_eq!(windows_of(app.id(), "MyelinMouse"), [app.window], "it is the same one");
    }
}

/// Windows puts a new window behind another one, and forgets to show it when that one goes at the same moment. It is
/// the shadow under a menu that another program has just closed.
#[test]
fn a_window_comes_also_when_somebody_closes_a_menu_at_that_moment() {
    const PRETEND: u32 = WM_APP + 3;
    hidden();
    let home = Home::new();
    let mut app = in_tray(&home, "keep_in_tray = yes\n", "");
    let click = |app: &App| icon(app).tell(NIN_SELECT, 900, 500);
    let start = |_: &App| {
        let mut second = start_this(common::program().as_ref(), &home, &["--quiet"], "");
        until("the second one ends", || second.try_wait().expect("it"));
    };
    type Asks<'a> = &'a dyn Fn(&App);
    let ways: [(&str, Asks); 2] = [("a click on the icon", &click), ("a second start", &start)];
    for (what, asks) in ways {
        send(app.hidden, PRETEND, 22, 0);
        asks(&app);
        app.window = until(what, || app.main_window());
        assert_eq!(app.state()["open"], true);
        post(app.window, WM_CLOSE, 0, 0);
        until_so("the window is gone", || app.main_window().is_none());
    }
}

fn is_small(window: HWND) -> bool {
    // SAFETY: only a number is passed.
    unsafe { IsIconic(window) }.as_bool()
}

#[test]
fn the_menu_opens_beside_the_icon_and_whole_on_the_screen() {
    hidden();
    let home = Home::new();
    let app = in_tray(&home, "keep_in_tray = yes\n", "");
    // SAFETY: only numbers are passed.
    let (wide, high) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    for (x, y) in [(wide - 200, high - 20), (wide - 5, high - 5), (900, 500), (3, 3)] {
        icon(&app).tell(WM_CONTEXTMENU, x, y);
        let menu = Menu::opened(&app);
        // Windows shows it a moment before it puts it into its place.
        until_so("in its place", || {
            let RECT { left, top, right, bottom } = place(app.menu().expect("the menu"));
            let beside = (left == x || right == x || left == 0) && (top == y || bottom == y || bottom == high);
            beside && left >= 0 && top >= 0 && right <= wide && bottom <= high
        });
        menu.close();
    }
}

#[test]
fn the_menu_has_the_colors_of_the_programs_also_when_no_window_was_open() {
    hidden();
    for (first, then) in [("off", "on"), ("on", "off")] {
        let home = Home::new();
        let app = in_tray(&home, "keep_in_tray = yes\n", &format!("light apps {first}"));
        tells(&app, "Myelin Mouse \u{B7} Battery 41% \u{B7} Stage 3, 1600 DPI");
        for light in [first, then] {
            app.steer(&format!("light apps {light}"));
            send(app.hidden, WM_SETTINGCHANGE, 0, 0);
            let menu = menu(&app);
            let window = app.menu().expect("the menu");
            let ground = until("its picture", || Some(ground_of(window)).filter(|&color| color != 0));
            assert_eq!(ground & 0xFF > 0x80, light == "on", "light programs {light}, at first {first}: {ground:#x}");
            menu.close();
        }
    }
}

/// The color of a menu beside its first row; black when it has not drawn itself. It is asked plainly to do so: the way
/// `Picture` goes sometimes gives nothing for a menu while the computer is busy.
fn ground_of(menu: HWND) -> u32 {
    let r = place(menu);
    // SAFETY: the bitmap is as large as what is drawn, and everything made here is given back.
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, r.right - r.left, r.bottom - r.top);
        let before = SelectObject(dc, bitmap.into());
        let done = PrintWindow(menu, dc, PRINT_WINDOW_FLAGS(0)).as_bool();
        let color = if done { GetPixel(dc, r.right - r.left - 8, 14).0 } else { 0 };
        SelectObject(dc, before);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        color
    }
}

/// Windows asks how the real button stands when a menu opens, so whoever works at the computer could spoil the tests.
#[test]
fn a_menu_hears_the_arrows_while_somebody_holds_the_mouse_button() {
    hidden();
    let home = Home::new();
    let app = in_tray(&home, "keep_in_tray = yes\n", "");
    tells(&app, "Myelin Mouse \u{B7} Battery 41% \u{B7} Stage 3, 1600 DPI");
    let mut held = [0u8; 256];
    held[usize::from(VK_LBUTTON.0)] = 0x80;
    // SAFETY: only this thread's input is tied to the program's, for that moment, on a desktop of their own.
    unsafe {
        let (mine, its) = (GetCurrentThreadId(), GetWindowThreadProcessId(app.hidden, None));
        assert!(AttachThreadInput(mine, its, true).as_bool(), "the keys of the program");
        SetKeyboardState(&held).expect("the button");
        menu(&app).choose(&[OPEN]);
        let _ = AttachThreadInput(mine, its, false);
    }
    until_so("the window", || app.main_window().is_some());
}

#[test]
fn a_click_while_a_question_is_open_leads_to_the_question() {
    hidden();
    let home = Home::new();
    let app = with_window(&home, "keep_in_tray = yes\nlow_battery = yes\n", "");
    icon(&app);
    choose(&app, &[KEEP]);
    let question = app.question();
    let dialog = app.dialog().expect("the question");
    for _ in 0..2 {
        icon(&app).tell(NIN_SELECT, 900, 500);
        app.settle();
        let front = app.focus().map(|focus| {
            // SAFETY: only numbers are passed.
            unsafe { GetAncestor(focus, GA_ROOT) }
        });
        assert_eq!(front, Some(dialog), "the window behind it takes nothing");
    }
    question.answer("Cancel");
    assert!(icon_of(app.id()).is_some());
}

// --- The switches

#[test]
fn what_needs_the_tray_asks_for_it() {
    hidden();
    for row in [START, LOW] {
        let home = Home::new();
        // With no mouse at all.
        put_up();
        let app = App::of(start_this(common::program().as_ref(), &home, &["--quiet"], "unplugged"));
        until_so("no mouse", || app.state()["connection"] == "no mouse");
        let (before, asked_before) = (saved(&home), asked(&app));
        choose(&app, &[row]);
        let question = app.question();
        let texts = question.texts();
        assert_eq!(texts[0], NEEDS);
        assert!(texts[1].starts_with(row), "{texts:?}");
        assert_eq!(question.buttons(), ["Keep in tray", "Cancel"]);
        question.answer("Cancel");
        assert_eq!(switches(&app), [false; 3], "{row}");
        assert_eq!((icon_of(app.id()), saved(&home), asked(&app)), (None, before, asked_before), "{row}");

        choose(&app, &[row]);
        app.question().answer("Keep in tray");
        tells(&app, "Myelin Mouse \u{B7} No mouse");
        assert_eq!(switches(&app), [true, row == START, row == LOW]);
        assert_eq!(asked(&app), if row == START { vec![entry()] } else { vec![] });
        // Off and on again it asks nothing.
        choose(&app, &[row]);
        assert_eq!(switches(&app), [true, false, false]);
        choose(&app, &[row]);
        assert!(app.dialog().is_none() && switches(&app) == [true, row == START, row == LOW]);
        if row == START {
            assert_eq!(asked(&app), [entry(), "run entry removed".into(), entry()]);
        }
    }
}

#[test]
fn switching_the_tray_off_takes_along_what_needs_it() {
    hidden();
    let home = Home::new();
    let app = with_window(&home, "keep_in_tray = yes\nlow_battery = yes\nstart_with_windows = yes\n", "");
    icon(&app);
    let before = saved(&home);
    assert_eq!(asked(&app), [entry()], "at the start Windows' entry is made as the settings say");
    choose(&app, &[KEEP]);
    let question = app.question();
    assert_eq!(
        (question.texts()[0].as_str(), question.buttons()),
        (GOES, vec!["Switch them off".into(), "Cancel".into()])
    );
    question.cancel();
    assert_eq!((switches(&app), saved(&home)), ([true; 3], before));
    assert!(icon_of(app.id()).is_some());
    choose(&app, &[KEEP]);
    app.question().answer("Switch them off");
    until_so("the icon is gone", || icon_of(app.id()).is_none());
    assert_eq!(switches(&app), [false; 3]);
    assert!(asked(&app).contains(&"run entry removed".to_owned()));
}

#[test]
fn a_switch_that_was_refused_stays_as_it_was() {
    hidden();
    // Windows does not take the entry.
    let home = Home::new();
    let app = with_window(&home, "keep_in_tray = yes\n", "refuse run");
    choose(&app, &[START]);
    app.message(NOT_SAVED);
    assert_eq!(switches(&app), [true, false, false]);
    app.steer("accept run");
    choose(&app, &[START]);
    until_so("the message goes", || app.messages().is_empty());
    app.steer("refuse run");
    choose(&app, &[START]);
    app.message(NOT_SAVED);
    assert_eq!(switches(&app), [true, true, false], "nor can it be taken away");
    drop(app);

    // The disk does not take the settings.
    let home = Home::new();
    let app = with_window(&home, "keep_in_tray = yes\n", "");
    icon(&app);
    fs::remove_file(home.settings()).expect("the settings");
    fs::create_dir(home.settings()).expect("something in their place");
    for (way, wanted) in [
        (vec![KEEP], usual(Shows::Mouse)),
        (vec![LOW], usual(Shows::Mouse)),
        (vec![ICON, "Battery"], usual(Shows::Mouse)),
    ] {
        choose(&app, &way);
        app.message(NOT_SAVED);
        assert_eq!(switches(&app), [true, false, false], "{way:?}");
        looks(&app, &wanted, "as before");
    }
}

#[test]
fn a_low_battery_is_told_by_windows_once() {
    hidden();
    let home = Home::new();
    let app = with_window(&home, "keep_in_tray = yes\nlow_battery = yes\n", "");
    let at = |level: u8| {
        app.steer(&format!("battery {level}"));
        let percent = (u32::from(level) * 100 + 127) / 255;
        refresh(&app);
        until_so("it is read", || app.state()["battery"] == percent);
    };
    let low =
        |percent: u8, then: &str| format!("Mouse battery low | Basilisk V3 X HyperSpeed: {percent}% left. {then}");
    let (soon, last) = ("Replace or recharge its battery soon.", "It will switch off soon.");
    let mut wanted = Vec::new();
    // 20, 15, 14, 5, 4, 30 and 15 percent.
    for (level, told) in [
        (51, None),
        (38, Some(low(15, soon))),
        (36, None),
        (13, Some(low(5, last))),
        (10, None),
        (77, None),
        (38, Some(low(15, soon))),
    ] {
        at(level);
        wanted.extend(told);
        assert_eq!(notified(&app), wanted, "at {level} of 255");
    }
}

// --- The program without its window

#[test]
fn closed_the_program_stays_with_its_icon_and_a_second_start_opens_it() {
    hidden();
    let home = Home::new();
    let mut app = with_window(&home, "keep_in_tray = yes\n", "");
    icon(&app);
    // In the middle of a write too the window is gone when the closing returns.
    app.steer("stop at write");
    app.group("Active stage").choose("1, 400");
    app.steer("stopped");
    send(app.window, WM_CLOSE, 0, 0);
    assert!(!is_visible(app.window));
    app.steer("go");
    tells(&app, "Myelin Mouse \u{B7} Battery 41% \u{B7} Stage 1, 400 DPI");
    assert!(!app.has_ended() && app.state()["open"] == false);

    // At sign-in nothing happens, else the window comes. The other program ends.
    for (words, opens) in [(vec!["--tray"], false), (vec!["--quiet"], true)] {
        let mut second = start_this(common::program().as_ref(), &home, &words, "");
        let end = until("the second one ends", || second.try_wait().expect("it"));
        assert_eq!(end.code(), Some(0), "{words:?}");
        app.settle();
        assert_eq!(app.main_window().is_some(), opens, "{words:?}");
    }
    app.window = app.main_window().expect("the window");
    assert_eq!(app.state()["screen"], "Overview");
    assert_eq!(app.group("Active stage").chosen().as_deref(), Some("1, 400"));

    // With the tray off, closing ends it.
    choose(&app, &[KEEP]);
    until_so("the icon is gone", || icon_of(app.id()).is_none());
    post(app.window, WM_CLOSE, 0, 0);
    until_so("it ends", || app.has_ended());
}

/// `Quit`, the end of the session and the setup end it, and a write that has begun is finished first. The icon goes at
/// once, while the program is still there: of one that has ended nobody could say whether its icon was left behind.
#[test]
fn however_it_ends_the_icon_goes_and_a_write_is_finished() {
    type End = fn(&App);
    hidden();
    // The last row. The program answers nobody any more while it waits for the end of the write.
    let quit = |app: &App| {
        assert_eq!(menu(app).rows().last().map(|row| row.text.clone()).as_deref(), Some(QUIT));
        let menu = app.menu().expect("the menu");
        post(menu, WM_KEYDOWN, VK_UP.0 as usize, 1);
        app.settle();
        post(menu, WM_KEYDOWN, VK_RETURN.0 as usize, 1);
    };
    let session = |app: &App| post(app.hidden, WM_ENDSESSION, 1, 0);
    let setup = |app: &App| {
        assert_eq!(send(app.hidden, WM_QUERYENDSESSION, 0, ENDSESSION_CLOSEAPP as isize), 1);
        post(app.hidden, WM_ENDSESSION, 1, ENDSESSION_CLOSEAPP as isize);
    };
    let closed = |app: &App| post(app.hidden, WM_CLOSE, 0, 0);
    let ends: [(&str, End); 4] =
        [("Quit", quit), ("the session", session), ("the setup", setup), ("asked to close", closed)];
    for (how, end) in ends {
        let home = Home::new();
        let kept = format!("kept in {}", home.path().join("mouse.txt").display());
        let mut app = with_window(&home, "keep_in_tray = yes\n", &kept);
        tells(&app, "Myelin Mouse \u{B7} Battery 41% \u{B7} Stage 3, 1600 DPI");
        app.steer("stop at write");
        app.group("Active stage").choose("2, 800");
        app.steer("stopped");
        send(app.window, WM_CLOSE, 0, 0);
        app.window = app.hidden;
        let steer = app.steering();
        end(&app);
        until_so("the icon is gone", || icon_of(app.id()).is_none());
        assert!(!app.has_ended(), "{how}: the write is finished first");
        steer("go");
        until_so("it ends", || app.has_ended());
        drop(app);
        let app = in_tray(&home, "keep_in_tray = yes\n", &kept);
        assert!(app.steer("holds 04/86").starts_with("02"), "{how}: the mouse has it");
    }
}

#[test]
fn it_starts_with_windows_as_its_entry_says() {
    hidden();
    put_up();
    let settings = "keep_in_tray = yes\nstart_with_windows = yes\n";
    // The program was moved: the entry names another one.
    let home = Home::new();
    let app = in_tray(&home, settings, r"run entry C:\elsewhere\MyelinMouse.exe --tray");
    assert_eq!(asked(&app), [entry()]);
    // Started this way there is an icon and no window.
    tells(&app, "Myelin Mouse \u{B7} Battery 41% \u{B7} Stage 3, 1600 DPI");
    assert!(app.main_window().is_none());
    drop(app);
    // One that is right already is left alone, and one that nobody wants goes.
    let right = format!("run entry {}", entry().trim_start_matches("run entry "));
    let home = Home::new();
    assert_eq!(asked(&in_tray(&home, settings, &right)), [""; 0]);
    let home = Home::new();
    assert_eq!(asked(&in_tray(&home, "keep_in_tray = yes\n", &right)), ["run entry removed"]);
}

#[test]
fn features_says_how_to_keep_the_icon_in_sight() {
    hidden();
    let home = Home::new();
    let app = with_window(&home, "", "");
    app.button("Features").click();
    until_so("Features", || app.features().is_some());
    let listed = app.asks("parts features");
    let names: Vec<&str> = listed.as_array().into_iter().flatten().filter_map(|part| part["name"].as_str()).collect();
    let row = names.iter().find(|name| name.starts_with(&format!("{KEEP}: "))).expect("its row");
    assert!(
        row.ends_with(
            "Windows may put a new icon in the hidden icons (^); drag it onto the taskbar to keep it in sight."
        ),
        "{row}"
    );
    for name in [ICON, START] {
        assert!(names.iter().any(|row| row.starts_with(&format!("{name}: "))), "{name} in {names:#?}");
    }
}
