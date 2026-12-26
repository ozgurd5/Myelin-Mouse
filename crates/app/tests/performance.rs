//! The Performance screen, on the recorded mouse.

mod common;

use common::parts::Part;
use common::picture::Picture;
use common::{hidden, inside, screen, send, until_so, App, Connection, Home, Pretend};
use serde_json::Value as Json;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER, WA_ACTIVE, WM_ACTIVATE};

const FIVE: [(u16, u16); 5] = [(400, 400), (800, 800), (1600, 1600), (3200, 3200), (6400, 6400)];
const ONLY_THROUGH_THE_RECEIVER: &str =
    "Only through the receiver. The mouse is on Bluetooth, which doesn't reach this setting.";
const FASTER: &str = "Over Bluetooth the pointer now moves faster than through the receiver. The mouse's DPI is the \
                      same; Windows' \"Enhance pointer precision\" speeds up Bluetooth's fewer, larger movements more.";
const PRECISION: &str = "Enhance pointer precision";
const SEPARATE: &str = "Separate horizontal and vertical";

/// Stages as the mouse holds them: the active one, how many, then each.
fn stages(active: u8, all: &[(u16, u16)]) -> String {
    let each = (1..).zip(all).map(|(n, (x, y))| format!("{n:02X}{x:04X}{y:04X}0000"));
    format!("{active:02X}{:02X}{}", all.len(), each.collect::<String>())
}

/// `FIVE`, with another value in one of them.
fn with(stage: usize, dpi: (u16, u16)) -> [(u16, u16); 5] {
    let mut all = FIVE;
    all[stage - 1] = dpi;
    all
}

/// The mouse holds these stages, and is set to the DPI of the active one.
#[track_caller]
fn until_it_holds(app: &App, active: u8, all: &[(u16, u16)]) {
    app.until_mouse_holds("04/86", &stages(active, all));
    let (x, y) = all[usize::from(active) - 1];
    app.until_mouse_holds("04/85", &format!("{x:04X}{y:04X}"));
}

/// A mouse that holds these stages from the start.
fn holding(active: u8, all: &[(u16, u16)]) -> String {
    let (x, y) = all[usize::from(active) - 1];
    format!("hold 04/86 {};hold 04/85 {x:04X}{y:04X}", stages(active, all))
}

/// How often the stages were written. The DPI of the active one goes with them each time.
#[track_caller]
fn stage_writes(app: &App, act: impl FnOnce()) -> usize {
    let writes = app.writes(act);
    let of = |command: &str| writes.iter().filter(|write| write.starts_with(command)).count();
    assert_eq!((of("04/05"), of("04/06") * 2), (of("04/06"), writes.len()), "{writes:#?}");
    of("04/06")
}

/// The number of a stage's slider, and what stands in its box.
#[track_caller]
fn shown(app: &App, name: &str) -> (f64, String) {
    (app.slider(name).number(), app.field(&format!("{name}, DPI")).text())
}

/// Every row that stands there: its name, and what it holds.
#[track_caller]
fn rows(app: &App) -> Vec<(String, f64)> {
    let names = app.group("Active stage").choices();
    names.into_iter().map(|name| (name.clone(), app.slider(&name).number())).collect()
}

fn to_the_front(app: &App) {
    send(app.window, WM_ACTIVATE, WA_ACTIVE as usize, 0);
    app.settle();
}

/// What Windows was asked to change so far.
fn asked(app: &App) -> Vec<String> {
    let Json::Array(all) = app.asks("asked") else { panic!("no list") };
    all.iter().filter_map(Json::as_str).map(String::from).collect()
}

/// The window with its edges is so large, in the pixels of the screen, and in its corner, so that all of it is drawn.
fn resize(app: &App, wide: i32, high: i32) {
    // SAFETY: only numbers are passed.
    unsafe { SetWindowPos(app.window, None, 0, 0, wide, high, SWP_NOZORDER | SWP_NOACTIVATE) }.expect("moved");
    app.settle();
}

/// Where something of the page is, in units from the left of the page and from the top of what is laid out on it.
#[track_caller]
fn at(part: &Json, app: &App) -> [i64; 4] {
    let page = inside(app.page());
    let down = app.state()["page"]["down"].as_i64().expect("how far down");
    let n = |i: usize| part["place"][i].as_i64().expect("a place");
    let dpi = app.state()["dpi"].as_i64().expect("a scale");
    [n(0) - i64::from(page.left), n(1) - i64::from(page.top) + down, n(2) - n(0), n(3) - n(1)].map(|n| n * 96 / dpi)
}

