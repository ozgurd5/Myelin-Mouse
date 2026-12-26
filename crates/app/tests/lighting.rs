//! The Lighting screen, on the recorded mouse.

mod common;

use common::picture::Picture;
use common::screen::place;
use common::{hidden, inside, screen, until_so, App, Home, Pretend};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE};

/// As the mouse holds them: the value that `0F/82` reads.
const OFF: &str = "00000000000000000000";
const SPECTRUM: &str = "03000000000000000000";
const WAVE: &str = "04012800000000000000";
/// Breathing in two colors, which this program does not offer.
const OTHER: &str = "02020002FF00000000FF";
const NOT_OFFERED: &str =
    "Set by other software. Myelin Mouse keeps it as it is, but can't recreate it once you replace it.";
const PRESETS: [(&str, &str); 10] = [
    ("Green", "44D62C"),
    ("White", "FFFFFF"),
    ("Red", "FF3B30"),
    ("Orange", "FF9500"),
    ("Yellow", "FFD60A"),
    ("Teal", "2DD4BF"),
    ("Blue", "0A84FF"),
    ("Indigo", "5E5CE6"),
    ("Purple", "BF5AF2"),
    ("Pink", "FF2D92"),
];

fn in_static(color: &str) -> String {
    format!("01000001{color}000000")
}

fn in_breathing(color: &str) -> String {
    format!("02010001{color}000000")
}

fn in_reactive(color: &str, speed: u8) -> String {
    format!("0500{speed:02}01{color}000000")
}

/// The screen with a mouse that holds this effect from the beginning.
fn lit(home: &Home, effect: &str) -> App {
    App::on_outside(home, "Lighting", &format!("hold 0F/82 {effect}"))
}

/// Presses the button of a message, and waits for the next one.
fn undo(app: &App, message: &str, back: &str) {
    app.message(message).button("Undo").click();
    app.message(back);
}

#[test]
fn it_can_be_read_told_apart_and_reached() {
    hidden();
    for effect in [SPECTRUM, OTHER, &in_reactive("44D62C", 3)] {
        let home = Home::new();
        screen::stands(&lit(&home, effect));
    }
}

#[test]
fn each_effect_is_written_and_what_the_mouse_holds_is_chosen() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Lighting");
    let effect = app.group("Effect");
    assert_eq!(effect.choices(), ["Off", "Static", "Breathing", "Spectrum", "Wave", "Reactive"]);
    assert_eq!(effect.chosen().as_deref(), Some("Spectrum"));
    assert_eq!(app.writes(|| effect.choose("Spectrum")), [""; 0], "it is so already");
    for (name, says, holds) in [
        ("Off", "Off", OFF.into()),
        ("Static", "Static, #44D62C", in_static("44D62C")),
        ("Breathing", "Breathing, #44D62C", in_breathing("44D62C")),
        ("Wave", "Wave", WAVE.into()),
        ("Reactive", "Reactive, #44D62C, speed 3", in_reactive("44D62C", 3)),
    ] {
        let sent = app.writes(|| effect.choose(name));
        assert_eq!(sent.len(), 1, "{name}: {sent:?}");
        assert_eq!((app.steer("holds 0F/82"), effect.chosen().as_deref()), (holds, Some(name)));
        undo(&app, &format!("Wheel light set to {says}"), "Wheel light back to Spectrum");
        assert_eq!((app.steer("holds 0F/82").as_str(), effect.chosen().as_deref()), (SPECTRUM, Some("Spectrum")));
    }
}

#[test]
fn an_arrow_that_passes_over_a_choice_writes_nothing() {
    hidden();
    let home = Home::new();
    let app = lit(&home, &in_reactive("44D62C", 3));
    let (effect, color, speed) = (app.group("Effect"), app.group("Color"), app.group("Speed"));
    let sent = app.writes(|| {
        effect.choice("Wave").focus();
        color.choice("Blue").focus();
        speed.choice("1").focus();
        app.press(VK_DOWN, &[]);
    });
    assert_eq!(sent, [""; 0]);
    assert!(speed.choice("2").has_keyboard());
    assert_eq!(app.writes(|| app.press(VK_SPACE, &[])).len(), 1);
    app.message("Wheel light set to Reactive, #44D62C, speed 2");
    assert!(speed.choice("2").has_keyboard(), "it stays there");
}

