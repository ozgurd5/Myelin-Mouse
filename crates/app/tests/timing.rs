//! What takes a certain time in the running program: how long something stays, how soon something is gone, what is done
//! while nothing happens. `tools/check.ps1` runs these alone: beside other tests they could fail for nothing.

mod common;

use std::thread;
use std::time::{Duration, Instant};

use common::picture::Picture;
use common::{
    at, button, cycles, hidden, inside, is_visible, place, post, send, start, until, until_so, windows_of, App,
    Connection, Home, Pretend,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const HOVER: u32 = 0x02A1;

#[test]
fn the_tooltip_comes_after_half_a_second_and_goes_with_its_button() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let text = |window: HWND| {
        let mut reader = [0u16; 100];
        // SAFETY: WM_GETTEXT is carried over by Windows; the buffer lives here.
        let long = send(window, WM_GETTEXT, 100, reader.as_mut_ptr() as isize);
        String::from_utf16_lossy(&reader[..long as usize])
    };
    let hover = |n: i32| {
        let (x, y) = button(&app, n);
        app.pretend(Pretend::Pointer(false, x, y));
        assert!(app.tip().is_none() || n == 0, "not at once");
        post(app.window, HOVER, 0, at(x, y));
        until("the tooltip", || app.tip())
    };
    let tip = hover(1);
    assert_eq!(text(tip), "Features (F1)");
    let (r, window) = (place(tip), inside(app.window));
    let (x, _) = button(&app, 1);
    assert!((r.left + r.right - 2 * (window.left + x)).abs() <= 2, "centered: {r:?}, button at {}", window.left + x);
    assert_eq!(r.top, window.top + 35 + 4, "4 below the button");
    Picture::of(tip, true).keep("tip-dark");
    // From one to the next without waiting. After five seconds the first is gone, and there is nothing to go on from:
    // on a busy computer that can happen between two steps, and then nothing was tried.
    let (x, y) = button(&app, 0);
    let next = until("a try that was quick enough", || {
        app.pretend(Pretend::Pointer(false, 300, 300));
        let begun = Instant::now();
        hover(1);
        app.pretend(Pretend::Pointer(false, x, y));
        let next = app.tip().map(text);
        (begun.elapsed() < Duration::from_secs(5)).then_some(next)
    });
    assert_eq!(next.as_deref(), Some("Menu"), "without a key only the name");
    app.pretend(Pretend::Pointer(false, x, y + 200));
    assert!(app.tip().is_none(), "gone with the pointer");

    app.pretend(Pretend::Connection(Connection::NoMouse));
    let grey = hover(2);
    assert_eq!(text(grey), "Refresh (F5)", "a grey one has it too");
    app.down(app.window, 400, 300);
    assert!(app.tip().is_none(), "gone at a click");
    hover(1);
    app.pretend(Pretend::Scale(144));
    assert!(app.tip().is_none(), "gone with a new scale");
    app.pretend(Pretend::Scale(96));
    app.pretend(Pretend::Pointer(false, 300, 300));
    hover(1);
    send(app.window, WM_ACTIVATE, WA_INACTIVE as usize, 0);
    app.settle();
    assert!(app.tip().is_none(), "gone when another program comes to the front");
    let (shown, is_there) = until("a try that was quick enough", || {
        app.pretend(Pretend::Pointer(false, 300, 300));
        let shown = Instant::now();
        hover(1);
        thread::sleep(Duration::from_millis(3500));
        let is_there = app.tip().is_some();
        (shown.elapsed() < Duration::from_secs(5)).then_some((shown, is_there))
    });
    assert!(is_there, "it stays 5 seconds");
    until_so("it goes by itself", || app.tip().is_none());
    // A busy computer may be late with it, but never early.
    let stood = shown.elapsed();
    assert!(stood > Duration::from_millis(4900) && stood < Duration::from_secs(12), "{stood:?}");
}

#[test]
fn a_confirmation_goes_after_three_seconds_and_a_failure_stays() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    app.steer("messages go");
    app.pretend(Pretend::Failed);
    app.pretend(Pretend::Confirmed);
    until_so("both stand there", || app.pretend(Pretend::Notices) == 2);
    Picture::of(app.window, false).keep("messages");
    let (shown, stand) = until("a try that was quick enough", || {
        let shown = Instant::now();
        app.pretend(Pretend::Confirmed);
        let at_first = app.pretend(Pretend::Notices);
        thread::sleep(Duration::from_millis(2300));
        let stand = [at_first, app.pretend(Pretend::Notices)];
        (shown.elapsed() < Duration::from_secs(3)).then_some((shown, stand))
    });
    assert_eq!(stand, [2, 2], "a new confirmation takes the place of the old one, and stays");
    until_so("the confirmation goes", || app.pretend(Pretend::Notices) == 1);
    // A busy computer may be late with it, but never early.
    let stood = shown.elapsed();
    assert!(stood > Duration::from_millis(2900) && stood < Duration::from_secs(9), "{stood:?}");

    // While the pointer is on it, its time stands still.
    app.pretend(Pretend::Confirmed);
    let text = app.messages().into_iter().find(|text| text.starts_with("Stage")).expect("the confirmation");
    let [left, top, ..] = app.message(&text).corners();
    app.pretend(Pretend::Pointer(false, left + 5, top + 5));
    thread::sleep(Duration::from_millis(3600));
    assert_eq!(app.pretend(Pretend::Notices), 2, "somebody may be reading it");
    app.pretend(Pretend::Pointer(false, 60, 600));
    until_so("then it goes", || app.pretend(Pretend::Notices) == 1);
}

