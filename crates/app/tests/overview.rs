//! The Overview screen, on the recorded mouse. The last tests look at Lighting and Power too: what fits in the window
//! and what is remembered is one question for the three.

mod common;

use std::path::Path;

use common::picture::Picture;
use common::screen::{faults, place};
use common::{hidden, post, program, screen, start_this, until_so, App, Home, Pretend};
use serde_json::Value as Json;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_F5;
use windows::Win32::UI::WindowsAndMessaging::WM_CLOSE;

const OFF: &str = "00000000000000000000";
const REACTIVE: &str = "0500020144D62C000000";
/// Every control at its usual job: what `02/8C` reads of each that has another at the start.
const USUAL: [(&str, &str); 4] =
    [("04", "01010400000000"), ("05", "01010500000000"), ("39", "0C010000000000"), ("60", "00000000000000")];
const STOPPED: &str = "The mouse stopped answering; it may be asleep. Move it, then try again.";

/// The program with Overview, as it opens.
fn overview(home: &Home, outside: &str) -> App {
    let app = App::of(start_this(Path::new(program()), home, &["--quiet"], outside));
    until_so("the mouse is read", || app.is_read());
    app.settle();
    app
}

/// Everything that is said below a heading, up to the next one, in the order of the page.
fn below(app: &App, heading: &str) -> Vec<String> {
    let parts: Vec<Json> = app.parts().into_iter().filter(|part| part["window"] == "page").collect();
    let begins = parts.iter().position(|part| part["role"] == "heading" && part["name"] == heading);
    let after = &parts[begins.unwrap_or_else(|| panic!("no {heading}")) + 1..];
    let its = after.iter().take_while(|part| part["role"] != "heading").filter(|part| part["role"] == "words");
    its.map(|part| part["name"].as_str().expect("words").to_owned()).collect()
}

fn undo(app: &App, message: &str, back: &str) {
    app.message(message).button("Undo").click();
    app.message(back);
}

#[test]
fn it_can_be_read_told_apart_and_reached() {
    hidden();
    // With every notice too.
    for outside in ["", "hold 02/8C:60 06010B00000000;hold 04/85 05DC05DC;refuse 0F/02"] {
        let home = Home::new();
        let app = overview(&home, outside);
        if !outside.is_empty() {
            app.button("Light off").click();
            app.message("Couldn't change the wheel light. The mouse refused Off.").button("Close").click();
            assert_eq!(app.messages().len(), 3);
        }
        screen::stands(&app);
    }
}

#[test]
fn this_mouse_says_what_it_is_and_how_it_does() {
    hidden();
    let home = Home::new();
    let app = overview(&home, "");
    let says = ["Basilisk V3 X HyperSpeed", "Connection: USB receiver", "Battery: 41%", "Sleeps after: 5 min"];
    assert_eq!(below(&app, "This mouse"), says);
    assert!(app.has("picture", "The mouse from above"));
    app.steer("hold 07/83 0122");
    app.press(VK_F5, &[]);
    until_so("it is read", || app.says("Sleeps after: 4 min 50 s"));

    let home = Home::new();
    let app = overview(&home, "bluetooth");
    assert_eq!(below(&app, "This mouse")[1], "Connection: Bluetooth");
    assert!(app.says("Report rate only through the receiver"));
}

#[test]
fn what_was_not_read_is_unknown_and_the_rest_can_be_used() {
    hidden();
    let home = Home::new();
    let refused = ["07/80", "07/83", "04/86", "00/85", "0F/84", "02/8C"].map(|command| format!("refuse {command}"));
    let app = App::of(start_this(Path::new(program()), &home, &["--quiet"], &refused.join(";")));
    until_so("the light is read", || app.has("picture", "Wheel light: Spectrum"));
    assert!(app.says("Battery: Unknown") && app.says("Sleeps after: Unknown"));
    assert_eq!(below(&app, "Sensitivity"), ["Unknown", "Report rate unknown"]);
    assert_eq!(below(&app, "Buttons"), ["Unknown"], "not that every control does its usual job");
    assert_eq!(below(&app, "Lighting"), ["Spectrum", "Brightness unknown"]);
    assert!(!app.has("group", "Active stage"));
    assert!(!app.button("Light off").is_grey());
}