/// Nothing stands out over the page, and nothing lies over anything else.
#[track_caller]
fn nothing_is_covered(app: &App) {
    let page = app.state()["page"]["place"].clone();
    let dpi = app.state()["dpi"].as_i64().expect("a scale");
    let wide = (page[2].as_i64().expect("a place") - page[0].as_i64().expect("a place")) * 96 / dpi;
    let parts = app.parts();
    // What holds others is as large as they are.
    let alone = |part: &&Json| part["window"] == "page" && !["group", "list"].iter().any(|role| part["role"] == *role);
    let all: Vec<&Json> = parts.iter().filter(alone).collect();
    for (n, one) in all.iter().enumerate() {
        let a = at(one, app);
        assert!(a[0] >= 0 && a[0] + a[2] <= wide - 12, "over the edge of {wide}: {a:?} {one:#}");
        for other in &all[n + 1..] {
            // The buttons of a notice lie on it.
            if other["parent"] == one["id"] {
                continue;
            }
            let b = at(other, app);
            let over = |i: usize| (a[i] + a[i + 2]).min(b[i] + b[i + 2]) - a[i].max(b[i]);
            // Two choices side by side share a border.
            assert!(over(0) <= 2 || over(1) <= 2, "over each other: {one:#} at {a:?} and {other:#} at {b:?}");
        }
    }
}

// --- What holds in every state

#[test]
fn it_can_be_read_told_apart_and_reached() {
    hidden();
    let home = Home::new();
    screen::stands(&App::on(&home, "Performance"));
}

#[test]
fn it_can_be_read_told_apart_and_reached_with_two_values_and_every_notice() {
    hidden();
    let home = Home::new();
    let outside = format!("bluetooth;precision on;{};hold 04/85 05DC05DC", holding(2, &[(400, 800), (18000, 17950)]));
    let app = App::on_outside(&home, "Performance", &outside);
    assert_eq!(app.messages().len(), 2, "{:?}", app.messages());
    screen::stands(&app);
}

#[test]
fn it_can_be_read_told_apart_and_reached_with_one_stage() {
    hidden();
    let home = Home::new();
    screen::stands(&App::on_outside(&home, "Performance", &holding(1, &[(1600, 1600)])));
}

#[test]
fn nothing_is_cut_and_nothing_covers_anything() {
    hidden();
    for (name, outside) in [
        ("five", String::new()),
        (
            "two-values",
            format!(
                "bluetooth;precision on;{};hold 04/85 05DC05DC",
                holding(4, &[(100, 18000), (800, 400), (1600, 1600), (17950, 18000)])
            ),
        ),
    ] {
        let home = Home::new();
        let app = App::on_outside(&home, "Performance", &outside);
        // The smallest window, and the first one.
        for (wide, high) in [(960, 600), (1080, 760)] {
            resize(&app, wide, high);
            nothing_is_covered(&app);
            Picture::of(app.window, false).keep(&format!("performance-{name}-{wide}"));
        }
        resize(&app, 1080, 760);
        // Each stage says at once that it is written.
        app.steer("stop at write");
        app.button("Remove stage 1").click();
        app.steer("stopped");
        nothing_is_covered(&app);
        app.steer("go");
        for (theme, of) in [(Pretend::Light, "light"), (Pretend::Contrast, "contrast"), (Pretend::Dark, "dark")] {
            app.pretend(theme);
            Picture::of(app.window, false).keep(&format!("performance-{name}-{of}"));
        }
        for (scale, wide, high) in [(120, 1200, 750), (144, 1440, 900), (192, 1920, 1200)] {
            app.pretend(Pretend::Scale(scale));
            resize(&app, wide, high);
            nothing_is_covered(&app);
        }
        Picture::of(app.window, false).keep(&format!("performance-{name}-200"));
    }
}