#[test]
fn color_and_speed_stand_only_where_the_effect_has_them() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Lighting");
    for (name, has_color, has_speed) in [
        ("Off", false, false),
        ("Static", true, false),
        ("Breathing", true, false),
        ("Spectrum", false, false),
        ("Wave", false, false),
        ("Reactive", true, true),
    ] {
        app.writes(|| app.group("Effect").choose(name));
        for (role, part, there) in [
            ("group", "Color", has_color),
            ("field", "Color value", has_color),
            ("slider", "Hue", has_color),
            ("group", "Speed", has_speed),
        ] {
            assert_eq!(app.has(role, part), there, "{part} with {name}");
        }
    }
}

#[test]
fn each_of_the_ten_colors_is_written_and_named() {
    hidden();
    let home = Home::new();
    let app = lit(&home, &in_breathing("123456"));
    let color = app.group("Color");
    assert_eq!((color.choices(), color.chosen()), (PRESETS.map(|(name, _)| name.into()).to_vec(), None));
    for (name, hex) in PRESETS {
        assert!(!app.says(name));
        assert_eq!(app.writes(|| color.choose(name)).len(), 1);
        assert_eq!((app.steer("holds 0F/82"), color.chosen().as_deref()), (in_breathing(hex), Some(name)));
        assert!(app.says(name) && app.field("Color value").text() == format!("#{hex}"));
        app.message(&format!("Wheel light set to Breathing, #{hex}"));
    }
    // Pointing at another names it, and changes nothing.
    color.choice("Teal").point_at();
    assert!(app.says("Teal") && !app.says("Pink"));
    app.group("Effect").choice("Off").point_at();
    assert!(app.says("Pink"));
}

#[test]
fn the_field_takes_a_color_as_people_type_it() {
    hidden();
    let home = Home::new();
    let app = lit(&home, &in_static("FF3B30"));
    let field = app.field("Color value");
    for wrong in ["green", "zz", "#44D62", ""] {
        assert_eq!(app.writes(|| field.enter(wrong)), [""; 0], "{wrong}");
        assert_eq!(field.text(), "#FF3B30", "after {wrong:?}");
    }
    for (typed, hex) in [("2dd4bf", "2DD4BF"), ("#44D62C", "44D62C"), ("#4d2", "44DD22")] {
        assert_eq!(app.writes(|| field.enter(typed)).len(), 1, "{typed}");
        assert_eq!((app.steer("holds 0F/82"), field.text()), (in_static(hex), format!("#{hex}")));
        app.message(&format!("Wheel light set to Static, #{hex}"));
    }
}

#[test]
fn the_hue_is_written_once_where_the_slider_is_let_go() {
    hidden();
    for (before, to, after) in [
        // As bright and as saturated as before.
        ("44D62C", 0.0, "D62C2C"),
        ("44D62C", 240.0, "2C2CD6"),
        // A gray becomes a color as bright as it was, and a very dark color a bright one.
        ("808080", 120.0, "008000"),
        ("140000", 120.0, "00FF00"),
    ] {
        let home = Home::new();
        let app = lit(&home, &in_static(before));
        let sent = app.writes(|| app.slider("Hue").drag_to(to));
        assert_eq!(sent.len(), 1, "{before}: {sent:?}");
        assert_eq!(app.steer("holds 0F/82"), in_static(after), "{before}");
        app.message(&format!("Wheel light set to Static, #{after}"));
        assert_eq!(app.slider("Hue").number(), to);
    }
}

