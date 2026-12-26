//! What the program copies, on a clipboard of the tests' own. It is the only file whose tests may use one.

mod common;

use std::thread;
use std::time::{Duration, Instant};

use common::turn::Turn;
use common::{has_own_clipboard, hidden_with_clipboard, new_job, until, watcher, App, Home, Pretend};
use serde_json::Value as Json;
use windows::core::w;
use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::JobObjects::AssignProcessToJobObject;
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_SPACE;
use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE};

/// Of the tests that use this clipboard, in whatever program.
const TURN: &str = "MyelinMouseTestsClipboard";

#[test]
fn the_program_runs_where_the_clipboard_is_its_own() {
    hidden_with_clipboard();
    assert!(has_own_clipboard());
    let home = Home::new();
    let app = App::start(&home, &[]);
    assert_eq!(common::title(app.window), "Basilisk V3 X HyperSpeed - Myelin Mouse");
}

/// The clipboard, for as long as this is kept. There is one, so its tests wait for each other, also for those of this
/// program in another folder: only an administrator may give a window station a name, and without one Windows gives the
/// same to all who are signed in here.
#[track_caller]
fn alone() -> Turn {
    Turn::wait(TURN, Duration::from_secs(300)).unwrap_or_else(|why| panic!("{why}"))
}

/// Presses the button of the page with this name.
fn press(app: &App, name: &str) {
    let parts = app.asks("parts");
    let its = |p: &&Json| p["window"] == "page" && p["name"] == name && p["role"] == "button";
    let part = parts.as_array().into_iter().flatten().find(its).expect("the button");
    app.pretend(Pretend::Focus(part["key"].as_i64().expect("a number") as i32));
    app.press(VK_SPACE, &[]);
    app.settle();
}

fn messages(app: &App) -> Vec<(String, String)> {
    let state = app.state();
    let text = |message: &Json, key: &str| message[key].as_str().unwrap_or_default().to_owned();
    state["messages"].as_array().into_iter().flatten().map(|m| (text(m, "kind"), text(m, "text"))).collect()
}

/// Waits until this is the only message.
#[track_caller]
fn until_it_says(app: &App, kind: &str, text: &str) {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let said = messages(app);
        if said == [(kind.to_owned(), text.to_owned())] {
            return;
        }
        assert!(Instant::now() < end, "it does not say {text:?} but {said:?}");
        thread::sleep(Duration::from_millis(3));
    }
}

/// What lies on the clipboard, as another program gets it.
fn copied() -> Option<String> {
    // SAFETY: the clipboard is open for this thread until the end, and what it holds is a text that ends with a zero.
    unsafe {
        until("the clipboard", || OpenClipboard(None).ok());
        let data = GetClipboardData(u32::from(CF_UNICODETEXT.0)).ok().map(|data| HGLOBAL(data.0));
        let text = data.map(|data| {
            let at = GlobalLock(data).cast::<u16>();
            let long = (0..).take_while(|n| *at.add(*n) != 0).count();
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(at, long));
            let _ = GlobalUnlock(data);
            text
        });
        CloseClipboard().expect("closed");
        text
    }
}

/// While another program holds the clipboard, it is said that nothing was copied. Of that and "Copied" only what was
/// last stands there.
#[test]
fn a_text_is_copied_with_the_ends_of_lines_that_windows_has() {
    hidden_with_clipboard();
    let _alone = alone();
    let home = Home::new();
    let app = App::start(&home, &["--controls"]);
    let refused = || {
        // SAFETY: nothing is passed; it is closed by the same thread.
        unsafe {
            OpenClipboard(None).expect("the clipboard");
            EmptyClipboard().expect("empty");
            press(&app, "Copy");
            until_it_says(&app, "failed", "Couldn't copy. Another program is using the clipboard.");
            CloseClipboard().expect("closed");
        }
        assert_eq!(copied(), None);
    };
    refused();
    press(&app, "Copy");
    until_it_says(&app, "done", "Copied");
    assert_eq!(copied().as_deref(), Some("First line\r\nSecond line: ğ, 0x1F"));
    refused();
}