/// The places of `design/system/screens.html`, `size=smallest&screen=performance&sizes=1`, less the window's own above
/// and beside the page.
#[test]
fn everything_stands_where_the_design_has_it() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    resize(&app, 960, 600);
    let place_of = |part: Part| at(&part.told(), &app);
    // The knob stands out by half at either end of the line.
    let slider = |left: i64, top: i64| [left - 5, top, 407 + 10, 28];
    assert_eq!(place_of(app.part("heading", "Sensitivity stages"))[..2], [20, 0]);
    assert_eq!(place_of(app.slider("Stage 1")), slider(212, 48));
    assert_eq!(place_of(app.field("Stage 1, DPI")), [635, 48, 72, 28]);
    assert_eq!(place_of(app.button("Remove stage 1")), [743, 47, 32, 30]);
    assert_eq!(place_of(app.slider("Stage 5")), slider(212, 48 + 4 * 36));
    assert_eq!(place_of(app.button("Add stage")), [20, 228, 92, 28]);
    assert_eq!(place_of(app.part("heading", "Report rate"))[..2], [20, 276]);
    let rate = app.group("Report rate");
    assert_eq!(place_of(rate.choice("125 Hz, every 8 ms")), [20, 304, 104, 44]);
    assert_eq!(place_of(rate.choice("1000 Hz, every 1 ms")), [226, 304, 104, 44]);
    assert_eq!(place_of(app.part("heading", "Pointer in Windows"))[..2], [20, 364]);
    assert_eq!(place_of(app.check(PRECISION))[..2], [20, 392]);

    app.check(SEPARATE).click();
    assert_eq!(place_of(app.slider("Stage 1, horizontal")), slider(212, 48));
    assert_eq!(place_of(app.slider("Stage 1, vertical")), slider(212, 76));
    assert_eq!(place_of(app.field("Stage 1, vertical, DPI")), [635, 76, 72, 28]);
    assert_eq!(place_of(app.button("Remove stage 1")), [743, 61, 32, 30]);
    assert_eq!(place_of(app.slider("Stage 2, horizontal")), slider(212, 48 + 64));
}

// --- The stages

#[test]
fn the_stages_are_those_of_the_mouse_and_the_active_one_is_called_so() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    let names = ["Stage 1", "Stage 2", "Stage 3", "Stage 4", "Stage 5"];
    let values = [400.0, 800.0, 1600.0, 3200.0, 6400.0];
    assert_eq!(rows(&app), names.map(String::from).into_iter().zip(values).collect::<Vec<_>>());
    for (name, value) in names.into_iter().zip(values) {
        assert_eq!(shown(&app, name), (value, value.to_string()));
    }
    assert_eq!(app.group("Active stage").chosen().as_deref(), Some("Stage 3"));
    let beside = |name: &str| {
        let (word, row) = (at(&app.part("words", "active").told(), &app), at(&app.slider(name).told(), &app));
        word[1] >= row[1] && word[1] + word[3] <= row[1] + row[3]
    };
    assert!(beside("Stage 3") && !beside("Stage 2"), "the word stands in the row of the active one");
    assert!(app.says("5 of 5. A mouse holds up to 5 stages."));

    // Changed by another program: there after a refresh, and nothing is written for it.
    app.steer(&format!("hold 04/86 {}", stages(1, &[(450, 450), (5000, 5000)])));
    app.steer("hold 04/85 01C201C2");
    let writes = app.writes(|| {
        app.press(VK_F5, &[]);
        until_so("the stages are read", || app.group("Active stage").choices().len() == 2);
    });
    assert_eq!(writes, [""; 0]);
    assert_eq!(rows(&app), [("Stage 1".to_owned(), 450.0), ("Stage 2".to_owned(), 5000.0)]);
    assert_eq!(app.group("Active stage").chosen().as_deref(), Some("Stage 1"));
    assert!(beside("Stage 1") && app.says("2 of 5"));
}

#[test]
fn an_arrow_only_goes_to_a_stage_and_space_or_enter_makes_it_active() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    let group = app.group("Active stage");
    let stops = app.parts().iter().filter(|part| part["stop"] == true && part["role"] == "choice").count();
    assert_eq!(stops, 2, "one for the stages and one for the report rate");
    group.choice("Stage 3").focus();
    let writes = app.writes(|| {
        for next in ["Stage 4", "Stage 5", "Stage 1", "Stage 2", "Stage 3", "Stage 4"] {
            app.press(VK_DOWN, &[]);
            assert!(group.choice(next).has_keyboard(), "{next}");
            assert_eq!(group.chosen().as_deref(), Some("Stage 3"));
        }
    });
    assert_eq!(writes, [""; 0], "passing over them writes nothing");

    assert_eq!(stage_writes(&app, || app.press(VK_SPACE, &[])), 1);
    until_it_holds(&app, 4, &FIVE);
    assert_eq!(group.chosen().as_deref(), Some("Stage 4"));
    app.message("Stage 4 is active, 3200 DPI");
    app.press(VK_UP, &[]);
    app.press(VK_UP, &[]);
    assert_eq!(stage_writes(&app, || app.press(VK_RETURN, &[])), 1);
    until_it_holds(&app, 2, &FIVE);
    assert_eq!(app.writes(|| group.choose("Stage 2")), [""; 0], "it is active already");

    // Back again, and the keyboard with it.
    app.message("Stage 2 is active, 800 DPI").button("Undo").click();
    until_it_holds(&app, 4, &FIVE);
    assert!(group.choice("Stage 2").has_keyboard(), "at the choice that was made");
    assert_eq!(group.chosen().as_deref(), Some("Stage 4"));
}

