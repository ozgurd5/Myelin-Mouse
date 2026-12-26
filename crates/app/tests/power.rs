//! The Power screen, on the recorded mouse.

mod common;

use std::fs;
use std::path::Path;

use common::screen::place;
use common::{hidden, program, screen, start_this, until_so, App, Home};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_F5, VK_RIGHT, VK_TAB};

const NEEDS_TRAY: &str = "Needs Myelin Mouse in the tray, which is off. Switching this on asks to turn it on.";
const NOTIFICATION: &str = "Low battery notification";
/// The settings of somebody who is told when the battery is low.
const NOTIFIED: &str = "keep_in_tray = yes\nlow_battery = yes\n";

/// The screen, with these settings of the program and this mouse from the beginning.
fn power(home: &Home, settings: &str, outside: &str) -> App {
    if !settings.is_empty() {
        home.remember(settings);
    }
    App::on_outside(home, "Power", outside)
}

fn undo(app: &App, message: &str, back: &str) {
    app.message(message).button("Undo").click();
    app.message(back);
}

#[test]
fn it_can_be_read_told_apart_and_reached() {
    hidden();
    for (settings, outside) in [("", ""), (NOTIFIED, "battery 23;hold 07/83 0122")] {
        let home = Home::new();
        screen::stands(&power(&home, settings, outside));
    }
}

#[test]
fn the_battery_is_told_with_when_it_was_read_and_whether_it_is_low() {
    hidden();
    let home = Home::new();
    let app = power(&home, "", "");
    assert!(app.says("41%") && app.says("Read just now") && !app.says("Low"));
    // 15% is where it is called low, also while the notification is off.
    for (level, percent, low) in [("41", "16%", false), ("38", "15%", true), ("23", "9%", true)] {
        app.steer(&format!("battery {level}"));
        app.press(VK_F5, &[]);
        until_so("it is read", || app.says(percent));
        assert_eq!(app.says("Low"), low, "{percent}");
    }
}

#[test]
fn the_reading_of_the_battery_grows_old_without_any_news() {
    hidden();
    let home = Home::new();
    let app = power(&home, "", "");
    app.steer("battery read earlier 118000");
    app.press(VK_F5, &[]);
    until_so("it is read", || app.says("Read 1 minute ago"));
    until_so("a minute is full", || app.says("Read 2 minutes ago"));
}

#[test]
fn what_was_not_read_is_unknown_and_the_rest_can_be_used() {
    hidden();
    let home = Home::new();
    let app = App::of(start_this(Path::new(program()), &home, &["--quiet"], "refuse 07/80;refuse 07/81"));
    until_so("the mouse is read", || app.state()["holds"]["power.sleep"].is_object());
    app.settle();
    app.go_to("Power");
    // The battery, and the limits of the other.
    until_so("both", || app.parts().iter().filter(|part| part["name"] == "Unknown").count() == 2);
    assert!(app.slider("Low power mode from").is_grey() && app.field("Low power mode from, %").is_grey());
    assert_eq!(app.field("Low power mode from, %").text(), "", "no number that nobody has read");
    // It can be used, but nothing is written while not everything can be saved before.
    app.field("Sleep after, min").enter("8");
    app.message("Couldn't change the sleep timer. Couldn't save a backup, so nothing was changed.");
    assert_eq!(app.field("Sleep after, min").text(), "5");
}

#[test]
fn the_sleep_timer_goes_in_half_minutes_and_shows_what_lies_between_exactly() {
    hidden();
    let home = Home::new();
    let app = power(&home, "", "");
    let (slider, field) = (app.slider("Sleep after"), app.field("Sleep after, min"));
    assert!(slider.number() == 5.0 && field.text() == "5" && app.says("1 to 15 minutes"));
    assert_eq!(app.writes(|| field.enter("7.5")), ["07/03 01C2"]);
    assert!(field.text() == "7.5" && app.says("1 to 15 minutes"));
    undo(&app, "Sleep timer set to 7 min 30 s", "Sleep timer back to 5 min");
    assert_eq!(app.steer("holds 07/83"), "012C");
    assert_eq!(app.writes(|| slider.drag_to(12.5)), ["07/03 02EE"]);
    app.message("Sleep timer set to 12 min 30 s");
    for (typed, holds, says) in [("20", "0384", "15 min"), ("0", "003C", "1 min")] {
        assert_eq!(app.writes(|| field.enter(typed)), [format!("07/03 {holds}")]);
        app.message(&format!("Sleep timer set to {says}"));
    }
    // Other software set a time that lies on no step.
    app.steer("hold 07/83 0122");
    app.press(VK_F5, &[]);
    until_so("it is read", || app.says("now 4 min 50 s"));
    assert!(!app.says("1 to 15 minutes"));
    assert_eq!((field.text().as_str(), slider.text().as_str()), ("4.83", "4 min 50 s"));
    slider.focus();
    assert_eq!(app.writes(|| app.press(VK_RIGHT, &[])), ["07/03 012C"], "on to the next step");
    undo(&app, "Sleep timer set to 5 min", "Sleep timer back to 4 min 50 s");
    assert_eq!(app.steer("holds 07/83"), "0122");
}

