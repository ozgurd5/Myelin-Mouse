//! The Buttons screen, on the recorded mouse: the drawing with its labels, and the panel that gives a control another
//! action.

mod common;

use common::parts::Part;
use common::picture::Picture;
use common::{hidden, inside, screen, until_so, App, Home, Pretend};
use serde_json::Value as Json;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};

/// In the order they are read: the left column from the top, then the right one. With what each does at the start, what
/// the mouse calls it, where the panel says it is, and the kinds of action it can be given.
const CONTROLS: [(&str, &str, &str, &str, &[&str]); 9] = [
    ("Left button", "Left click", "01", "", &[]),
    ("Wheel up", "Scroll", "09", "Rolling the wheel away from you.", &[SCROLL, MOUSE, KEY, MEDIA, NOTHING]),
    (
        "HyperShift button",
        "Mute",
        "39",
        "On the left side, in front of the thumb buttons.",
        &[MOUSE, KEY, MEDIA, NOTHING, HYPERSHIFT],
    ),
    ("Thumb button, front", "Volume up", "05", "Under your thumb, at the front.", USUAL),
    ("Thumb button, back", "Volume down", "04", "Under your thumb, at the back.", USUAL),
    ("Right button", "Right click", "02", "", USUAL),
    ("Wheel click", "Middle click", "03", "Press the wheel down.", USUAL),
    ("Wheel down", "Scroll", "0A", "Rolling the wheel towards you.", &[SCROLL, MOUSE, KEY, MEDIA, NOTHING]),
    ("Top button", "Play / pause", "60", "Behind the wheel.", USUAL),
];
const SCROLL: &str = "Scroll";
const MOUSE: &str = "Mouse button";
const KEY: &str = "Keyboard key or shortcut";
const MEDIA: &str = "Media and apps";
const NOTHING: &str = "Nothing";
const HYPERSHIFT: &str = "HyperShift";
const USUAL: &[&str] = &[MOUSE, KEY, MEDIA, NOTHING];

const LABELS: &str = "Controls of the mouse";
const KINDS: &str = "Kind of action";
const RECORDER: &str = "Key or shortcut";
const USE: &str = "Use this key";
const DO_NOTHING: &str = "Set it to do nothing";
const LOCKED: &str = "The left button can't be changed, so the mouse always has a way to click.";
const PRESS: &str = "Press the key or shortcut now. Tab moves on. Alt+F4 and keys Windows keeps, such as Win+L, can't \
                     be recorded.";
const BY_OTHERS: &str =
    "Set by other software. Myelin Mouse keeps it as it is, but can't recreate it once you replace it.";
const HYPERSHIFT_IS: &str =
    "A button that, while held, can give the other buttons a second set of actions. It is this \
                             button's role when the mouse ships. Whether it works with Myelin Mouse isn't known yet.";
const TOP: &str = "02/8C:60";
/// What other software may have set: the entry to its second layer.
const OTHER: &str = "0E036800140000";

fn on(home: &Home) -> App {
    App::on(home, "Buttons")
}

/// The same with these bytes in some of the controls.
fn holding(home: &Home, held: &[(&str, &str)]) -> App {
    let lines: Vec<String> = held.iter().map(|(code, bytes)| format!("hold 02/8C:{code} {bytes}")).collect();
    App::on_outside(home, "Buttons", &lines.join(";"))
}

#[track_caller]
fn label<'a>(app: &'a App, name: &str) -> Part<'a> {
    app.list(LABELS).choice_beginning(&format!("{name}: "))
}

/// Chooses a control with its label and one of its kinds.
#[track_caller]
fn open(app: &App, control: &str, kind: &str) {
    label(app, control).click();
    app.list(KINDS).choose(kind);
}

#[track_caller]
fn does(app: &App, control: &str) -> String {
    label(app, control).name().split_once(": ").expect("a name and an action").1.into()
}

/// The name above the panel.
#[track_caller]
fn heading(app: &App) -> String {
    let parts = app.parts();
    let all: Vec<&str> = parts.iter().filter(|p| p["role"] == "heading").filter_map(|p| p["name"].as_str()).collect();
    assert_eq!(all.len(), 1, "{all:?}");
    all[0].into()
}

/// At the corner of the screen, so that all of it is in a picture.
fn sized(app: &App, wide: i32, high: i32) {
    // SAFETY: only numbers are passed.
    unsafe { SetWindowPos(app.window, None, 0, 0, wide, high, SWP_NOZORDER | SWP_NOACTIVATE) }.expect("another size");
    app.settle();
}

/// The window is only narrower than its smallest size where the screen has no room for that: here at a large scale.
fn narrow(app: &App) {
    app.pretend(Pretend::Scale(240));
    sized(app, 1000, 640);
    let page = inside(app.page());
    let wide = (page.right - page.left) * 96 / 240 - 20 - 17 - 12;
    assert!((500..755).contains(&wide), "{wide} is not narrow, on this screen");
}

/// A key goes down and comes up, with these held: each by what it means and by its place.
fn stroke(app: &App, held: &[(VIRTUAL_KEY, u16)], key: VIRTUAL_KEY, place: u16) {
    for (key, place) in held {
        app.stroke(*key, *place, true);
    }
    app.stroke(key, place, true);
    app.stroke(key, place, false);
    for (key, place) in held.iter().rev() {
        app.stroke(*key, *place, false);
    }
}

const CTRL: (VIRTUAL_KEY, u16) = (VK_CONTROL, 0x1D);
const SHIFT: (VIRTUAL_KEY, u16) = (VK_SHIFT, 0x2A);
const ALT: (VIRTUAL_KEY, u16) = (VK_MENU, 0x38);
const WIN: (VIRTUAL_KEY, u16) = (VK_LWIN, 0xE05B);