#[test]
fn a_key_moves_a_slider_by_one_step_and_is_written_when_it_comes_up() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    let slider = app.slider("Stage 3");
    slider.focus();
    assert_eq!(stage_writes(&app, || app.press(VK_RIGHT, &[])), 1);
    until_it_holds(&app, 3, &with(3, (1650, 1650)));
    assert_eq!(shown(&app, "Stage 3"), (1650.0, "1650".into()));
    app.message("Stage 3 set to 1650 DPI").button("Undo").click();
    until_it_holds(&app, 3, &FIVE);
    let back = app.message("Stage 3 back to 1600 DPI");
    assert!(!app.parts().iter().any(|part| part["name"] == "Undo"), "{back:?} has nothing to undo");
    assert!(slider.has_keyboard(), "the keyboard is back at what was changed");

    // Held down it only moves.
    let writes = stage_writes(&app, || {
        for again in [false, true, true, true] {
            app.press_in(app.page(), VK_RIGHT, &[], again);
        }
        assert_eq!(shown(&app, "Stage 3"), (1800.0, "1800".into()), "the box shows where the knob is");
        assert_eq!(app.steer("holds 04/86"), stages(3, &FIVE), "nothing is written yet");
        app.lift_key(VK_RIGHT);
    });
    assert_eq!(writes, 1);
    until_it_holds(&app, 3, &with(3, (1800, 1800)));

    // From a number between two steps to the next step on either side.
    let field = app.field("Stage 3, DPI");
    for (key, to) in [(VK_RIGHT, 1650), (VK_LEFT, 1600)] {
        field.enter("1610");
        until_it_holds(&app, 3, &with(3, (1610, 1610)));
        assert_eq!(shown(&app, "Stage 3"), (1610.0, "1610".into()), "shown as it is");
        slider.focus();
        app.press(key, &[]);
        until_it_holds(&app, 3, &with(3, (to, to)));
    }
}

#[test]
fn a_slider_has_as_much_room_for_low_numbers_as_for_high_ones() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    let slider = app.slider("Stage 4");
    let number = slider.told()["number"].clone();
    assert_eq!((&number["low"], &number["high"], &number["step"]), (&100.0.into(), &18000.0.into(), &50.0.into()));

    let [left, top, right, bottom] = slider.corners();
    let (left, right, y) = (left + 5, right - 5, (top + bottom) / 2);
    let room = f64::from(right - left) * 4f64.ln() / 180f64.ln();
    let writes = stage_writes(&app, || {
        app.down(app.page(), right, y);
        assert_eq!(slider.number(), 18000.0);
        for (x, dpi) in [(left, 100.0), (left + room.round() as i32, 400.0), (right - room.round() as i32, 4500.0)] {
            app.pretend(Pretend::Pointer(true, x, y));
            assert!((slider.number() - dpi).abs() <= 50.0, "{} and not {dpi}", slider.number());
            assert_eq!(slider.number() % 50.0, 0.0);
        }
        assert_eq!(app.steer("holds 04/86"), stages(3, &FIVE), "nothing is written while it is dragged");
        app.up(app.page(), left, y);
    });
    assert_eq!(writes, 1, "when it is let go");
    // Where it is let go counts, not where it was pointed at last.
    let dpi = slider.number() as u16;
    until_it_holds(&app, 3, &with(4, (dpi, dpi)));

    slider.drag_to(1800.0);
    until_it_holds(&app, 3, &with(4, (1800, 1800)));
    app.message("Stage 4 set to 1800 DPI");
}

#[test]
fn a_box_takes_any_whole_number_and_brings_others_to_the_nearest_end() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    let field = app.field("Stage 2, DPI");
    for (typed, dpi) in [("1610", 1610u16), ("99", 100), ("20000", 18000), ("1.234", 1234)] {
        assert_eq!(stage_writes(&app, || field.enter(typed)), 1, "{typed}");
        until_it_holds(&app, 3, &with(2, (dpi, dpi)));
        assert_eq!(shown(&app, "Stage 2"), (f64::from(dpi), dpi.to_string()), "{typed}");
        app.message(&format!("Stage 2 set to {dpi} DPI"));
    }
    // What is no number, and what the mouse holds already, writes nothing, and the box shows what the mouse holds.
    for typed in ["fast", "", "-400", "16.5k", "1234", "1,234"] {
        assert_eq!(app.writes(|| field.enter(typed)), [""; 0], "{typed}");
        assert_eq!(field.text(), "1234", "after {typed:?}");
    }
    // Leaving it is as good as Enter.
    field.type_text("900");
    assert_eq!(stage_writes(&app, || app.press(VK_TAB, &[])), 1);
    until_it_holds(&app, 3, &with(2, (900, 900)));
    app.message("Stage 2 set to 900 DPI").button("Undo").click();
    until_it_holds(&app, 3, &with(2, (1234, 1234)));
    assert!(app.slider("Stage 2").has_keyboard());
}