#[test]
fn a_stage_is_made_active_with_its_button() {
    hidden();
    let home = Home::new();
    let app = overview(&home, "");
    let stages = app.group("Active stage");
    assert_eq!(stages.choices(), ["1, 400", "2, 800", "3, 1600", "4, 3200", "5, 6400"]);
    assert_eq!(
        (below(&app, "Sensitivity").join("; ").as_str(), stages.chosen().as_deref()),
        ("Stage 3, 1600 DPI; Report rate 1000 Hz", Some("3, 1600"))
    );
    assert_eq!(app.writes(|| stages.choose("3, 1600")), [""; 0], "it is active already");
    let before = app.steer("holds 04/86");
    stages.choose("1, 400");
    let done = app.message("Stage 1 is active, 400 DPI");
    assert!(app.says("Stage 1, 400 DPI") && stages.chosen().as_deref() == Some("1, 400"));
    assert_eq!(app.steer("holds 04/85"), "01900190");
    stages.choice("5, 6400").focus();
    done.button("Undo").click();
    app.message("Stage 3 is active, 1600 DPI");
    assert_eq!((app.steer("holds 04/86"), stages.chosen().as_deref()), (before, Some("3, 1600")));
    assert!(stages.choice("1, 400").has_keyboard(), "it goes back to what was changed");
}

#[test]
fn two_values_of_a_stage_stand_below_each_other() {
    hidden();
    let home = Home::new();
    let app = overview(&home, "hold 04/86 0202010190019000000203200190000003064006400000");
    let stages = app.group("Active stage");
    assert_eq!(
        (stages.choices(), stages.chosen().as_deref()),
        (["1, 400", "2, 800, × 400"].map(String::from).to_vec(), Some("2, 800, × 400"))
    );
    assert!(app.says("Stage 2, 800 × 400 DPI"));
    stages.choose("1, 400");
    app.message("Stage 1 is active, 400 DPI");
}

#[test]
fn the_light_goes_off_and_comes_back_as_it_was() {
    hidden();
    let home = Home::new();
    let app = overview(&home, &format!("hold 0F/82 {REACTIVE};hold 0F/84 54"));
    assert_eq!(below(&app, "Lighting"), ["Reactive, #44D62C, speed 2", "Brightness 33%"]);
    assert_eq!(app.writes(|| app.button("Light off").click()).len(), 1);
    assert_eq!(app.steer("holds 0F/82"), OFF);
    undo(&app, "Wheel light set to Off", "Wheel light back to Reactive, #44D62C, speed 2");
    assert!(app.button("Light off").has_keyboard());
    app.button("Light off").click();
    app.message("Wheel light set to Off");
    assert!(app.says("Off") && app.has("picture", "Wheel light: Off") && !app.has("button", "Light off"));
    app.button("Light on").click();
    app.message("Wheel light set to Reactive, #44D62C, speed 2");
    assert_eq!(app.steer("holds 0F/82"), REACTIVE);
    assert!(app.has("button", "Light off") && !app.has("button", "Light on"));

    app.steer("refuse 0F/02");
    app.button("Light off").click();
    let message = app.message("Couldn't change the wheel light. The mouse refused Off.");
    assert!(app.has("button", "Light off"));
    app.steer("accept 0F/02");
    message.button("Try again").click();
    app.message("Wheel light set to Off");
    assert!(app.button("Light on").has_keyboard());
}

#[test]
fn a_light_that_was_never_seen_on_is_not_offered() {
    hidden();
    let home = Home::new();
    let app = overview(&home, &format!("hold 0F/82 {OFF}"));
    assert_eq!(below(&app, "Lighting")[0], "Off");
    assert!(!app.has("button", "Light on") && !app.has("button", "Light off"));
}