#[test]
fn what_is_no_number_and_esc_write_nothing() {
    hidden();
    let home = Home::new();
    let app = power(&home, "", "");
    for (name, held) in [("Sleep after, min", "5"), ("Low power mode from, %", "5")] {
        let field = app.field(name);
        assert_eq!(app.writes(|| field.enter("abc")), [""; 0], "{name}");
        assert_eq!(field.text(), held);
        let sent = app.writes(|| {
            field.type_text("9");
            app.press(VK_ESCAPE, &[]);
            assert_eq!(field.text(), held);
            app.press(VK_TAB, &[]);
        });
        assert_eq!(sent, [""; 0], "{name}");
        assert_eq!(field.text(), held);
    }
}

#[test]
fn a_number_is_taken_when_its_box_is_left() {
    hidden();
    let home = Home::new();
    let app = power(&home, "", "");
    app.field("Sleep after, min").type_text("9");
    assert_eq!(app.writes(|| app.press(VK_TAB, &[])), ["07/03 021C"]);
    app.message("Sleep timer set to 9 min");
}

#[test]
fn low_power_begins_between_1_and_100_percent_and_goes_back_to_the_very_level() {
    hidden();
    let home = Home::new();
    // 14 of 255 reads 5%, but 5% is written as 13.
    let app = power(&home, "", "hold 07/81 0E");
    let (slider, field) = (app.slider("Low power mode from"), app.field("Low power mode from, %"));
    assert!(slider.number() == 5.0 && field.text() == "5" && app.says("1% to 100%"));
    assert_eq!(app.writes(|| slider.drag_to(30.0)), ["07/01 4D"]);
    undo(&app, "Low power mode threshold set to 30%", "Low power mode threshold back to 5%");
    assert_eq!(app.steer("holds 07/81"), "0E");
    for (typed, holds, says) in [("0", "03", "1%"), ("100", "FF", "100%"), ("101", "FF", "100%"), ("1", "03", "1%")] {
        app.writes(|| field.enter(typed));
        assert_eq!(app.steer("holds 07/81"), holds, "{typed}");
        app.message(&format!("Low power mode threshold set to {says}"));
    }
}

#[test]
fn a_refused_change_says_so_and_the_keyboard_goes_back_to_its_slider() {
    hidden();
    let home = Home::new();
    let app = power(&home, "", "");
    for (refused, name, typed, setting) in [
        ("07/03", "Sleep after", "10", ("the sleep timer", "Sleep timer", "10 min", "5 min")),
        (
            "07/01",
            "Low power mode from",
            "20",
            ("the low power mode threshold", "Low power mode threshold", "20%", "5%"),
        ),
    ] {
        let (inside, first, to, before) = setting;
        let unit = if name == "Sleep after" { "min" } else { "%" };
        let field = app.field(&format!("{name}, {unit}"));
        app.steer(&format!("refuse {refused}"));
        field.enter(typed);
        let message = app.message(&format!("Couldn't change {inside}. The mouse refused {to}."));
        assert_eq!(field.text(), "5", "what the mouse holds");
        app.steer(&format!("accept {refused}"));
        message.button("Try again").click();
        let done = app.message(&format!("{first} set to {to}"));
        assert!(app.slider(name).has_keyboard() && !message.is_there());
        field.focus();
        done.button("Undo").click();
        app.message(&format!("{first} back to {before}"));
        assert!(app.slider(name).has_keyboard());
    }
}

#[test]
fn while_a_time_is_written_it_is_shown_and_can_be_changed() {
    hidden();
    let home = Home::new();
    let app = power(&home, "", "");
    app.steer("stop at write");
    app.field("Sleep after, min").enter("10");
    app.steer("stopped");
    assert!(app.has("status", "writing...") && !app.says("1 to 15 minutes"));
    assert_eq!((app.slider("Sleep after").number(), app.steer("holds 07/83").as_str()), (10.0, "012C"));
    app.field("Sleep after, min").enter("11");
    app.steer("go");
    app.message("Sleep timer set to 11 min");
    app.until_mouse_holds("07/83", "0294");
    until_so("it is done", || !app.has("status", "writing..."));
}

// --- The notification

/// Whether the switch on the page is on, once it was seen that the row of the menu says the same.
#[track_caller]
fn is_on(app: &App) -> bool {
    let ticked = app.check(NOTIFICATION).is_ticked();
    let state = app.state();
    assert_eq!(state["settings"]["low_battery"], ticked, "one state");
    ticked
}