/// Left, top, wide and high on the page, as it is scrolled now.
fn place_of(app: &App, part: &Json) -> [i32; 4] {
    let page = inside(app.page());
    let r = part["place"].as_array().expect("a place").iter().map(|n| n.as_i64().expect("a number") as i32);
    let r: Vec<i32> = r.collect();
    [r[0] - page.left, r[1] - page.top, r[2] - r[0], r[3] - r[1]]
}

fn is_over(a: [i32; 4], b: [i32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// Nothing on the page lies over anything else, and nothing goes over its edges.
#[track_caller]
fn nothing_is_cut(app: &App, dpi: i32, when: &str) {
    let parts: Vec<Json> = app
        .parts()
        .into_iter()
        .filter(|p| p["window"] == "page" && !["list", "group", "picture"].iter().any(|role| p["role"] == *role))
        .collect();
    assert!(parts.len() > 5, "{when}: {parts:#?}");
    let px = |units: i32| (units * dpi + 48) / 96;
    // The scroll bar takes its room only when it is there, and it is left free always.
    let (left, right) = (px(20), inside(app.window).right - inside(app.page()).left - px(17) - px(12));
    let places: Vec<[i32; 4]> = parts.iter().map(|part| place_of(app, part)).collect();
    for (n, (part, place)) in parts.iter().zip(&places).enumerate() {
        let [from, _, wide, _] = *place;
        assert!(from >= left && from + wide <= right, "{when}: {place:?} goes over {left} or {right}: {part:#}");
        for (other, there) in parts.iter().zip(&places).skip(n + 1) {
            assert!(!is_over(*place, *there), "{when}: {} {place:?} and {} {there:?}", part["name"], other["name"]);
        }
    }
}

// --- What holds for every screen

#[test]
fn it_can_be_read_told_apart_and_reached() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    assert!(app.has("words", "What each control does. Stored in the mouse, so it works without Myelin Mouse running."));
    screen::stands(&app);
    label(&app, "Left button").click();
    screen::stands(&app);
}

#[test]
fn every_kind_can_be_read_told_apart_and_reached() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    label(&app, "Wheel up").click();
    screen::stands(&app);
    for kind in USUAL {
        app.list(KINDS).choose(kind);
        screen::stands(&app);
    }
}

#[test]
fn the_narrow_window_can_be_read_told_apart_and_reached() {
    hidden();
    let home = Home::new();
    let app = holding(&home, &[("60", OTHER), ("39", "0C010000000000")]);
    narrow(&app);
    label(&app, "Top button").click();
    screen::stands(&app);
    label(&app, "HyperShift button").click();
    screen::stands(&app);
    app.list(KINDS).choose(KEY);
    screen::stands(&app);
}

// --- The drawing and its labels

#[test]
fn each_control_stands_there_with_what_it_does() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    let wanted: Vec<String> = CONTROLS.iter().map(|(name, does, ..)| format!("{name}: {does}")).collect();
    assert_eq!(app.list(LABELS).choices(), wanted);
    assert!(
        app.says("Not in this version: second button layer (HyperShift), stage switching with the DPI button, macros.")
    );
}

#[test]
fn a_label_shows_where_its_control_is_and_what_it_can_be_given() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    assert_eq!(heading(&app), "Right button", "the first that can be changed");
    for (name, does, _, place, kinds) in CONTROLS {
        let label = label(&app, name);
        label.click();
        assert!(label.is_chosen() && label.has_keyboard(), "{name}");
        assert_eq!(heading(&app), name);
        assert!(app.says(&format!("Now: {does}")), "{name}");
        let places = CONTROLS.iter().filter(|(.., place, _)| !place.is_empty() && app.says(place));
        let places: Vec<&str> = places.map(|(.., place, _)| *place).collect();
        assert_eq!(places, Some(place).filter(|p| !p.is_empty()).into_iter().collect::<Vec<_>>(), "{name}");
        if kinds.is_empty() {
            assert!(!app.has("list", KINDS));
        } else {
            assert_eq!(app.list(KINDS).choices(), kinds, "{name}");
        }
    }
}

#[test]
fn the_labels_are_one_stop_and_the_arrows_choose() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    let writes = app.writes(|| {
        for _ in 0..40 {
            if label(&app, "Right button").has_keyboard() {
                break;
            }
            app.press(VK_TAB, &[]);
        }
        assert!(label(&app, "Right button").has_keyboard(), "Tab comes to the chosen one");
        for (key, name) in [
            (VK_DOWN, "Wheel click"),
            (VK_DOWN, "Wheel down"),
            (VK_LEFT, "HyperShift button"),
            (VK_DOWN, "Thumb button, front"),
            (VK_RIGHT, "Top button"),
            (VK_HOME, "Left button"),
            (VK_END, "Top button"),
        ] {
            app.press(key, &[]);
            assert_eq!(heading(&app), name);
            assert!(label(&app, name).has_keyboard() && label(&app, name).is_chosen(), "{name}");
        }
        app.press(VK_TAB, &[]);
        assert!(app.list(KINDS).choice(MEDIA).has_keyboard(), "then to the kinds, where the chosen one is");
    });
    assert!(writes.is_empty(), "{writes:?}");
}

#[test]
fn a_click_on_the_drawing_chooses_as_well() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    for (name, ..) in CONTROLS {
        let id = label(&app, name).told()["id"].as_str().expect("an id").to_owned();
        let number: i32 = id.split_once('.').map_or(0, |(_, n)| n.parse().expect("a number"));
        // The part of the drawing is only for the eye. It has the number of its label and 0x2000.
        let parts = app.asks("parts");
        let part = parts.as_array().expect("the parts").iter().find(|p| {
            let its = p["id"].as_str().unwrap_or("");
            its == format!("control.{}", number + 0x2000)
        });
        let [left, top, wide, high] = place_of(&app, part.unwrap_or_else(|| panic!("no part of {name}")));
        // The large buttons go round the wheel, which lies in the middle of both.
        let x = match name {
            "Left button" => left + wide / 3,
            "Right button" => left + wide * 2 / 3,
            _ => left + wide / 2,
        };
        app.click(app.page(), x, top + high / 2);
        assert_eq!(heading(&app), name);
        assert_eq!(app.list(LABELS).chosen().as_deref(), Some(label(&app, name).name().as_str()));
    }
}