#[test]
fn only_controls_that_do_another_job_are_listed() {
    hidden();
    let home = Home::new();
    let app = overview(&home, "");
    let mut listed = below(&app, "Buttons");
    listed.sort();
    assert_eq!(
        listed,
        [
            "HyperShift button: Mute",
            "Thumb button, back: Volume down",
            "Thumb button, front: Volume up",
            "Top button: Play / pause"
        ]
    );
    for (control, does) in USUAL {
        app.steer(&format!("hold 02/8C:{control} {does}"));
    }
    app.press(VK_F5, &[]);
    // It has no usual job, so whatever it does somebody chose.
    until_so("they are read", || below(&app, "Buttons") == ["Top button: Nothing"]);
    assert!(app.messages().is_empty());
}

#[test]
fn background_says_what_happens_when_the_window_is_closed() {
    hidden();
    const END: &str = "Change this in the menu behind the three dots.";
    const STAYS: &str = "Myelin Mouse stays in the tray when you close the window.";
    for (settings, says) in [
        ("", "Myelin Mouse closes when you close the window. Nothing runs in the background.".to_owned()),
        ("keep_in_tray = yes\n", STAYS.to_owned()),
        (
            "keep_in_tray = yes\nlow_battery = yes\nlow_battery_at = 20\n",
            format!("{STAYS} Low battery notification at 20%."),
        ),
        ("keep_in_tray = yes\nstart_with_windows = yes\n", format!("{STAYS} Starts with Windows.")),
        (
            "keep_in_tray = yes\nlow_battery = yes\nstart_with_windows = yes\n",
            format!("{STAYS} Low battery notification at 15%. Starts with Windows."),
        ),
    ] {
        let home = Home::new();
        if !settings.is_empty() {
            home.remember(settings);
        }
        // The entry agrees with the settings, as it does after a start of its own.
        let app = overview(&home, "");
        assert_eq!(below(&app, "Background"), [format!("{says} {END}")], "{settings}");
    }
}

// --- Notices

#[test]
fn a_failed_write_stays_until_one_goes_well() {
    hidden();
    let home = Home::new();
    let app = overview(&home, "");
    assert!(app.messages().is_empty());
    app.steer("refuse 04/06");
    app.group("Active stage").choose("1, 400");
    let text = "Couldn't change the sensitivity stages. The mouse refused Stage 1, 400 DPI.";
    // While the message stands, the page does not say it again.
    app.message(text).button("Close").click();
    let notice = app.message(text);
    assert_eq!(app.messages(), [text]);
    assert_eq!(notice.corners()[1], 0, "above everything else on the page");
    app.go_to("Power");
    assert!(app.messages().is_empty());
    app.go_to("Overview");
    assert_eq!(app.messages(), [text]);
    app.steer("accept 04/06");
    app.message(text).button("Try again").click();
    app.message("Stage 1 is active, 400 DPI");
    assert_eq!(app.messages(), ["Stage 1 is active, 400 DPI"]);

    // Nothing is offered where the same would only fail again.
    app.message("Stage 1 is active, 400 DPI").button("Close").click();
    app.steer("wrong 0F/82 01000001FF3B30000000");
    app.button("Light off").click();
    until_so("it is told", || app.messages().len() == 1);
    let differs = app.messages().remove(0);
    app.message(&differs).button("Close").click();
    assert_eq!(app.messages(), [differs]);
    assert!(!app.has("button", "Try again"));

    // Another change that goes well ends it too.
    app.steer("refuse 04/06");
    app.group("Active stage").choose("2, 800");
    let text = "Couldn't change the sensitivity stages. The mouse refused Stage 2, 800 DPI.";
    app.message(text).button("Try again").click();
    until_so("it is refused again", || app.messages() == [text]);
    assert!(app.group("Active stage").choice("2, 800").has_keyboard(), "it goes to what is tried");
    app.message(text).button("Close").click();
    assert_eq!(app.messages().len(), 1);
    app.button("Light off").click();
    app.message("Wheel light set to Off");
    assert_eq!(app.messages(), ["Wheel light set to Off"]);
}

#[test]
fn a_failed_write_of_a_mouse_that_sleeps_can_be_tried_again() {
    hidden();
    let home = Home::new();
    let app = overview(&home, "");
    app.steer("asleep");
    app.button("Light off").click();
    let text = format!("Couldn't change the wheel light. {STOPPED}");
    app.message(&text);
    app.steer("awake");
    until_so("it is found again", || app.state()["connection"] == "ready");
    app.message(&text).button("Close").click();
    app.message(&text).button("Try again").click();
    app.message("Wheel light set to Off");
}

