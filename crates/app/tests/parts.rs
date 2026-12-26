//! What finds and uses the parts of the window for every other test, tried on the page that has them all.

mod common;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Duration;

use common::parts::wait_only;
use common::{hidden, screen, until_so, App, Connection, Home, Pretend};
use serde_json::{json, Value as Json};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

fn all(home: &Home) -> App {
    App::start(home, &["--controls"])
}

/// What the page was told last.
fn last(app: &App) -> String {
    let parts = app.parts();
    let told = parts.iter().filter_map(|part| part["name"].as_str()).find_map(|name| name.split_once(" times, last: "));
    told.expect("what was told").1.trim().to_owned()
}

/// Why this fails.
fn why(act: impl FnOnce()) -> String {
    let failed = catch_unwind(AssertUnwindSafe(act)).expect_err("it has to fail");
    failed.downcast_ref::<String>().cloned().unwrap_or_default()
}

#[test]
fn each_kind_is_found_and_used_by_its_name() {
    hidden();
    let home = Home::new();
    let app = all(&home);

    app.check("Wake on lift").click();
    assert!(app.check("Wake on lift").is_ticked());

    let rate = app.group("Report rate");
    assert_eq!(rate.chosen().as_deref(), Some("1000 Hz, every 1 ms"));
    // The same names stand in a grey group beside it.
    rate.choose("500 Hz, every 2 ms");
    assert_eq!(last(&app), "rate.1 Pressed");
    assert!(app.group("Grey report rate").choice("125 Hz, every 8 ms").is_grey());
    app.list("Kind of action").choose("Nothing");
    assert_eq!(last(&app), "kind.3 Pressed");

    let slider = app.slider("Sleep after");
    slider.drag_to(12.5);
    assert_eq!((slider.number(), last(&app).as_str()), (12.5, "sleep.0 Slid(12.5)"));
    let field = app.field("Sleep after, min");
    assert_eq!(field.text(), "12.5");
    field.type_text("7");
    assert_eq!((field.text().as_str(), last(&app).as_str()), ("7", "sleep.0 Slid(12.5)"), "nothing is taken yet");
    field.enter("8");
    assert_eq!(last(&app), "sleep.0 Typed(\"8\")");

    // Below the end of the page, and up again.
    app.list("Exchanges").choose("14:02:12, set stages, refused");
    assert_eq!(last(&app), "log.1 Pressed");
    let label = app.list("Controls of the mouse").choice_beginning("Wheel click: ");
    label.click();
    assert!(label.is_chosen());
    app.button("Show more").click();
    assert!(app.button("Show more").is_open() && app.says("This is more."));

    let note = app.message("The sensitivity is 1200 DPI, which is not one of the stages.");
    note.button("Back to stage 2").click();
    until_so("it is gone", || !note.is_there());
    assert!(app.messages().is_empty());
}

#[test]
fn the_keyboard_comes_to_what_is_named() {
    hidden();
    let home = Home::new();
    let app = all(&home);
    for part in [app.check("A check box alone"), app.slider("Hue"), app.field("Color value"), app.button("Press")] {
        part.focus();
        assert!(part.has_keyboard());
    }
    let track = app.group("Media").choice("Volume up");
    track.focus();
    assert!(track.has_keyboard() && !track.is_chosen(), "going there chooses nothing");
    app.press(VK_SPACE, &[]);
    assert!(track.is_chosen());
}

/// The program of a trial does not tell when it has dealt with the click before the text.
#[test]
fn what_is_typed_replaces_what_stood_there_without_waiting() {
    hidden();
    let home = Home::new();
    let mut app = App::on(&home, "Lighting");
    app.for_a_trial = true;
    let field = app.field("Brightness, %");
    for round in 0..300 {
        field.type_text(["0", "100", "50"][round % 3]);
    }
}

/// Whoever works here may hold a key while the tests run. The program asks for the real keyboard only when it is told to.
#[test]
fn the_real_keyboard_counts_only_when_a_test_wants_it() {
    hidden();
    for (real, wanted) in [(false, "Ctrl"), (true, "Ctrl+Shift")] {
        let home = Home::new();
        let app = App::on(&home, "Buttons");
        app.list("Controls of the mouse").choice_beginning("Top button: ").click();
        app.list("Kind of action").choose("Keyboard key or shortcut");
        let recorder = app.recorder("Key or shortcut");
        if real {
            app.steer("keys real");
        }
        let mut held = [0u8; 256];
        (held[usize::from(VK_SHIFT.0)], held[usize::from(VK_LSHIFT.0)]) = (0x80, 0x80);
        // SAFETY: only this thread's input is tied to the program's, for that moment, on a desktop of their own.
        unsafe {
            let theirs = GetWindowThreadProcessId(app.hidden, None);
            assert!(AttachThreadInput(GetCurrentThreadId(), theirs, true).as_bool(), "the keys of the program");
            SetKeyboardState(&held).expect("the keys");
            recorder.click();
            SetKeyboardState(&[0; 256]).expect("the keys");
            let _ = AttachThreadInput(GetCurrentThreadId(), theirs, false);
        }
        app.stroke(VK_CONTROL, 0x1D, true);
        assert_eq!(recorder.text(), wanted, "the real one: {real}");
    }
}