#[test]
fn each_speed_is_written() {
    hidden();
    let home = Home::new();
    let app = lit(&home, &in_reactive("0A84FF", 3));
    let speed = app.group("Speed");
    assert_eq!(
        (speed.choices(), speed.chosen().as_deref()),
        (["1", "2", "3", "4"].map(String::from).to_vec(), Some("3"))
    );
    for n in [1, 2, 4, 3] {
        assert_eq!(app.writes(|| speed.choose(&n.to_string())).len(), 1);
        assert_eq!((app.steer("holds 0F/82"), speed.chosen()), (in_reactive("0A84FF", n), Some(n.to_string())));
        app.message(&format!("Wheel light set to Reactive, #0A84FF, speed {n}"));
    }
}

#[test]
fn an_effect_comes_back_with_the_color_and_the_speed_it_had() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Lighting");
    let does = |act: &dyn Fn(), holds: &str| {
        assert_eq!(app.writes(act).len(), 1);
        assert_eq!(app.steer("holds 0F/82"), holds);
    };
    let (effect, color) = (app.group("Effect"), || app.group("Color"));
    // Nothing is remembered, and Spectrum has no color.
    does(&|| effect.choose("Static"), &in_static("44D62C"));
    does(&|| color().choose("Red"), &in_static("FF3B30"));
    does(&|| effect.choose("Breathing"), &in_breathing("FF3B30"));
    does(&|| color().choose("Blue"), &in_breathing("0A84FF"));
    does(&|| effect.choose("Static"), &in_static("FF3B30"));
    does(&|| effect.choose("Reactive"), &in_reactive("FF3B30", 3));
    does(&|| app.group("Speed").choose("1"), &in_reactive("FF3B30", 1));
    does(&|| effect.choose("Wave"), WAVE);
    does(&|| effect.choose("Reactive"), &in_reactive("FF3B30", 1));
    does(&|| effect.choose("Breathing"), &in_breathing("0A84FF"));
}

#[test]
fn a_refused_effect_says_so_and_the_one_the_mouse_holds_is_chosen() {
    hidden();
    let home = Home::new();
    let app = lit(&home, &in_static("44D62C"));
    app.steer("refuse 0F/02");
    app.group("Effect").choose("Spectrum");
    let message = app.message("Couldn't change the wheel light. The mouse refused Spectrum.");
    assert_eq!(app.group("Effect").chosen().as_deref(), Some("Static"));
    assert!(app.has("group", "Color") && app.steer("holds 0F/82") == in_static("44D62C"));
    app.steer("accept 0F/02");
    message.button("Try again").click();
    app.message("Wheel light set to Spectrum");
    assert_eq!(app.group("Effect").chosen().as_deref(), Some("Spectrum"));
    assert!(!message.is_there());
}

#[test]
fn an_effect_that_was_not_read_is_unknown_and_the_brightness_can_be_used() {
    hidden();
    let home = Home::new();
    let app = App::on_outside(&home, "Lighting", "refuse 0F/82");
    until_so("the brightness is read", || !app.slider("Brightness").is_grey());
    let effect = app.group("Effect");
    assert!(app.says("Unknown") && app.has("picture", "Wheel light: Unknown"));
    assert!(effect.chosen().is_none() && effect.choice("Static").is_grey());
    assert!(!app.has("group", "Color") && !app.has("group", "Speed"));
}

#[test]
fn an_effect_of_other_software_is_none_of_the_six_and_comes_back_whole() {
    hidden();
    let home = Home::new();
    let app = lit(&home, OTHER);
    let effect = app.group("Effect");
    assert_eq!(effect.chosen(), None);
    assert!(app.says(NOT_OFFERED) && app.has("picture", "Wheel light: Set by other software"));
    assert!(!app.has("group", "Color") && !app.has("group", "Speed"));
    effect.choose("Static");
    undo(&app, "Wheel light set to Static, #44D62C", "Wheel light back to Set by other software");
    assert_eq!(app.steer("holds 0F/82"), OTHER);
    assert!(effect.chosen().is_none() && app.says(NOT_OFFERED));
    app.group("Effect").choose("Off");
    app.message("Wheel light set to Off");
    assert!(!app.says(NOT_OFFERED));
}