#[test]
fn what_does_not_do_its_usual_job_is_marked() {
    hidden();
    let home = Home::new();
    let app = holding(&home, &[("60", OTHER), ("39", "0C010000000000"), ("05", "01010500000000")]);
    let help = |name: &str| label(&app, name).told()["help"].as_str().unwrap_or("").to_owned();
    assert_eq!(help("Top button"), "Not its usual job", "whatever the top button does");
    assert_eq!(help("Thumb button, back"), "Not its usual job", "Volume down");
    assert_eq!(help("Left button"), "Locked");
    for usual in ["HyperShift button", "Thumb button, front", "Right button", "Wheel click", "Wheel up", "Wheel down"] {
        assert_eq!(help(usual), "", "{usual}: {}", does(&app, usual));
    }
    assert_eq!(does(&app, "Top button"), "Set by other software");
    // In the color of a caution, and only that one.
    let picture = Picture::of(app.page(), false);
    let in_notice = |name: &str| {
        let [left, top, wide, high] = place_of(&app, &label(&app, name).told());
        let mut dots = (left..left + wide).flat_map(|x| (top..top + high).map(move |y| (x, y)));
        dots.any(|(x, y)| picture.at(x, y) == color(&app, "notice"))
    };
    assert!(in_notice("Top button"));
    assert!(!in_notice("Thumb button, back"));
}

/// A color of the dark theme.
fn color(app: &App, name: &str) -> u32 {
    let tables = app.asks("tables");
    let text = tables.to_string();
    let colors = &tables["colors"]["dark"][name];
    let color =
        colors.as_str().unwrap_or_else(|| panic!("no color for a caution in {}", &text[..text.len().min(1500)]));
    u32::from_str_radix(color.trim_start_matches('#'), 16).expect("a color")
}

#[test]
fn the_left_button_says_why_it_stays_as_it_is() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    let writes = app.writes(|| {
        label(&app, "Left button").click();
        assert!(app.says(LOCKED));
        assert!(app.says("Now: Left click"));
        let panel = |p: &Json| p["window"] == "page" && p["parent"].is_null() && p["stop"] == true;
        let left: Vec<Json> = app.parts().into_iter().filter(panel).collect();
        assert!(left.is_empty(), "nothing here could change it: {left:#?}");
        app.press(VK_RETURN, &[]);
        app.press(VK_SPACE, &[]);
    });
    assert!(writes.is_empty(), "{writes:?}");
}

// --- Kinds and choices

#[test]
fn a_kind_only_shows_its_choices() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    label(&app, "Top button").click();
    assert_eq!(app.list(KINDS).chosen().as_deref(), Some(MEDIA), "that of its action");
    assert_eq!(app.group(MEDIA).chosen().as_deref(), Some("Play / pause"));
    let writes = app.writes(|| {
        for kind in [MOUSE, KEY, NOTHING, MOUSE] {
            app.list(KINDS).choose(kind);
            assert_eq!(app.list(KINDS).chosen().as_deref(), Some(kind));
        }
        assert_eq!(app.group(MOUSE).chosen(), None, "it holds none of these");
        // An arrow only moves, here and among the choices.
        let kinds = app.list(KINDS);
        kinds.choice(MOUSE).focus();
        app.press(VK_DOWN, &[]);
        assert!(kinds.choice(KEY).has_keyboard());
        assert_eq!(kinds.chosen().as_deref(), Some(MOUSE));
        app.press(VK_SPACE, &[]);
        assert_eq!(kinds.chosen().as_deref(), Some(KEY));
        app.press(VK_UP, &[]);
        app.press(VK_RETURN, &[]);
        assert_eq!(kinds.chosen().as_deref(), Some(MOUSE));
        app.press(VK_TAB, &[]);
        app.press(VK_DOWN, &[]);
        assert!(app.group(MOUSE).choice("Right click").has_keyboard());
        // Another control shows what it does itself.
        label(&app, "Wheel up").click();
        assert_eq!(app.list(KINDS).chosen().as_deref(), Some(SCROLL));
        assert!(app.says("The wheel's normal job. Anything else replaces scrolling up."));
        label(&app, "Wheel down").click();
        assert!(app.says("The wheel's normal job. Anything else replaces scrolling down."));
    });
    assert!(writes.is_empty(), "{writes:?}");
    assert_eq!(does(&app, "Top button"), "Play / pause");
}

#[test]
fn each_mouse_button_is_written_and_taken_back() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    open(&app, "Top button", MOUSE);
    let mut was = "Play / pause";
    for (n, name) in ["Left click", "Right click", "Middle click", "Back", "Forward"].into_iter().enumerate() {
        let writes = app.writes(|| app.group(MOUSE).choose(name));
        assert_eq!(writes.len(), 1, "{writes:?}");
        app.until_mouse_holds(TOP, &format!("0101{:02X}00000000", n + 1));
        app.message(&format!("Top button set to {name}"));
        assert_eq!(does(&app, "Top button"), name);
        assert!(app.says(&format!("Now: {name}")));
        assert_eq!(app.group(MOUSE).chosen().as_deref(), Some(name));
        // The same once more is no change.
        assert!(app.writes(|| app.group(MOUSE).choose(name)).is_empty());
        if name == "Forward" {
            app.message("Top button set to Forward").button("Undo").click();
            app.message(&format!("Top button back to {was}"));
            assert_eq!(does(&app, "Top button"), was);
            app.until_mouse_holds(TOP, "01010400000000");
            assert!(label(&app, "Top button").has_keyboard(), "back at the control it was about");
        }
        was = name;
    }
}