#[test]
fn menus_and_questions_are_answered_by_their_words() {
    hidden();
    let home = Home::new();
    let app = all(&home);
    let menu = app.drop_down("Other keys").menu();
    let rows: Vec<String> = menu.rows().into_iter().map(|row| row.text).collect();
    assert!(rows.len() > 1, "{rows:?}");
    let second = rows[1].clone();
    menu.choose(&[&second]);
    until_so("it is told", || last(&app) == "key.2 Pressed");

    let menu = app.button("Menu").menu();
    assert!(menu.row("Undo all changes...").grey && menu.row("Features").key == "F1");
    menu.choose(&["Features"]);
    until_so("Features", || app.features().is_some());
    app.press(VK_ESCAPE, &[]);
    app.button("Menu").menu().close();

    app.button("Press").click();
    let question = app.question();
    assert_eq!(question.texts(), ["Do it?", "Nothing happens."]);
    assert_eq!(question.buttons(), ["Do it", "Do something else", "Cancel"]);
    question.answer("Do something else");
    until_so("the answer", || last(&app).contains("Answered(Some(1))"));
    app.button("Press").click();
    app.question().answer("Cancel");
    until_so("the answer", || last(&app).contains("Answered(None)"));
}

#[test]
fn what_is_written_is_told_and_that_nothing_is_too() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let slider = app.slider("Sensitivity");
    let sent = app.writes(|| {
        slider.focus();
        app.press(VK_RIGHT, &[]);
    });
    // The stages, and the sensitivity that is active with them: 1650 is 0672.
    let [stages, active] = sent.as_slice() else { panic!("{sent:?}") };
    assert!(stages.starts_with("04/06 ") && stages.contains("0672"), "{sent:?}");
    assert!(active.starts_with("04/05 ") && active.contains("0672"), "{sent:?}");
    app.message("Stage 3 set to 1650 DPI").button("Undo").click();
    app.message("Stage 3 back to 1600 DPI");
    assert_eq!(app.writes(|| app.go_to("Power")), [""; 0]);
}

/// A wrong name tells what is there, and at which line of the test.
#[test]
fn a_failure_says_what_is_there_instead() {
    hidden();
    let home = Home::new();
    let app = all(&home);
    wait_only(Duration::from_millis(100));
    let text = why(|| app.button("Pres").click());
    assert!(text.starts_with("there is no button \"Pres\", but") && text.contains("\n  button \"Press\""), "{text}");
    let text = why(|| app.button("Grey").click());
    assert!(text.starts_with("button \"Grey\" is grey"), "{text}");
    let text = why(|| drop(app.part("words", "min")));
    assert!(text.starts_with("words \"min\" is not the only one:"), "{text}");
    let text = why(|| app.slider("Sensitivity").drag_to(1601.0));
    assert!(text.starts_with("no place on the line of slider \"Sensitivity\" gives 1601"), "{text}");
}

/// The page has one of every kind, so what is told of it is told of every screen.
#[test]
fn what_a_test_is_told_is_what_a_reader_is_told() {
    hidden();
    let home = Home::new();
    let app = all(&home);
    screen::has_one_of_each_name(&app);
    screen::can_be_walked_round(&app);
    screen::as_a_reader_has_it(&app);
    // Not from the top, where the places are the same with and without scrolling.
    app.list("Exchanges").corners();
    screen::as_a_reader_has_it(&app);
    for connection in [Connection::Lost, Connection::NoMouse] {
        app.pretend(Pretend::Connection(connection));
        screen::as_a_reader_has_it(&app);
    }
    // Its fields are made anew when the mouse is back, and are told by their names again.
    app.pretend(Pretend::Connection(Connection::Ready));
    screen::as_a_reader_has_it(&app);
}

#[test]
fn what_is_cut_or_lies_over_something_is_found() {
    let part = |role: &str, name: &str, place: [i32; 4]| json!({ "role": role, "name": name, "place": place });
    // Two letters are 16 wide, and a list lies under its rows.
    let right = [
        part("list", "Rows", [20, 0, 100, 52]),
        part("row", "One", [20, 0, 100, 26]),
        part("row", "Two", [20, 26, 100, 52]),
        part("words", "41", [20, 60, 36, 78]),
    ];
    let look = |more: Json| screen::faults_among(&[&right[..], &[more]].concat(), (20, 100), 96);
    assert_eq!(look(part("words", "5%", [40, 60, 56, 78])), [""; 0]);
    assert_eq!(look(part("words", "5%", [40, 60, 55, 78])), ["cut: 5%"]);
    assert_eq!(look(part("words", "5%", [30, 60, 46, 78])), ["over each other: 41 and \"5%\""]);
    assert_eq!(look(part("button", "Undo", [90, 60, 101, 88])), ["outside: Undo"]);
    assert_eq!(look(part("button", "Undo", [19, 80, 60, 108])), ["outside: Undo"]);
}

#[test]
fn no_screen_has_such_a_fault_at_its_first_size() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Overview");
    for name in app.list("Screens").choices() {
        app.go_to(&name);
        assert_eq!(screen::faults(&app, 96), [""; 0], "{name}");
    }
}

/// What docs/ADD_YOUR_MOUSE.md tells whoever writes a feature of their own.
#[test]
fn settings_that_only_one_mouse_has_can_be_seen_without_that_mouse() {
    hidden();
    let home = Home::new();
    let app = App::start_outside(&home, &["--own-settings"], "");
    for (screen, setting) in [("Performance", "performance.debounce"), ("Power", "power.wake_time")] {
        app.go_to(screen);
        until_so("its section", || app.has("heading", "Also on this mouse"));
        assert!(app.parts().iter().any(|part| part["name"] == setting), "{setting} on {screen}");
    }
}