#[test]
fn a_dpi_that_is_no_stage_can_become_one_or_go_back() {
    hidden();
    let text = "The mouse is set to 1500 DPI, which isn't one of its stages.";
    let home = Home::new();
    // Five stages: there is no room for another.
    let app = overview(&home, "hold 04/85 05DC05DC");
    let notice = app.message(text);
    assert!(!app.has("button", "Add it as a stage"));
    notice.button("Use stage 3").click();
    until_so("it is gone", || !notice.is_there());
    app.until_mouse_holds("04/85", "06400640");

    // With three there is.
    app.steer(&format!("hold 04/86 {}", three_of(&app.steer("holds 04/86"))));
    app.steer("hold 04/85 05DC05DC");
    app.press(VK_F5, &[]);
    app.message(text).button("Add it as a stage").click();
    app.message("Stage 4 added, 1500 DPI");
    assert_eq!(app.group("Active stage").chosen().as_deref(), Some("4, 1500"));
    assert!(!app.messages().contains(&text.into()));
}

/// The stages are in the mouse then and its pointer has the DPI of before, which is that of another stage.
#[test]
fn a_change_the_mouse_took_only_part_of_is_told_and_written_again() {
    hidden();
    let home = Home::new();
    let app = overview(&home, "");
    app.steer("drop 04/05 4");
    app.group("Active stage").choose("1, 400");
    let failed = "Couldn't change the sensitivity stages. The mouse was busy and took only part of the change.";
    let off = "The mouse is set to 1600 DPI, but stage 1 is active.";
    app.message(failed);
    app.message(off).button("Use stage 1");
    assert_eq!(app.steer("holds 04/85"), "06400640");
    app.go_to("Performance");
    app.message(off).button("Use stage 1");
    app.message(failed).button("Try again").click();
    app.message("Stage 1 is active, 400 DPI");
    app.until_mouse_holds("04/85", "01900190");
    assert_eq!(app.messages(), ["Stage 1 is active, 400 DPI"]);

    // There is room for another stage now, but this one is there already.
    app.steer(&format!("hold 04/86 {}", three_of(&app.steer("holds 04/86"))));
    app.steer("hold 04/85 03200320");
    app.press(VK_F5, &[]);
    for screen in ["Performance", "Overview"] {
        app.go_to(screen);
        app.message("The mouse is set to 800 DPI, but stage 1 is active.").button("Use stage 1");
        assert!(!app.has("button", "Add it as a stage"), "{screen}");
    }
}

/// The first three of these stages: how many stands in the second byte, and each takes seven.
fn three_of(held: &str) -> String {
    format!("{}03{}{}", &held[..2], &held[4..4 + 3 * 14], "00".repeat((held.len() - 4) / 2 - 3 * 7))
}

#[test]
fn a_control_set_by_other_software_is_named_and_leads_to_buttons() {
    hidden();
    let home = Home::new();
    let app = overview(&home, "hold 02/8C:60 06010B00000000");
    let notice = app.message("Set by other software: the top button. Myelin Mouse leaves it as it is.");
    assert!(app.says("Top button: Set by other software"));
    notice.button("Buttons").click();
    until_so("Buttons", || app.state()["screen"] == "Buttons");
}

#[test]
fn each_part_leads_to_its_screen() {
    hidden();
    let home = Home::new();
    let app = overview(&home, "");
    for screen in ["Device", "Buttons", "Performance", "Lighting"] {
        app.link(screen).click();
        until_so(screen, || app.state()["screen"] == screen);
        app.go_to("Overview");
    }
}

// --- Places