#[test]
fn each_media_key_says_what_windows_does_with_it() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    open(&app, "Right button", MEDIA);
    let about = |text: &str| assert!(app.says(&format!("{text}\nWindows decides what opens.")), "{text}");
    about("Keys that control playback or open apps.");
    let all = [
        ("Play / pause", "00CD", "Pauses or resumes whatever is playing."),
        ("Next track", "00B5", "Skips to the next track in the player Windows is controlling."),
        ("Previous track", "00B6", "Goes back a track."),
        ("Stop", "00B7", "Stops playback."),
        ("Volume up", "00E9", "Raises the system volume."),
        ("Volume down", "00EA", "Lowers the system volume."),
        ("Mute", "00E2", "Mutes or unmutes the system volume."),
        ("Mail", "018A", "Opens the app Windows uses for e-mail, which may be your browser."),
        ("Browser home", "0223", "Opens your browser at its home page."),
        ("Calculator", "0192", "Opens the Windows calculator."),
        ("Search", "0221", "Opens Windows search."),
    ];
    let media = app.group(MEDIA);
    assert_eq!(media.choices(), all.map(|(name, ..)| name));
    for (name, code, text) in all {
        media.choice(name).point_at();
        about(text);
        media.choose(name);
        app.until_mouse_holds("02/8C:02", &format!("0A02{code}000000"));
        assert_eq!(does(&app, "Right button"), name);
    }
    // The keyboard counts where no pointer is; what is chosen where neither is.
    label(&app, "Right button").point_at();
    about("Opens Windows search.");
    media.choice("Search").focus();
    app.press(VK_HOME, &[]);
    about("Pauses or resumes whatever is playing.");
    assert_eq!(media.chosen().as_deref(), Some("Search"));
}

#[test]
fn nothing_is_a_step_of_its_own() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    open(&app, "Thumb button, back", NOTHING);
    assert!(app.says("The control does nothing when pressed."));
    let writes = app.writes(|| app.button(DO_NOTHING).click());
    assert_eq!(writes.len(), 1, "{writes:?}");
    app.message("Thumb button, back set to Nothing");
    app.until_mouse_holds("02/8C:04", "00000000000000");
    assert_eq!(does(&app, "Thumb button, back"), NOTHING);
    assert!(app.writes(|| app.button(DO_NOTHING).click()).is_empty(), "it does nothing already");
    open(&app, "Wheel up", NOTHING);
    assert!(app.says("The control does nothing when pressed. Rolling the wheel this way will no longer scroll."));
}

// --- Keys

#[test]
fn a_shortcut_is_written_only_with_its_button() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    let writes = app.writes(|| {
        open(&app, "Top button", KEY);
        assert_eq!(app.recorder(RECORDER).text(), "Press a key...");
        assert!(app.says(PRESS));
        assert!(app.button(USE).is_grey());
        app.recorder(RECORDER).click();
        stroke(&app, &[ALT], VK_NEXT, 0xE051);
        assert_eq!(app.recorder(RECORDER).text(), "Alt+Page Down");
    });
    assert!(writes.is_empty(), "{writes:?}");
    assert_eq!(does(&app, "Top button"), "Play / pause");
    let writes = app.writes(|| app.button(USE).click());
    assert_eq!(writes.len(), 1, "{writes:?}");
    let done = app.message("Top button set to Alt+Page Down");
    assert_eq!(does(&app, "Top button"), "Alt+Page Down");
    app.until_mouse_holds(TOP, "0202044E000000");
    assert_eq!(app.recorder(RECORDER).text(), "Alt+Page Down", "now it is what the control has");
    assert!(app.writes(|| app.button(USE).click()).is_empty(), "it has it already");
    done.button("Undo").click();
    app.message("Top button back to Play / pause");
    app.until_mouse_holds(TOP, "0A0200CD000000");
    assert_eq!(app.list(KINDS).chosen().as_deref(), Some(MEDIA));
}

#[test]
fn a_modifier_alone_is_no_shortcut() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    open(&app, "Top button", KEY);
    app.recorder(RECORDER).click();
    app.stroke(SHIFT.0, SHIFT.1, true);
    let alone = "Add a key to Shift. A modifier on its own does nothing.";
    for down in [true, false] {
        assert_eq!(app.recorder(RECORDER).text(), "Shift", "down: {down}");
        assert!(app.says(alone) && !app.says(PRESS), "down: {down}");
        assert!(app.button(USE).is_grey());
        assert_eq!(app.button(USE).help(), alone);
        app.stroke(SHIFT.0, SHIFT.1, false);
    }
    assert!(app.writes(|| app.button(USE).click_though_grey()).is_empty());
    app.recorder(RECORDER).click();
    stroke(&app, &[CTRL, SHIFT], VK_C, 0x2E);
    assert_eq!(app.recorder(RECORDER).text(), "Ctrl+Shift+C", "all are let go of, and it stays");
    assert!(app.says(PRESS) && !app.button(USE).is_grey());
    app.stroke(WIN.0, WIN.1, true);
    assert_eq!(app.recorder(RECORDER).text(), "Win");
    assert!(app.button(USE).is_grey());
    app.stroke(WIN.0, WIN.1, false);
    assert_eq!(app.recorder(RECORDER).text(), "Ctrl+Shift+C", "and it is there again");
}