#[test]
fn a_stage_is_added_as_a_copy_of_the_last_and_there_are_five_at_most() {
    hidden();
    let home = Home::new();
    let app = App::on_outside(&home, "Performance", &holding(2, &FIVE[..4]));
    let add = app.button("Add stage");
    assert!(app.says("4 of 5") && !add.is_grey());
    assert_eq!(stage_writes(&app, || add.click()), 1);
    let more = [FIVE[0], FIVE[1], FIVE[2], FIVE[3], FIVE[3]];
    until_it_holds(&app, 2, &more);
    assert_eq!(shown(&app, "Stage 5"), (3200.0, "3200".into()));
    assert_eq!(app.group("Active stage").chosen().as_deref(), Some("Stage 2"), "the active one stays");

    let why = "5 of 5. A mouse holds up to 5 stages.";
    assert!(add.is_grey() && app.says(why));
    assert_eq!(add.help(), why);
    assert_eq!(app.writes(|| add.click_though_grey()), [""; 0]);

    app.message("Stage 5 added, 3200 DPI").button("Undo").click();
    until_it_holds(&app, 2, &FIVE[..4]);
    app.message("Sensitivity stages put back");
    assert!(add.has_keyboard() && !add.is_grey());
}

#[test]
fn a_stage_is_removed_and_the_one_before_it_becomes_active() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    // The active one.
    assert_eq!(stage_writes(&app, || app.button("Remove stage 3").click()), 1);
    until_it_holds(&app, 2, &[FIVE[0], FIVE[1], FIVE[3], FIVE[4]]);
    assert_eq!(app.group("Active stage").chosen().as_deref(), Some("Stage 2"));
    app.message("Stage 3 removed").button("Undo").click();
    until_it_holds(&app, 3, &FIVE);
    assert!(app.button("Remove stage 3").has_keyboard());

    // One before it: the same one stays active under its new number.
    app.button("Remove stage 1").click();
    until_it_holds(&app, 2, &FIVE[1..]);
    app.message("Stage 1 removed");
    // From the end, until one is left.
    for left in [3, 2, 1] {
        app.button(&format!("Remove stage {}", left + 1)).click();
        app.message(&format!("Stage {} removed", left + 1));
        app.until_mouse_holds("04/86", &stages(left.min(2) as u8, &FIVE[1..=left]));
    }
    let last = app.button("Remove stage 1");
    assert!(last.is_grey() && app.says("1 of 5. A mouse needs at least one stage."));
    assert_eq!(last.help(), "A mouse needs at least one stage.");
    assert_eq!(app.writes(|| last.click_though_grey()), [""; 0]);
    assert_eq!(rows(&app), [("Stage 1".to_owned(), 800.0)]);
}

// --- Two directions

#[test]
fn two_values_are_shown_without_a_write_and_each_is_changed_alone() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    let separate = app.check(SEPARATE);
    assert!(!separate.is_ticked());
    assert_eq!(app.writes(|| separate.click()), [""; 0], "showing two values changes nothing");
    assert!(separate.is_ticked());
    for name in ["Stage 1, horizontal", "Stage 1, vertical"] {
        assert_eq!(shown(&app, name), (400.0, "400".into()));
    }
    assert_eq!(app.writes(|| separate.click()), [""; 0], "with nothing to lose there is no question");
    assert!(!separate.is_ticked() && app.has("slider", "Stage 1"));

    separate.click();
    app.field("Stage 3, vertical, DPI").enter("800");
    until_it_holds(&app, 3, &with(3, (1600, 800)));
    app.message("Stage 3 set to 1600 × 800 DPI").button("Undo").click();
    until_it_holds(&app, 3, &FIVE);
    assert!(app.slider("Stage 3, vertical").has_keyboard());
    assert!(separate.is_ticked(), "it stays on");
    app.slider("Stage 1, horizontal").focus();
    app.press(VK_RIGHT, &[]);
    until_it_holds(&app, 3, &with(1, (450, 400)));
    app.message("Stage 1 set to 450 × 400 DPI").button("Undo").click();
    until_it_holds(&app, 3, &FIVE);
    assert!(app.slider("Stage 1, horizontal").has_keyboard());
}