#[test]
fn everything_stands_where_the_design_has_it() {
    hidden();
    let home = Home::new();
    home.remember("last_place = 0 0 960 600\n");
    let app = overview(&home, "");
    for (role, name, at) in [
        ("picture", "The mouse from above", [160, 109, 60, 104]),
        ("heading", "Buttons", [160, 229, 63, 28]),
        ("button", "About Sensitivity", [654, 83, 24, 24]),
        ("words", "Stage 3, 1600 DPI", [551, 113, 136, 18]),
        ("choice", "1, 400", [551, 161, 72, 44]),
        ("choice", "5, 6400", [835, 161, 72, 44]),
        ("button", "About Lighting", [627, 223, 24, 24]),
        ("picture", "Wheel light: Spectrum", [551, 249, 26, 44]),
        ("button", "Light off", [821, 257, 92, 28]),
    ] {
        let here = place(&app, role, name);
        // The design divides a unit, and adds two to the width of a button.
        assert!(here.iter().zip(at).all(|(a, b)| (a - b).abs() <= 2), "{name}: {here:?}, not {at:?}");
    }
    let end = |name: &str| {
        let [left, _, wide, _] = place(&app, "link", name);
        left + wide
    };
    assert_eq!((end("Device"), end("Performance")), (160 + 363, 551 + 363), "links stand at the right end");
}

#[test]
fn nothing_is_cut_and_nothing_lies_over_anything_in_the_smallest_window() {
    hidden();
    let home = Home::new();
    home.remember("last_place = 0 0 960 600\nkeep_in_tray = yes\nlow_battery = yes\nstart_with_windows = yes\n");
    let app = overview(&home, &format!("battery 23;hold 07/83 0122;hold 0F/82 {REACTIVE};hold 04/85 05DC05DC"));
    for screen in ["Overview", "Lighting", "Power"] {
        app.go_to(screen);
        assert_eq!(faults(&app, 96), [""; 0], "{screen}");
    }
    // Everything that is written says so beside it.
    for (screen, part) in [("Lighting", "Wave"), ("Overview", "Light off"), ("Overview", "2, 800")] {
        app.go_to(screen);
        app.steer("stop at write");
        if screen == "Lighting" {
            app.group("Effect").choose(part);
        } else if part == "Light off" {
            app.button(part).click();
        } else {
            app.group("Active stage").choose(part);
        }
        app.steer("stopped");
        assert!(app.has("status", "writing..."), "{screen}");
        assert_eq!(faults(&app, 96), [""; 0], "{screen}, writing");
        app.steer("go");
        until_so("it is written", || !app.has("status", "writing..."));
    }
}

#[test]
fn the_longest_words_and_every_notice_fit_too() {
    hidden();
    let home = Home::new();
    home.remember("last_place = 0 0 960 600\n");
    // Two values in each stage, a shortcut of five keys on two buttons, and a color with a speed.
    let stage = |n: u8| format!("{n:02X}46502328{}", "0000");
    let stages = format!("0505{}", [1, 2, 3, 4, 5].map(stage).concat());
    let shortcut = "02020F46000000";
    let app = overview(
        &home,
        &format!(
            "hold 04/86 {stages};hold 04/85 05DC05DC;hold 02/8C:04 {shortcut};hold 02/8C:05 {shortcut};\
             hold 02/8C:60 06010B00000000;hold 0F/82 {REACTIVE};hold 07/83 0122;refuse 0F/02"
        ),
    );
    assert!(app.says("Thumb button, back: Ctrl+Shift+Alt+Win+Print Screen"));
    app.button("Light off").click();
    app.message("Couldn't change the wheel light. The mouse refused Off.").button("Close").click();
    assert_eq!(app.messages().len(), 3);
    assert_eq!(faults(&app, 96), [""; 0]);
    Picture::of(app.window, true).keep("overview-full");
    // At the last one the window is narrower than its smallest size, as the screen has no more room.
    for dpi in [120, 144, 192, 216] {
        app.pretend(Pretend::Scale(dpi));
        for screen in ["Overview", "Lighting", "Power"] {
            app.go_to(screen);
            Picture::of(app.window, true).keep(&format!("{}-{dpi}", screen.to_lowercase()));
            assert_eq!(faults(&app, i64::from(dpi)), [""; 0], "{screen} at {dpi}");
        }
    }
    app.go_to("Overview");
    let light = app.button("Light off");
    light.focus();
    Picture::of(app.window, true).keep("overview-216-end");
    assert!(
        place(&app, "button", "Light off")[1] > place(&app, "words", "Brightness 100%")[1],
        "there is no room for it beside the words"
    );
}