#[test]
fn while_an_effect_is_written_it_is_shown_and_another_can_be_chosen() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Lighting");
    app.steer("stop at write");
    app.group("Effect").choose("Static");
    app.steer("stopped");
    assert_eq!(app.group("Effect").chosen().as_deref(), Some("Static"));
    assert!(app.has("status", "writing...") && app.steer("holds 0F/82") == SPECTRUM);
    assert!(!app.group("Color").choice("Red").is_grey(), "its color can be chosen already");
    app.group("Effect").choose("Wave");
    app.steer("go");
    app.message("Wheel light set to Wave");
    app.until_mouse_holds("0F/82", WAVE);
    assert!(!app.has("status", "writing..."));
}

#[test]
fn the_brightness_goes_from_none_to_all_and_back_to_the_very_level() {
    hidden();
    let home = Home::new();
    // 14 of 255 reads 5%, but 5% is written as 13.
    let app = App::on_outside(&home, "Lighting", "hold 0F/84 0E");
    let (slider, field) = (app.slider("Brightness"), app.field("Brightness, %"));
    assert!(slider.number() == 5.0 && field.text() == "5" && app.says("0% to 100%"));
    assert_eq!(app.writes(|| slider.drag_to(50.0)).len(), 1);
    assert_eq!((app.steer("holds 0F/84").as_str(), field.text().as_str()), ("80", "50"));
    undo(&app, "Wheel light brightness set to 50%", "Wheel light brightness back to 5%");
    assert_eq!(app.steer("holds 0F/84"), "0E");
    for (typed, holds, says) in [("0", "00", "0%"), ("100", "FF", "100%"), ("33 %", "54", "33%"), ("250", "FF", "100%")]
    {
        assert_eq!(app.writes(|| field.enter(typed)).len(), 1, "{typed}");
        assert_eq!(app.steer("holds 0F/84"), holds, "{typed}");
        app.message(&format!("Wheel light brightness set to {says}"));
    }
    assert_eq!(app.writes(|| field.enter("bright")), [""; 0]);
    assert_eq!(field.text(), "100");
}

/// How the wheel looks in its middle, near its top and near its bottom.
fn wheel(app: &App, says: &str) -> [u32; 3] {
    app.settle();
    let place = app.part("picture", &format!("Wheel light: {says}")).told()["place"].clone();
    let number = |i: usize| place[i].as_i64().expect("a place") as i32;
    let corner = inside(app.window);
    let picture = Picture::of(app.window, false);
    let (x, top) = ((number(0) + number(2)) / 2 - corner.left, number(1) - corner.top);
    [22, 12, 32].map(|down| picture.at(x, top + down))
}

#[test]
fn the_wheel_is_drawn_as_it_shines_with_the_effect_in_words() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Lighting");
    let rainbow = wheel(&app, "Spectrum");
    assert!(rainbow[0] != rainbow[1] && rainbow[1] != rainbow[2] && rainbow[0] != rainbow[2], "{rainbow:06X?}");
    app.group("Effect").choose("Wave");
    app.message("Wheel light set to Wave");
    assert_eq!(wheel(&app, "Wave"), rainbow);
    app.group("Effect").choose("Static");
    app.message("Wheel light set to Static, #44D62C");
    app.group("Color").choose("Red");
    app.message("Wheel light set to Static, #FF3B30");
    assert_eq!(wheel(&app, "Static, #FF3B30"), [0xFF3B30; 3]);
    app.pretend(Pretend::Light);
    assert_eq!(wheel(&app, "Static, #FF3B30"), [0xFF3B30; 3], "in the light theme too");
    app.field("Brightness, %").enter("0");
    app.message("Wheel light brightness set to 0%");
    assert_eq!(wheel(&app, "Static, #FF3B30"), [0; 3], "0% is off");
    app.field("Brightness, %").enter("100");
    app.message("Wheel light brightness set to 100%");
    app.group("Effect").choose("Off");
    app.message("Wheel light set to Off");
    assert_eq!(wheel(&app, "Off"), [0; 3]);
}