#[test]
fn while_nothing_happens_nothing_runs() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    // A few seconds, or as many as somebody wants who looks closely.
    let long = std::env::var("MYELIN_IDLE").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    app.steer("messages go");
    app.pretend(Pretend::Confirmed);
    until_so("the message has gone, and its timer with it", || app.pretend(Pretend::Notices) == 0);
    app.settle();
    // Synapse is looked for every five seconds, and Windows itself wakes a program once in a while. A millisecond of
    // work has some millions.
    let most = 1_000_000 + 100_000 * long;
    let other = Home::new();
    other.remember("keep_in_tray = yes\r\n");
    let tray = App::in_the_tray(start(&other, &["--tray"]));
    until_so("the mouse is read", || tray.is_read());
    let apps = [&app, &tray];
    let measure = |_| {
        let before = apps.map(cycles);
        thread::sleep(Duration::from_secs(long));
        [cycles(&app) - before[0], cycles(&tray) - before[1]]
    };
    // On a busy computer the same work can take many times the cycles. What really runs is there every time.
    let mut used = Vec::new();
    let is_quiet = (0..3).map(measure).any(|cycles| {
        used.push(cycles);
        cycles.iter().all(|cycles| *cycles < most)
    });
    assert!(is_quiet, "{used:?} processor cycles with the window and in the tray, each in {long} s");
}

/// Synapse is looked for every five seconds with the window, and every minute without one, however it came to that.
#[test]
fn without_a_window_it_looks_less_often() {
    hidden();
    let homes = [Home::new(), Home::new()];
    homes.iter().for_each(|home| home.remember("keep_in_tray = yes\r\n"));
    let closed = App::start(&homes[1], &[]);
    post(closed.window, WM_CLOSE, 0, 0);
    until_so("the window is gone", || closed.main_window().is_none());
    let apps = [App::in_the_tray(start(&homes[0], &["--tray"])), closed];
    let connection = |app: &App| app.state()["connection"].as_str().expect("a word").to_owned();
    for app in &apps {
        until_so("the mouse is read", || app.is_read());
    }
    // The look that was due when the window closed still comes.
    thread::sleep(Duration::from_millis(5500));
    apps.iter().for_each(|app| assert_eq!(app.steer("synapse on"), "ok"));
    // Longer than with a window.
    thread::sleep(Duration::from_millis(6500));
    assert_eq!(apps.each_ref().map(connection), ["ready", "ready"], "started in the tray, and closed into it");
    for (app, home) in apps.iter().zip(&homes) {
        let mut second = start(home, &["--quiet"]);
        until_so("the second start ends", || second.try_wait().expect("it").is_some());
        until_so("with the window it is noticed soon", || connection(app) == "synapse");
    }
}

#[test]
fn closing_ends_it_and_the_window_goes_at_once() {
    hidden();
    let home = Home::new();
    let mut app = App::start(&home, &[]);
    app.steer("stop at write");
    app.press(VK_TAB, &[]);
    while app.focus() != Some(app.page()) {
        app.press(VK_TAB, &[]);
    }
    app.press(VK_RIGHT, &[]);
    app.steer("stopped");
    let steer = app.steering();
    let begun = Instant::now();
    post(app.window, WM_CLOSE, 0, 0);
    until_so("the window is gone", || !is_visible(app.window));
    assert!(begun.elapsed() < Duration::from_millis(500), "at once: {:?}", begun.elapsed());
    assert!(!app.has_ended(), "a write is finished first");
    // A start meanwhile waits for that end, and then is the one.
    let second = start(&home, &["--quiet"]);
    thread::sleep(Duration::from_millis(700));
    assert!(!app.has_ended() && windows_of(second.id(), "MyelinMouseHidden").is_empty(), "both wait");
    assert_eq!(steer("go"), "ok");
    until_so("the first one ends", || app.has_ended());
    let second = App::of(second);
    drop(second);
}