/// At 250 and 300 % on a screen 1920 wide the window is far narrower than its smallest size.
#[test]
fn every_screen_has_room_where_the_window_is_narrowest() {
    hidden();
    let home = Home::new();
    home.remember("last_place = 0 0 960 600\n");
    let stages = format!("0505{}", [1, 2, 3, 4, 5].map(|n| format!("{n:02X}465023280000")).concat());
    let app = overview(
        &home,
        &format!("hold 04/86 {stages};hold 04/85 05DC05DC;hold 02/8C:60 06010B00000000;hold 0F/82 {REACTIVE}"),
    );
    for dpi in [240, 288] {
        app.pretend(Pretend::Scale(dpi));
        for screen in ["Overview", "Performance", "Buttons", "Lighting", "Power", "Device"] {
            app.go_to(screen);
            Picture::of(app.window, true).keep(&format!("{}-{dpi}", screen.to_lowercase()));
            assert_eq!(faults(&app, i64::from(dpi)), [""; 0], "{screen} at {dpi}");
        }
        app.go_to("Buttons");
        for kind in ["Keyboard key or shortcut", "Media and apps", "Nothing"] {
            app.list("Kind of action").choose(kind);
            assert_eq!(faults(&app, i64::from(dpi)), [""; 0], "{kind} at {dpi}");
        }
        app.go_to("Overview");
        for fact in ["Connection: USB receiver", "Thumb button, back: Volume down"] {
            let [.., high] = place(&app, "words", fact);
            assert!(i64::from(high) < i64::from(2 * 18 * dpi / 96), "{fact} is broken at {dpi}");
        }
    }
    // Where the sentence has no room beside the report rates, it is not joined to them below.
    app.go_to("Performance");
    let [left, top, _, high] = place(&app, "group", "Report rate");
    let says = "The difference is hard to feel. The rate shown is read back from the mouse.";
    let sentence = place(&app, "words", says);
    assert!(sentence[0] > left || sentence[1] >= top + high + 8 * 3, "{sentence:?}");
}

// --- After a second start

#[test]
fn what_was_remembered_of_the_light_is_there_after_a_second_start() {
    hidden();
    let home = Home::new();
    let leave = |mut app: App| {
        post(app.window, WM_CLOSE, 0, 0);
        until_so("it ends", || app.has_ended());
    };
    let app = App::on(&home, "Lighting");
    let choose = |group: &str, name: &str| assert_eq!(app.writes(|| app.group(group).choose(name)).len(), 1);
    choose("Effect", "Static");
    choose("Color", "Red");
    choose("Effect", "Reactive");
    choose("Color", "Blue");
    choose("Speed", "4");
    leave(app);

    // The mouse was switched dark meanwhile.
    let app = overview(&home, &format!("hold 0F/82 {OFF}"));
    app.button("Light on").click();
    app.message("Wheel light set to Reactive, #0A84FF, speed 4");
    app.go_to("Lighting");
    app.group("Effect").choose("Static");
    app.message("Wheel light set to Static, #FF3B30");
    app.group("Effect").choose("Reactive");
    app.message("Wheel light set to Reactive, #0A84FF, speed 4");
}

/// Pictures of the three screens, to be looked at where `MYELIN_PICTURES` names a folder.
#[test]
fn the_screens_are_drawn_in_every_theme() {
    hidden();
    let home = Home::new();
    home.remember("last_place = 0 0 960 600\nkeep_in_tray = yes\nlow_battery = yes\n");
    let app =
        overview(&home, &format!("battery 23;hold 07/83 0122;hold 0F/82 {REACTIVE};hold 02/8C:60 06010B00000000"));
    for screen in ["Overview", "Lighting", "Power"] {
        app.go_to(screen);
        let looks = [("dark", Pretend::Dark), ("light", Pretend::Light), ("contrast", Pretend::Contrast)];
        let [dark, light, contrast] = looks.map(|(theme, look)| {
            app.pretend(look);
            let picture = Picture::of(app.window, true);
            picture.keep(&format!("{}-{theme}", screen.to_lowercase()));
            picture
        });
        assert!(!dark.is_like(&light) && !dark.is_like(&contrast) && dark.colors() > 20, "{screen}");
        app.pretend(Pretend::Dark);
    }
}