#[test]
fn after_undo_and_try_again_the_keyboard_is_where_the_change_was_made() {
    hidden();
    let home = Home::new();
    let app = lit(&home, &in_reactive("44D62C", 3));
    let after_undo = |change: &dyn Fn(), back: &str| {
        app.writes(change);
        let done = app.state()["messages"][0]["text"].as_str().expect("a message").to_owned();
        undo(&app, &done, back);
    };
    let back = "Wheel light back to Reactive, #44D62C, speed 3";
    after_undo(&|| app.group("Color").choose("Red"), back);
    assert!(app.group("Color").choice("Green").has_keyboard());
    after_undo(&|| app.group("Speed").choose("1"), back);
    assert!(app.group("Speed").choice("3").has_keyboard());
    after_undo(&|| app.field("Color value").enter("#123456"), back);
    assert!(app.field("Color value").has_keyboard());
    after_undo(&|| app.slider("Hue").drag_to(200.0), back);
    assert!(app.slider("Hue").has_keyboard());
    after_undo(&|| app.group("Effect").choose("Off"), back);
    assert!(app.group("Effect").choice("Reactive").has_keyboard());
    after_undo(&|| app.slider("Brightness").drag_to(20.0), "Wheel light brightness back to 100%");
    assert!(app.slider("Brightness").has_keyboard());

    app.steer("refuse 0F/04");
    app.field("Brightness, %").enter("70");
    let message = app.message("Couldn't change the wheel light's brightness. The mouse refused 70%.");
    app.steer("accept 0F/04");
    message.button("Try again").click();
    app.message("Wheel light brightness set to 70%");
    assert!(app.slider("Brightness").has_keyboard());
}

#[test]
fn a_color_is_chosen_and_the_hue_is_moved_with_the_keyboard_alone() {
    hidden();
    let home = Home::new();
    let app = lit(&home, &in_static("44D62C"));
    app.group("Color").choice("White").focus();
    assert!(app.says("White"), "the one that has the keyboard is named");
    app.press(VK_RETURN, &[]);
    app.message("Wheel light set to Static, #FFFFFF");
    app.field("Color value").enter("#FF0000");
    app.message("Wheel light set to Static, #FF0000");
    app.slider("Hue").focus();
    assert_eq!(app.writes(|| app.press(VK_RIGHT, &[])).len(), 1);
    assert_eq!(app.steer("holds 0F/82"), in_static("FF0400"));
    app.press(VK_LEFT, &[]);
    app.message("Wheel light set to Static, #FF0000");
}

#[test]
fn everything_stands_where_the_design_has_it() {
    hidden();
    let home = Home::new();
    home.remember("last_place = 0 0 960 600\n");
    let app = lit(&home, &in_reactive("44D62C", 3));
    assert!(app.says("The wheel light."), "as the mouse's file calls it");
    for (role, name, at) in [
        ("button", "About Effect", [218, 83, 24, 24]),
        ("choice", "Off", [160, 115, 90, 32]),
        ("choice", "Reactive", [605, 115, 90, 32]),
        ("picture", "Wheel light: Reactive, #44D62C, speed 3", [709, 109, 26, 44]),
        ("choice", "Green", [160, 201, 28, 28]),
        ("choice", "Pink", [484, 201, 28, 28]),
        ("field", "Color value", [160, 239, 88, 28]),
        // Its knob stands out by 5 at either end.
        ("slider", "Hue", [264 - 5, 239, 646 + 10, 28]),
        ("button", "About Speed", [209, 285, 24, 24]),
        ("choice", "1", [160, 311, 56, 32]),
        ("choice", "4", [325, 311, 56, 32]),
        ("button", "About Brightness", [244, 359, 24, 24]),
        ("field", "Brightness, %", [160 + 755 - 36 - 72, 363, 72, 28]),
    ] {
        assert_eq!(place(&app, role, name), at, "{name}");
    }
}

#[test]
fn features_lists_what_the_page_does() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Lighting");
    app.button("Features").click();
    until_so("Features", || app.features().is_some());
    let listed = app.asks("parts features").to_string();
    for row in ["Effect: Off, static", "Color: Ten colors", "Speed: How fast", "Brightness: From 0% to 100%."] {
        assert!(listed.contains(row), "{row}");
    }
}