#[test]
fn a_key_the_mouse_cannot_send_is_told() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    open(&app, "Top button", KEY);
    app.recorder(RECORDER).click();
    let cannot = "The mouse can't send this key.";
    // The key that starts the mail program, on keyboards that have one.
    stroke(&app, &[], VK_LAUNCH_MAIL, 0xE06C);
    assert_eq!(app.recorder(RECORDER).text(), "Press a key...");
    assert!(app.says(cannot) && !app.says(PRESS));
    assert!(app.button(USE).is_grey());
    assert_eq!(app.button(USE).help(), cannot);
    stroke(&app, &[CTRL], VK_C, 0x2E);
    assert!(app.says(PRESS) && !app.says(cannot));
    stroke(&app, &[], VK_LAUNCH_MAIL, 0xE06C);
    assert!(app.says(cannot));
    assert_eq!(app.recorder(RECORDER).text(), "Ctrl+C", "it keeps what it had");
    assert!(!app.button(USE).is_grey());
}

#[test]
fn keys_of_the_program_are_recorded_and_tab_goes_on() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    open(&app, "Top button", KEY);
    app.recorder(RECORDER).click();
    let shows = |text: &str| assert_eq!(app.recorder(RECORDER).text(), text);
    let writes = app.writes(|| {
        for (key, place, name) in
            [(VK_F1, 0x3B, "F1"), (VK_F5, 0x3F, "F5"), (VK_ESCAPE, 0x01, "Esc"), (VK_F10, 0x44, "F10")]
        {
            stroke(&app, &[], key, place);
            shows(name);
        }
        stroke(&app, &[ALT], VK_F10, 0x44);
        shows("Alt+F10");
        // Had it opened a menu, the letter would be lost in it.
        stroke(&app, &[], VK_A, 0x1E);
        shows("A");
        assert!(app.menu().is_none() && app.features().is_none());
        app.press(VK_TAB, &[]);
        assert!(app.drop_down("Other keys").has_keyboard());
        shows("A");
        app.press(VK_TAB, &[VK_SHIFT]);
        assert!(app.recorder(RECORDER).has_keyboard());
        app.press(VK_TAB, &[]);
        app.press(VK_TAB, &[]);
        assert!(app.button(USE).has_keyboard());
    });
    assert!(writes.is_empty(), "{writes:?}");
    app.press(VK_RETURN, &[]);
    app.message("Top button set to A");
    app.until_mouse_holds(TOP, "02020004000000");
}

#[test]
fn a_key_is_its_place_and_named_as_windows_has_it() {
    hidden();
    for (keyboard, name) in [("us", "Ctrl+'"), ("turkish", "Ctrl+\u{130}")] {
        let home = Home::new();
        let app = App::on_outside(&home, "Buttons", &format!("keyboard {keyboard}"));
        open(&app, "Top button", KEY);
        app.recorder(RECORDER).click();
        stroke(&app, &[CTRL], VK_OEM_7, 0x28);
        assert_eq!(app.recorder(RECORDER).text(), name, "{keyboard}");
        app.button(USE).click();
        app.message(&format!("Top button set to {name}"));
        app.until_mouse_holds(TOP, "02020134000000");
    }
}

#[test]
fn a_key_that_many_keyboards_do_not_have_stands_in_a_list() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    open(&app, "Top button", KEY);
    let mut names = vec!["Print Screen", "Scroll Lock", "Pause", "Insert", "Menu"];
    let numbered: Vec<String> = (13..=24).map(|n| format!("F{n}")).collect();
    names.extend(numbered.iter().map(String::as_str));
    let menu = app.drop_down("Other keys").menu();
    assert_eq!(menu.rows().into_iter().map(|row| row.text).collect::<Vec<_>>(), names);
    menu.close();
}

/// Each is chosen in the list, shown in the field, and written with its number.
#[track_caller]
fn can_be_given(keys: impl IntoIterator<Item = (String, u8)>) {
    hidden();
    let home = Home::new();
    let app = on(&home);
    open(&app, "Top button", KEY);
    for (name, code) in keys {
        let writes = app.writes(|| app.drop_down("Other keys").menu().choose(&[&name]));
        assert!(writes.is_empty(), "{writes:?}");
        assert_eq!(app.recorder(RECORDER).text(), name);
        app.button(USE).click();
        app.until_mouse_holds(TOP, &format!("020200{code:02X}000000"));
        app.message(&format!("Top button set to {name}"));
    }
}

#[test]
fn each_key_of_the_list_with_a_name_can_be_given() {
    let names = ["Print Screen", "Scroll Lock", "Pause", "Insert", "Menu"].map(String::from);
    can_be_given(names.into_iter().zip([0x46, 0x47, 0x48, 0x49, 0x65]));
}

#[test]
fn each_key_from_f13_to_f18_can_be_given() {
    can_be_given((13..=18).map(|n| format!("F{n}")).zip(0x68..));
}

#[test]
fn each_key_from_f19_to_f24_can_be_given() {
    can_be_given((19..=24).map(|n| format!("F{n}")).zip(0x6E..));
}

#[test]
fn a_key_from_the_list_keeps_the_modifiers_of_the_recorder() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    for (control, code, with_a_key) in [("Top button", "60", true), ("Thumb button, back", "04", false)] {
        open(&app, control, KEY);
        app.recorder(RECORDER).click();
        if with_a_key {
            stroke(&app, &[CTRL], VK_C, 0x2E);
        } else {
            stroke(&app, &[], CTRL.0, CTRL.1);
        }
        app.drop_down("Other keys").menu().choose(&["F13"]);
        assert_eq!(app.recorder(RECORDER).text(), "Ctrl+F13", "{control}");
        app.button(USE).click();
        app.message(&format!("{control} set to Ctrl+F13"));
        app.until_mouse_holds(&format!("02/8C:{code}"), "02020168000000");
    }
}

// --- What asks first