#[test]
fn copy_all_gives_what_the_mouse_says_about_itself_and_the_version() {
    hidden_with_clipboard();
    let _alone = alone();
    let home = Home::new();
    let app = App::on_outside(&home, "Device", "bluetooth");
    press(&app, "Copy all");
    until_it_says(&app, "done", "Copied");
    let lines = [
        "Model: Razer Basilisk V3 X HyperSpeed",
        "Ids: 068E:00BA",
        "Serial number: RECORDED0001",
        "Firmware: 1.0",
        "Connection: Bluetooth",
        "Mode: Normal",
        concat!("Myelin Mouse ", env!("CARGO_PKG_VERSION")),
    ];
    assert_eq!(copied(), Some(lines.join("\r\n")));
}

/// Three lines for each exchange, in the order in which they happened: what it was, all that was sent and all that came
/// back.
#[test]
fn the_exchanges_are_copied_with_all_their_bytes() {
    hidden_with_clipboard();
    let _alone = alone();
    let home = Home::new();
    let app = App::on(&home, "Device");
    press(&app, "Show the exchanges");
    let happened = app.asks("exchanges");
    press(&app, "Copy");
    until_it_says(&app, "done", "Copied");
    let text = copied().expect("a text");
    let lines: Vec<&str> = text.split("\r\n").collect();
    let happened = happened.as_array().expect("a list");
    assert_eq!(lines.len(), 3 * happened.len(), "{text}");
    for (said, one) in lines.chunks(3).zip(happened) {
        let command = one[0].as_str().expect("a command");
        assert_eq!(said[0].split("  ").nth(1), Some(command));
        for (line, name, first) in [(said[1], "  sent      ", "00 1F"), (said[2], "  received  ", "02 1F")] {
            let bytes: Vec<&str> = line.strip_prefix(name).expect("what it is").split(' ').collect();
            assert_eq!((bytes.len(), bytes[..2].join(" ").as_str()), (90, first), "{line}");
            assert_eq!(format!("{}/{}", bytes[6], bytes[7]), command);
        }
    }
    let battery = lines.iter().position(|line| line.ends_with("  07/80  battery · read  ok")).expect("the battery");
    // 41 % is 0x69 of 0xFF, the second byte of the answer.
    assert!(lines[battery + 2].contains(" 07 80 00 69 "), "{}", lines[battery + 2]);

    press(&app, "Clear");
    press(&app, "Copy"); // It is grey, so it leaves the clipboard as it is.
    assert_eq!(copied(), Some(text));
}

/// Somebody else is another thread here: Windows asks which one has the turn.
#[test]
fn whoever_else_runs_these_tests_waits() {
    hidden_with_clipboard();
    let _alone = alone();
    let comes_in = || Turn::wait(TURN, Duration::ZERO).is_ok();
    assert!(!thread::spawn(comes_in).join().expect("asked"));
}

/// The clipboard here is in the place of the person's.
#[test]
fn a_clipboard_that_the_tests_took_is_noticed() {
    hidden_with_clipboard();
    let _alone = alone();
    let job = new_job();
    // SAFETY: the texts are literals, the window is this thread's own and goes at the end.
    unsafe {
        AssignProcessToJobObject(job, GetCurrentProcess()).expect("this process is in the job");
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            None,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
        .expect("a window");
        assert_eq!(watcher::seen_here(job), None);
        OpenClipboard(Some(window)).expect("the clipboard");
        EmptyClipboard().expect("now it is ours");
        CloseClipboard().expect("closed");
        assert_eq!(watcher::seen_here(job), Some(format!("process {} has the clipboard", std::process::id())));
        DestroyWindow(window).expect("gone");
    }
}