#[test]
fn the_notification_asks_for_the_tray_it_needs() {
    hidden();
    let home = Home::new();
    let app = power(&home, "", "");
    assert!(app.says(NEEDS_TRAY) && !is_on(&app));
    let at = app.field("Notify me at, %");
    assert!(at.is_grey() && at.help() == "Low battery notification is off.");
    app.check(NOTIFICATION).click();
    let question = app.question();
    assert_eq!(
        question.texts(),
        [
            "Keep Myelin Mouse in the tray?",
            "Low battery notification needs Myelin Mouse to stay in the tray after you close the window."
        ]
    );
    question.answer("Cancel");
    assert!(!is_on(&app) && app.says(NEEDS_TRAY) && app.state()["settings"]["tray"] == false);
    app.check(NOTIFICATION).click();
    app.question().answer("Keep in tray");
    until_so("both are on", || is_on(&app) && app.state()["settings"]["tray"] == true);
    assert!(!app.says(NEEDS_TRAY) && !app.field("Notify me at, %").is_grey());
    // Off again it asks nothing, and the tray stays.
    app.check(NOTIFICATION).click();
    until_so("it is off", || !is_on(&app));
    assert!(app.state()["settings"]["tray"] == true && app.field("Notify me at, %").is_grey());
    app.check(NOTIFICATION).click();
    until_so("it is on", || is_on(&app));
}

#[test]
fn switched_off_from_the_menu_it_is_off_on_the_page() {
    hidden();
    let home = Home::new();
    let app = power(&home, NOTIFIED, "");
    assert!(is_on(&app));
    app.button("Menu").menu().choose(&["Keep Myelin Mouse in the tray"]);
    app.question().answer("Switch them off");
    until_so("it is off", || !is_on(&app));
    assert!(app.says(NEEDS_TRAY));
}

#[test]
fn its_level_is_taken_from_10_to_50_percent_and_anything_else_goes_back() {
    hidden();
    let home = Home::new();
    let app = power(&home, NOTIFIED, "");
    let field = app.field("Notify me at, %");
    let saved = || {
        let text = fs::read_to_string(home.settings()).expect("the settings");
        text.lines().find(|line| line.starts_with("low_battery_at")).map(str::to_owned)
    };
    assert!(field.text() == "15" && app.says("You'll get a second one at 5%."));
    for (typed, held) in [
        ("20", 20),
        ("60", 20),
        ("9", 20),
        ("10", 10),
        ("51", 10),
        ("50 %", 50),
        ("abc", 50),
        ("20.5", 50),
        ("300", 50),
        ("", 50),
    ] {
        assert_eq!(app.writes(|| field.enter(typed)), [""; 0], "it is no setting of the mouse");
        assert_eq!(field.text(), held.to_string(), "after {typed:?}");
        let was_taken = typed.trim_end_matches(" %") == held.to_string();
        let said = if was_taken { vec![] } else { vec!["Choose a level from 10% to 50%.".to_owned()] };
        assert_eq!(app.messages(), said, "after {typed:?}");
        assert_eq!(saved(), Some(format!("low_battery_at = {held}")), "after {typed:?}");
    }
    field.type_text("25");
    app.press(VK_ESCAPE, &[]);
    assert_eq!(field.text(), "50");
    field.type_text("30");
    app.press(VK_TAB, &[]);
    assert_eq!(field.text(), "30", "taken when the box is left");
    // The battery is called low from there on.
    assert!(!app.says("Low"));
    field.enter("41");
    until_so("41% is low now", || app.says("Low"));
    assert!(app.messages().is_empty(), "{:?}", app.messages());
}

#[test]
fn everything_stands_where_the_design_has_it() {
    hidden();
    let home = Home::new();
    let app = power(&home, &format!("{NOTIFIED}last_place = 0 0 960 600\n"), "");
    assert_eq!(place(&app, "words", "41%")[..2], [160, 113]);
    for (role, name, at) in [
        ("button", "About Sleep after", [252, 181, 24, 24]),
        ("field", "Sleep after, min", [160 + 755 - 36 - 72, 185, 72, 28]),
        ("button", "About Low power mode from", [316, 229, 24, 24]),
        ("field", "Low power mode from, %", [160 + 755 - 36 - 72, 233, 72, 28]),
        ("check", NOTIFICATION, [160, 324, 216, 26]),
        ("button", "About Low battery notification", [384, 325, 24, 24]),
        ("field", "Notify me at, %", [268, 353, 56, 28]),
    ] {
        assert_eq!(place(&app, role, name), at, "{name}");
    }
}

#[test]
fn features_lists_what_the_page_does() {
    hidden();
    let home = Home::new();
    let app = power(&home, "", "");
    app.button("Features").click();
    until_so("Features", || app.features().is_some());
    let listed = app.asks("parts features").to_string();
    for row in ["Sleep after: How long", "Low power mode from: Below", "Low battery notification: A Windows"] {
        assert!(listed.contains(row), "{row}");
    }
}