#[test]
fn a_wheel_direction_is_only_taken_from_scrolling_after_a_question() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    let cell = "02/8C:0A";
    let scrolls = app.steer(&format!("holds {cell}"));
    open(&app, "Wheel down", NOTHING);
    let writes = app.writes(|| {
        app.button(DO_NOTHING).click();
        let question = app.question();
        let texts = question.texts();
        assert!(texts.contains(&"Stop scrolling down?".into()), "{texts:?}");
        let why =
            "Wheel down will do nothing instead of scrolling down. Scrolling down stops working until you set it \
                   back to Scroll.";
        assert!(texts.contains(&why.into()), "{texts:?}");
        assert_eq!(question.buttons(), ["Remap Wheel down", "Cancel"]);
        question.answer("Cancel");
        assert_eq!(app.list(KINDS).chosen().as_deref(), Some(NOTHING), "the kind stays as it was");
        assert!(app.button(DO_NOTHING).has_keyboard());
        app.button(DO_NOTHING).click();
        app.question().cancel();
    });
    assert!(writes.is_empty(), "{writes:?}");
    assert_eq!(does(&app, "Wheel down"), SCROLL);

    // A shortcut that was recorded is there after Cancel too.
    app.list(KINDS).choose(KEY);
    app.recorder(RECORDER).click();
    stroke(&app, &[], VK_NEXT, 0xE051);
    app.button(USE).click();
    let question = app.question();
    assert!(question.texts().iter().any(|text| text.starts_with("Wheel down will do \"Page Down\" instead")));
    question.answer("Cancel");
    assert_eq!(app.recorder(RECORDER).text(), "Page Down");
    let writes = app.writes(|| {
        app.button(USE).click();
        app.question().answer("Remap Wheel down");
    });
    assert_eq!(writes.len(), 1, "{writes:?}");
    app.message("Wheel down set to Page Down");
    app.until_mouse_holds(cell, "0202004E000000");

    // Back without a question, as soon as it is chosen.
    let writes = app.writes(|| app.list(KINDS).choose(SCROLL));
    assert_eq!(writes.len(), 1, "{writes:?}");
    assert!(app.dialog().is_none());
    app.message("Wheel down set to Scroll");
    app.until_mouse_holds(cell, &scrolls);
    assert!(app.writes(|| app.list(KINDS).choose(SCROLL)).is_empty(), "it scrolls already");
}

#[test]
fn wheel_up_asks_with_its_own_words() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    open(&app, "Wheel up", MEDIA);
    app.group(MEDIA).choose("Volume up");
    let question = app.question();
    let texts = question.texts();
    assert!(texts.contains(&"Stop scrolling up?".into()), "{texts:?}");
    let why =
        "Wheel up will do \"Volume up\" instead of scrolling up. Scrolling up stops working until you set it back \
               to Scroll.";
    assert!(texts.contains(&why.into()), "{texts:?}");
    question.answer("Remap Wheel up");
    app.message("Wheel up set to Volume up").button("Undo").click();
    app.message("Wheel up back to Scroll");
    // What no longer scrolls is not asked about again.
    app.list(KINDS).choose(MEDIA);
    app.group(MEDIA).choose("Volume up");
    app.question().answer("Remap Wheel up");
    app.message("Wheel up set to Volume up");
    app.group(MEDIA).choose("Mute");
    app.message("Wheel up set to Mute");
    assert!(app.dialog().is_none());
}

#[test]
fn hypershift_is_only_replaced_after_a_question() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    let cell = "02/8C:39";
    label(&app, "HyperShift button").click();
    let writes = app.writes(|| app.list(KINDS).choose(HYPERSHIFT));
    assert_eq!(writes.len(), 1, "{writes:?}");
    app.message("HyperShift button set to HyperShift");
    app.until_mouse_holds(cell, "0C010000000000");
    assert!(app.says(HYPERSHIFT_IS));
    app.list(KINDS).choose(MOUSE);
    let writes = app.writes(|| {
        app.group(MOUSE).choose("Back");
        let question = app.question();
        let texts = question.texts();
        assert!(texts.contains(&"Replace HyperShift?".into()), "{texts:?}");
        let why =
            "This button is set to HyperShift. Whether HyperShift works with Myelin Mouse isn't known yet; if it \
                   does, a second set of button actions becomes usable.";
        assert!(texts.contains(&why.into()), "{texts:?}");
        assert_eq!(question.buttons(), ["Replace", "Cancel"]);
        question.answer("Cancel");
    });
    assert!(writes.is_empty(), "{writes:?}");
    assert_eq!(does(&app, "HyperShift button"), HYPERSHIFT);
    assert_eq!(app.group(MOUSE).chosen(), None);
    app.group(MOUSE).choose("Back");
    app.question().answer("Replace");
    app.message("HyperShift button set to Back").button("Undo").click();
    app.message("HyperShift button back to HyperShift");
    app.until_mouse_holds(cell, "0C010000000000");
}

// --- What other software set

#[test]
fn an_action_of_other_software_is_kept_until_it_is_replaced() {
    hidden();
    let home = Home::new();
    let app = holding(&home, &[("60", OTHER)]);
    label(&app, "Top button").click();
    assert!(app.says("Now: Set by other software"));
    assert!(app.has("words", BY_OTHERS));
    assert!(app.says("Bytes: 0E 03 68 00 14 00 00"));
    assert_eq!(app.list(KINDS).chosen(), None);
    let writes = app.writes(|| app.list(KINDS).choose(MEDIA));
    assert!(writes.is_empty(), "{writes:?}");
    // Its own label leads back to it.
    label(&app, "Top button").click();
    assert!(app.says("Bytes: 0E 03 68 00 14 00 00"));
    app.list(KINDS).choose(MEDIA);
    app.group(MEDIA).choose("Mute");
    app.until_mouse_holds(TOP, "0A0200E2000000");
    app.message("Top button set to Mute").button("Undo").click();
    app.message("Top button back to Set by other software");
    app.until_mouse_holds(TOP, OTHER);
    assert!(app.says("Bytes: 0E 03 68 00 14 00 00"));
}