#[test]
fn a_mouse_with_two_values_shows_both_and_is_asked_which_one_stays() {
    hidden();
    let home = Home::new();
    let all = [(400, 400), (800, 400), (1600, 3200)];
    let app = App::on_outside(&home, "Performance", &holding(2, &all));
    let separate = app.check(SEPARATE);
    assert!(separate.is_ticked(), "by itself");
    assert_eq!(shown(&app, "Stage 2, horizontal"), (800.0, "800".into()));
    assert_eq!(shown(&app, "Stage 2, vertical"), (400.0, "400".into()));

    let press = || common::post(app.page(), windows::Win32::UI::WindowsAndMessaging::WM_KEYDOWN, 0x20, 1);
    let ask = |answer: &str| {
        separate.focus();
        press();
        let question = app.question();
        assert_eq!(question.buttons(), ["Keep horizontal", "Keep vertical", "Cancel"]);
        let texts = question.texts().join(" ");
        assert!(texts.contains("Use one sensitivity for both directions?"), "{texts}");
        assert!(
            texts.contains("Some stages have different horizontal and vertical values. Which should every stage keep?"),
            "{texts}"
        );
        question.answer(answer);
    };
    assert_eq!(app.writes(|| ask("Cancel")), [""; 0]);
    assert!(separate.is_ticked() && app.has("slider", "Stage 2, vertical"), "it stays on");

    for (answer, one) in [
        ("Keep horizontal", [(400, 400), (800, 800), (1600, 1600)]),
        ("Keep vertical", [(400, 400), (400, 400), (3200, 3200)]),
    ] {
        assert_eq!(stage_writes(&app, || ask(answer)), 1, "{answer}");
        until_it_holds(&app, 2, &one);
        assert!(!separate.is_ticked() && app.has("slider", "Stage 2"));
        app.message("Sensitivity stages changed").button("Undo").click();
        until_it_holds(&app, 2, &all);
        assert!(separate.is_ticked(), "two values are back, and so is the tick");
        assert!(separate.has_keyboard());
    }
    // A write that fails leaves both values, so both are shown.
    app.steer("refuse 04/06");
    ask("Keep vertical");
    until_so("it is said", || app.pretend(Pretend::Failures) == 1);
    assert!(separate.is_ticked() && app.has("slider", "Stage 2, vertical"));
}

// --- What goes wrong

#[test]
fn a_refused_change_says_so_and_the_stages_stay() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    app.steer("refuse 04/06");
    let slider = app.slider("Stage 3");
    slider.focus();
    app.press(VK_RIGHT, &[]);
    let refused =
        app.message("Couldn't change the sensitivity stages. The mouse refused 400, 800, 1650, 3200, 6400 DPI.");
    assert_eq!(shown(&app, "Stage 3"), (1600.0, "1600".into()), "what the mouse holds");
    assert_eq!(app.steer("holds 04/86"), stages(3, &FIVE));
    app.steer("accept 04/06");
    refused.button("Try again").click();
    until_it_holds(&app, 3, &with(3, (1650, 1650)));
    assert!(slider.has_keyboard(), "the keyboard is back at what was changed");
    until_so("the failure is gone", || !refused.is_there());
}

#[test]
fn what_is_being_written_is_shown_and_can_be_changed_further() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    // In which row it is said, by the height of a slider.
    let row = || {
        let said = at(&app.part("status", "writing...").told(), &app);
        (1..=5).find(|n| {
            app.has("slider", &format!("Stage {n}")) && {
                let slider = at(&app.slider(&format!("Stage {n}")).told(), &app);
                said[1] >= slider[1] && said[1] + said[3] <= slider[1] + slider[3]
            }
        })
    };
    app.steer("stop at write");
    app.field("Stage 2, DPI").enter("900");
    app.steer("stopped");
    assert_eq!(shown(&app, "Stage 2"), (900.0, "900".into()), "the new value");
    assert_eq!(row(), Some(2));
    assert!(!app.slider("Stage 2").is_grey());
    // Another stage meanwhile: both are there in the end.
    app.field("Stage 1, DPI").enter("500");
    app.steer("go");
    let mut both = with(2, (900, 900));
    both[0] = (500, 500);
    until_it_holds(&app, 3, &both);
    until_so("nothing is written any more", || !app.has("status", "writing..."));

    app.steer("stop at write");
    app.group("Active stage").choose("Stage 1");
    app.steer("stopped");
    assert_eq!((row(), app.group("Active stage").chosen().as_deref()), (Some(1), Some("Stage 1")));
    app.steer("go");
    until_it_holds(&app, 1, &both);
    until_so("nothing is written any more", || !app.has("status", "writing..."));

    // What concerns no single stage is said beside the heading, and the report rate beside its own.
    let beside = |heading: &str| {
        let (said, head) =
            (at(&app.part("status", "writing...").told(), &app), at(&app.part("heading", heading).told(), &app));
        said[1] >= head[1] && said[1] + said[3] <= head[1] + head[3] && said[0] > head[0] + head[2]
    };
    app.steer("stop at write");
    app.button("Remove stage 5").click();
    app.steer("stopped");
    assert!(beside("Sensitivity stages"));
    app.steer("go");
    until_so("nothing is written any more", || !app.has("status", "writing..."));
    app.steer("stop at write");
    app.group("Report rate").choose("125 Hz, every 8 ms");
    app.steer("stopped");
    assert!(beside("Report rate"));
    assert_eq!(app.group("Report rate").chosen().as_deref(), Some("125 Hz, every 8 ms"));
    app.steer("go");
    app.until_mouse_holds("00/85", "08");
}