// --- While it is written, and when it is not

#[test]
fn a_refused_action_leaves_what_the_mouse_holds() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    app.steer("refuse 02/0C");
    open(&app, "Top button", MEDIA);
    app.group(MEDIA).choose("Mute");
    let failed = app.message("Couldn't change the top button. The mouse refused Mute.");
    assert_eq!(does(&app, "Top button"), "Play / pause");
    assert_eq!(app.group(MEDIA).chosen().as_deref(), Some("Play / pause"));
    app.steer("accept 02/0C");
    // The keyboard goes to the control, also when another one is open by now.
    label(&app, "Wheel up").click();
    failed.button("Try again").click();
    app.message("Top button set to Mute");
    let top = label(&app, "Top button");
    assert!(top.has_keyboard() && top.is_chosen());
    assert_eq!(heading(&app), "Top button", "and the panel is about it");
    assert_eq!(app.group(MEDIA).chosen().as_deref(), Some("Mute"));
    app.until_mouse_holds(TOP, "0A0200E2000000");
    // Where that is the open one already, the panel stays as somebody left it.
    app.list(KINDS).choose(MOUSE);
    app.message("Top button set to Mute").button("Undo").click();
    app.message("Top button back to Play / pause");
    assert!(top.has_keyboard());
    assert_eq!(app.list(KINDS).chosen().as_deref(), Some(MOUSE));
}

#[test]
fn while_it_is_written_the_new_action_is_shown() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    open(&app, "Top button", MEDIA);
    app.steer("stop at write");
    app.group(MEDIA).choose("Mute");
    app.steer("stopped");
    app.settle();
    assert!(app.has("status", "writing..."));
    assert!(app.says("Behind the wheel.") && !app.says("Now: Mute"));
    assert_eq!(does(&app, "Top button"), "Mute");
    assert_eq!(app.group(MEDIA).chosen().as_deref(), Some("Mute"));
    // Everything else goes on, and another control has nothing to do with it.
    assert!(!app.group(MEDIA).choice("Stop").is_grey());
    label(&app, "Wheel up").click();
    assert!(!app.has("status", "writing...") && app.says("Now: Scroll"));
    app.steer("go");
    app.message("Top button set to Mute");
    app.until_mouse_holds(TOP, "0A0200E2000000");
    label(&app, "Top button").click();
    assert!(app.says("Now: Mute"));
}

#[test]
fn what_could_not_be_read_is_unknown_and_cannot_be_changed() {
    hidden();
    let home = Home::new();
    let app = App::on_outside(&home, "Buttons", "refuse 02/8C");
    label(&app, "Top button").click();
    assert_eq!(does(&app, "Top button"), "Unknown");
    assert!(app.says("Now: Unknown"));
    let kinds = app.list(KINDS);
    assert_eq!(kinds.chosen(), None);
    for kind in kinds.choices() {
        assert!(kinds.choice(&kind).is_grey(), "{kind}");
    }
    let why = "What this control does wasn't read. Refresh (F5) reads it again.";
    assert!(app.says(why));
    assert_eq!(kinds.choice(MOUSE).help(), why);
    screen::stands(&app);
    // What the sentence promises.
    app.steer("accept 02/8C");
    app.press(VK_F5, &[]);
    until_so("it is read", || does(&app, "Top button") == "Play / pause");
    assert!(!app.says(why) && !kinds.choice(MOUSE).is_grey());
}

#[test]
fn a_lost_mouse_leaves_everything_to_be_read() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    label(&app, "Top button").click();
    app.pretend(Pretend::Connection(common::Connection::Lost));
    assert_eq!(does(&app, "Top button"), "Play / pause");
    assert_eq!(app.group(MEDIA).chosen().as_deref(), Some("Play / pause"));
    let usable: Vec<Json> = app.parts().into_iter().filter(|p| p["window"] == "page" && p["stop"] == true).collect();
    assert!(usable.is_empty(), "{usable:#?}");
}

// --- The list of features

#[test]
fn features_names_everything_the_screen_does() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    let tables = app.asks("tables").to_string();
    for kind in USUAL.iter().chain(&[SCROLL, HYPERSHIFT]) {
        assert!(tables.contains(&format!("\"{kind}\"")), "{kind} is not in Features");
    }
}

// --- Its look

#[test]
fn it_stands_where_the_design_has_it() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    // The first window of the design; the drawing gets 875 less the panel and what is between them.
    sized(&app, 1080, 760);
    let panel = 20 + 875 - 248;
    let at = |part: Part| place_of(&app, &part.told());
    assert_eq!(at(label(&app, "Left button")), [20, 0, 160, 42]);
    assert_eq!(at(label(&app, "Thumb button, back")), [20, 240, 160, 42]);
    assert_eq!(at(label(&app, "Top button")), [panel - 16 - 160, 180, 160, 42]);

    label(&app, "Thumb button, back").click();
    let words = |text: &str| at(app.part("words", text));
    assert_eq!(at(app.part("heading", "Thumb button, back"))[..2], [panel, 0]);
    assert_eq!(words("Under your thumb, at the back.")[..2], [panel, 28]);
    assert_eq!(words("Now: Volume down")[..2], [panel, 46]);
    let kinds = app.list(KINDS);
    assert_eq!(at(kinds.choice(MOUSE)), [panel, 72, 248, 26]);
    assert_eq!(at(kinds.choice(NOTHING)), [panel, 150, 248, 26]);
    let media = app.group(MEDIA);
    assert_eq!(at(media.choice("Play / pause"))[..2], [panel + 4, 184]);
    assert_eq!(at(media.choice("Search"))[..2], [panel + 4, 184 + 260]);
    assert_eq!(words("Lowers the system volume.\nWindows decides what opens.")[..2], [panel, 184 + 286 + 8]);

    kinds.choose(KEY);
    assert_eq!(at(app.recorder(RECORDER)), [panel, 184, 248, 48]);
    assert_eq!(words(PRESS)[..2], [panel, 240]);
    assert_eq!(at(app.drop_down("Other keys")), [panel, 320, 248, 28]);
    assert_eq!(at(app.button(USE))[..2], [panel, 356]);
    // What stands below the text does not move with it.
    app.recorder(RECORDER).click();
    app.stroke(CTRL.0, CTRL.1, true);
    assert_eq!(at(app.button(USE))[..2], [panel, 356]);
    app.stroke(CTRL.0, CTRL.1, false);

    kinds.choose(NOTHING);
    assert_eq!(at(app.button(DO_NOTHING))[..2], [panel, 184 + 36 + 8]);
    let note =
        words("Not in this version: second button layer (HyperShift), stage switching with the DPI button, macros.");
    assert!(note[1] > 338 && note[3] == 36, "below the mouse, in two lines: {note:?}");
}

/// Every control with every kind of action, in a window of this size, with the longest texts.
#[track_caller]
fn stands_in(dpi: i32, size: Option<(i32, i32)>) {
    hidden();
    let home = Home::new();
    let app =
        holding(&home, &[("05", "02020F46000000"), ("04", "02024B46000000"), ("60", OTHER), ("39", "0C010000000000")]);
    assert_eq!(does(&app, "Thumb button, front"), "Ctrl+Shift+Alt+Win+Print Screen");
    assert_eq!(does(&app, "Thumb button, back"), "Ctrl+Shift+Right Alt+Win+Print Screen");
    if let Some((wide, high)) = size {
        app.pretend(Pretend::Scale(dpi as u32));
        sized(&app, wide, high);
    } else {
        narrow(&app);
    }
    for (control, .., kinds) in CONTROLS {
        label(&app, control).click();
        nothing_is_cut(&app, dpi, control);
        // Those that write are left alone.
        for kind in kinds.iter().filter(|kind| USUAL.contains(kind)) {
            app.list(KINDS).choose(kind);
            nothing_is_cut(&app, dpi, &format!("{control}, {kind}"));
        }
    }
    // The panel is below the drawing when there is no room beside it.
    let panel = place_of(&app, &app.part("heading", "Top button").told());
    let first = place_of(&app, &label(&app, "Left button").told());
    assert_eq!(panel[1] > first[1] + 100, size.is_none());
}

#[test]
fn the_name_of_a_key_stays_whole_in_the_panel() {
    hidden();
    let home = Home::new();
    let app = holding(&home, &[("05", "02020F46000000")]);
    sized(&app, 960, 600);
    label(&app, "Thumb button, front").click();
    assert!(app.says("Now: Ctrl+Shift+Alt+Win+\nPrint Screen"));
}

#[test]
fn a_line_stands_between_the_drawing_and_the_panel() {
    hidden();
    let home = Home::new();
    let app = on(&home);
    let line = color(&app, "line");
    for (wide, high) in [(1080, 760), (960, 600)] {
        sized(&app, wide, high);
        // As short as a panel can be, and one that is longer than the smallest window.
        for (control, kind) in [("Left button", None), ("Top button", Some(MEDIA))] {
            label(&app, control).click();
            if let Some(kind) = kind {
                app.list(KINDS).choose(kind);
            }
            let panel = place_of(&app, &app.part("heading", control).told())[0];
            let picture = Picture::of(app.page(), false);
            let whole = |x: i32| (0..picture.height).all(|y| picture.at(x, y) == line);
            assert!(whole(panel - 9), "{control} at {wide}: it goes down to the end");
            assert!(!whole(panel - 10) && !whole(panel - 8), "{control} at {wide}: it is one wide");
        }
    }
}

#[test]
fn nothing_is_cut_in_the_first_window() {
    stands_in(96, Some((1080, 760)));
}

#[test]
fn nothing_is_cut_in_the_smallest_window() {
    stands_in(96, Some((960, 600)));
}

#[test]
fn nothing_is_cut_at_a_larger_scale() {
    stands_in(144, Some((1440, 900)));
}

#[test]
fn nothing_is_cut_in_a_narrow_window() {
    stands_in(240, None);
}

#[test]
fn pictures() {
    hidden();
    let home = Home::new();
    let app = holding(&home, &[("05", "02020F46000000"), ("60", OTHER), ("39", "0C010000000000")]);
    let keep = |name: &str| Picture::of(app.window, false).keep(&format!("buttons-{name}"));
    sized(&app, 1080, 760);
    label(&app, "Thumb button, back").click();
    keep("dark");
    label(&app, "Thumb button, front").click();
    keep("dark-longest");
    app.recorder(RECORDER).click();
    app.stroke(CTRL.0, CTRL.1, true);
    keep("dark-modifier");
    app.stroke(CTRL.0, CTRL.1, false);
    for (theme, name) in [(Pretend::Light, "light"), (Pretend::Contrast, "contrast"), (Pretend::Dark, "dark")] {
        app.pretend(theme);
        label(&app, "Top button").click();
        keep(&format!("{name}-other"));
        label(&app, "Left button").click();
        keep(&format!("{name}-left"));
    }
    sized(&app, 960, 600);
    label(&app, "Wheel down").click();
    keep("smallest");
    app.pretend(Pretend::Scale(192));
    sized(&app, 1920, 1040);
    keep("scale-200");
    narrow(&app);
    keep("narrow");
    label(&app, "Thumb button, front").click();
    app.button(USE).corners();
    keep("narrow-key");
    app.list(KINDS).choose(MEDIA);
    app.group(MEDIA).choice("Search").corners();
    keep("narrow-media");
    until_so("it is drawn", || Picture::of(app.window, false).colors() > 20);
}