#[test]
fn a_value_that_was_not_read_is_unknown_and_the_rest_is_usable() {
    hidden();
    let home = Home::new();
    let app = App::on_outside(&home, "Performance", "refuse 00/85");
    assert!(app.group("Report rate").choice("500 Hz, every 2 ms").is_grey() && app.says("Unknown"));
    assert!(!app.slider("Stage 1").is_grey());
    // Before the first change everything is saved, and for that everything has to be read.
    app.steer("accept 00/85");
    app.group("Active stage").choose("Stage 1");
    until_it_holds(&app, 1, &FIVE);
}

// --- A DPI that is no stage

#[test]
fn a_dpi_that_is_no_stage_is_told_and_brought_back() {
    hidden();
    let home = Home::new();
    let app = App::on_outside(&home, "Performance", "hold 04/85 05DC05DC");
    let text = "The mouse is set to 1500 DPI, which isn't one of its stages.";
    let notice = app.message(text);
    let buttons = |app: &App| {
        let parts = app.parts();
        let on = |part: &&Json| part["role"] == "button" && part["parent"].as_str().is_some_and(|p| p.contains("off"));
        parts.iter().filter(on).map(|part| part["name"].as_str().unwrap_or("").to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(buttons(&app), ["Use stage 3"], "with five stages there is no room for another");
    assert!(at(&notice.told(), &app)[1] < at(&app.part("heading", "Sensitivity stages").told(), &app)[1]);
    assert_eq!(stage_writes(&app, || notice.button("Use stage 3").click()), 1);
    until_it_holds(&app, 3, &FIVE);
    until_so("the notice is gone", || !notice.is_there());
    app.message("Stage 3 is active, 1600 DPI");
}

#[test]
fn a_dpi_that_is_no_stage_can_become_one() {
    hidden();
    let home = Home::new();
    let outside = format!("{};hold 04/85 05DC05DC", holding(1, &FIVE[..2]));
    let app = App::on_outside(&home, "Performance", &outside);
    let notice = app.message("The mouse is set to 1500 DPI, which isn't one of its stages.");
    notice.button("Use stage 1");
    assert_eq!(stage_writes(&app, || notice.button("Add it as a stage").click()), 1);
    until_it_holds(&app, 3, &[FIVE[0], FIVE[1], (1500, 1500)]);
    assert!(!notice.is_there());
    app.message("Stage 3 added, 1500 DPI").button("Undo").click();
    until_it_holds(&app, 1, &FIVE[..2]);
    assert!(app.button("Add stage").has_keyboard());
}

// --- The report rate

#[test]
fn each_report_rate_is_written() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    let rate = app.group("Report rate");
    let names = ["125 Hz, every 8 ms", "500 Hz, every 2 ms", "1000 Hz, every 1 ms"];
    assert_eq!((rate.choices(), rate.chosen()), (names.map(String::from).to_vec(), Some(names[2].into())));
    assert!(app.says("The difference is hard to feel. The rate shown is read back from the mouse."));
    assert_eq!(app.writes(|| rate.choose(names[2])), [""; 0], "the mouse has it already");
    for (name, hz, code) in [(names[0], 125, "08"), (names[1], 500, "02"), (names[2], 1000, "01")] {
        assert_eq!(app.writes(|| rate.choose(name)), [format!("00/05 {code}")]);
        app.until_mouse_holds("00/85", code);
        assert_eq!(rate.chosen().as_deref(), Some(name));
        app.message(&format!("Report rate set to {hz} Hz"));
    }
    app.message("Report rate set to 1000 Hz").button("Undo").click();
    app.until_mouse_holds("00/85", "02");
    app.message("Report rate back to 500 Hz");
    assert!(rate.choice(names[1]).has_keyboard());
}

#[test]
fn over_bluetooth_only_the_report_rate_is_grey_and_says_why() {
    hidden();
    let home = Home::new();
    let app = App::on_outside(&home, "Performance", "bluetooth");
    let rate = app.group("Report rate");
    assert!(app.says(ONLY_THROUGH_THE_RECEIVER) && rate.is_grey() && rate.chosen().is_none());
    let parts = app.parts();
    let grey = parts.iter().filter(|part| part["window"] == "page" && part["enabled"] == false);
    let grey: Vec<&str> = grey.map(|part| part["name"].as_str().unwrap_or("")).collect();
    assert_eq!(
        grey,
        ["Add stage", "Report rate", "125 Hz, every 8 ms", "500 Hz, every 2 ms", "1000 Hz, every 1 ms"],
        "with five stages no other can be added"
    );
    let choice = rate.choice("500 Hz, every 2 ms");
    assert_eq!(choice.help(), ONLY_THROUGH_THE_RECEIVER);
    assert_eq!(app.writes(|| choice.click_though_grey()), [""; 0]);
    app.field("Stage 5, DPI").enter("18000");
    until_it_holds(&app, 3, &with(5, (18000, 18000)));
}

// --- The pointer in Windows

#[test]
fn the_setting_of_windows_is_shown_and_switched_both_ways() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    let precision = app.check(PRECISION);
    assert!(!precision.is_ticked());
    assert!(app.says(
        "A setting of Windows, for every mouse on this computer: the faster you move the mouse, the further the \
         pointer goes for the same distance. When it is off, the pointer moves the same over Bluetooth and through the \
         receiver."
    ));
    // Somebody changes it in Windows' own dialog.
    app.steer("precision on");
    to_the_front(&app);
    assert!(precision.is_ticked());
    assert_eq!(app.messages(), [""; 0], "through the receiver there is nothing to say about it");
    assert_eq!(asked(&app).len(), 0, "it was only read");

    let writes = app.writes(|| precision.click());
    assert!(writes.is_empty() && !precision.is_ticked(), "nothing of it goes to the mouse: {writes:?}");
    app.message("Enhance pointer precision is off in Windows");
    precision.focus();
    app.press(VK_SPACE, &[]);
    assert!(precision.is_ticked());
    app.message("Enhance pointer precision is on in Windows");
    assert_eq!(asked(&app), ["precision off", "precision on"]);
}

#[test]
fn over_bluetooth_a_note_says_why_the_pointer_is_faster() {
    hidden();
    let home = Home::new();
    let app = App::on_outside(&home, "Performance", "bluetooth");
    assert_eq!(app.messages(), [""; 0], "not while it is off");
    app.steer("precision on");
    to_the_front(&app);
    let note = app.message(FASTER);
    assert!(at(&note.told(), &app)[1] < at(&app.part("heading", "Sensitivity stages").told(), &app)[1]);
    // Windows does not take it: the note stays, and it is said where a person can change it.
    app.steer("refuse precision");
    note.button("Turn it off").click();
    app.message(
        "Couldn't change Enhance pointer precision. Windows didn't take the change. You can change it in Windows' \
         mouse settings, under Pointer Options.",
    );
    assert!(note.is_there() && app.check(PRECISION).is_ticked());
    app.steer("accept precision");
    note.button("Turn it off").click();
    app.message("Enhance pointer precision is off in Windows");
    assert!(!note.is_there() && !app.check(PRECISION).is_ticked());
    assert_eq!(app.pretend(Pretend::Failures), 0, "the failure is settled");
}

// --- Words

#[test]
fn what_needs_a_word_has_one_and_features_names_everything() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    assert!(app.says("Changes are written to the mouse when you let go, and read back."));
    for (of, text) in [
        (
            "Sensitivity stages",
            "Up to five saved sensitivities. One is active at a time. DPI is how far the pointer moves for each inch \
             the mouse moves; higher is faster.",
        ),
        (SEPARATE, "Lets sideways and up-down movement have different sensitivities."),
        (
            "Report rate",
            "How many times a second the mouse tells the computer where it is. Higher uses a little more battery.",
        ),
    ] {
        assert_eq!(app.button(&format!("About {of}")).help(), text);
    }
    let tables = app.asks("tables").to_string();
    for name in ["Sensitivity stages", SEPARATE, "Report rate", PRECISION] {
        assert!(tables.contains(name), "{name} is not in Features");
    }
}

#[test]
fn a_lost_mouse_leaves_its_stages_to_be_read() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    app.pretend(Pretend::Connection(Connection::Lost));
    assert_eq!(rows(&app).len(), 5);
    assert!(app.slider("Stage 1").is_grey() && app.group("Report rate").choice("125 Hz, every 8 ms").is_grey());
    Picture::of(app.window, false).keep("performance-lost");
}
