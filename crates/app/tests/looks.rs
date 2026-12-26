//! What a person sees and does on every screen, where the test of a single control does not look: how the page moves
//! under the hand, and that what is drawn tells what it is there to tell.

mod common;

use std::thread;
use std::time::{Duration, Instant};

use common::picture::Picture;
use common::{at, hidden, is_visible, place, post, send, start_with, until, until_so, windows_of, App, Home, Pretend};
use serde_json::Value as Json;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// How far a window is scrolled, as its scroll bar shows it.
fn scrolled(window: HWND) -> i32 {
    let mut info = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_POS, ..Default::default() };
    // SAFETY: the structure knows its size and lives here.
    unsafe { GetScrollInfo(window, SB_VERT, &mut info) }.expect("it can be scrolled");
    info.nPos
}

/// As small as the window can be, so that a long page has to be scrolled.
fn low(app: &App) {
    app.pretend(Pretend::Scale(192));
    // SAFETY: only numbers are passed.
    unsafe { SetWindowPos(app.window, None, 0, 0, 1, 1, SWP_NOZORDER | SWP_NOACTIVATE) }.expect("another size");
    app.settle();
}

fn color(app: &App, name: &str) -> u32 {
    let tables = app.asks("tables");
    let color = tables["colors"]["dark"][name].as_str().unwrap_or_else(|| panic!("no color {name}"));
    u32::from_str_radix(color.trim_start_matches('#'), 16).expect("a color")
}

/// What stands in this part of the page or the window, from the left and the top.
fn dots(picture: &Picture, [left, top, right, bottom]: [i32; 4]) -> Vec<u32> {
    (top..bottom).flat_map(|y| (left..right).map(move |x| (x, y))).map(|(x, y)| picture.at(x, y)).collect()
}

fn count(dots: &[u32], color: u32) -> usize {
    dots.iter().filter(|dot| **dot == color).count()
}

/// What was just drawn can stand in a picture a few frames later: looks again for a while, then says what is wrong.
#[track_caller]
fn is_seen(look: impl Fn() -> Result<(), String>) {
    let end = Instant::now() + Duration::from_secs(3);
    while let Err(why) = look() {
        assert!(Instant::now() < end, "{why}");
        thread::sleep(Duration::from_millis(20));
    }
}

/// `Err` with what it says, unless it is so.
fn right_so(is_so: bool, else_say: impl FnOnce() -> String) -> Result<(), String> {
    if is_so {
        Ok(())
    } else {
        Err(else_say())
    }
}

/// The turn of a wheel by one notch towards the person.
fn turn_wheel(app: &App, window: HWND) {
    let r = place(window);
    post(window, WM_MOUSEWHEEL, (-120i16 as u16 as usize) << 16, at(r.left + 60, r.top + 300));
    app.settle();
}

#[test]
fn the_wheel_turns_the_page_wherever_the_pointer_is() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &["--controls"]);
    for window in [app.page(), app.window] {
        send(app.page(), WM_VSCROLL, SB_TOP.0 as usize, 0);
        assert_eq!(scrolled(app.page()), 0);
        turn_wheel(&app, window);
        assert!(scrolled(app.page()) > 0, "over the page, and over the list and the bar too");
    }
}

#[test]
fn the_keys_of_the_page_turn_it() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &["--controls"]);
    let press = app.button("Press");
    app.pretend(Pretend::Focus(press.told()["key"].as_i64().expect("a number") as i32));
    let to = |key| {
        app.press(key, &[]);
        scrolled(app.page())
    };
    let one_line = to(VK_DOWN);
    let one_page = to(VK_NEXT);
    let end = to(VK_END);
    assert!(0 < one_line && one_line + 100 < one_page && one_page < end, "{one_line}, {one_page}, {end}");
    assert!(to(VK_PRIOR) < end);
    assert_eq!(to(VK_HOME), 0);
}

/// Between the two that are longer than the smallest window.
#[test]
fn a_screen_begins_at_its_top_wherever_the_last_one_was_left() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    app.button("Show the exchanges").click();
    low(&app);
    for next in ["Performance", "Device", "Performance"] {
        send(app.page(), WM_VSCROLL, SB_BOTTOM.0 as usize, 0);
        app.settle();
        assert!(scrolled(app.page()) > 0, "there is something to scroll before {next}");
        app.go_to(next);
        assert_eq!(scrolled(app.page()), 0, "{next}");
    }
}

#[test]
fn the_boxes_go_along_with_the_page() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    low(&app);
    let boxes = || {
        let found: Vec<(RECT, [i32; 4])> = app
            .parts()
            .iter()
            .filter_map(|part| Some((place(HWND(part["field"].as_u64()? as *mut _)), corners(part))))
            .collect();
        assert_eq!(found.len(), 5, "one for each stage");
        found
    };
    let lie_right = |when: &str| {
        for (window, [left, top, right, bottom]) in boxes() {
            let inside = window.left >= left && window.top >= top && window.right <= right && window.bottom <= bottom;
            assert!(inside, "{when}: {window:?} is not in its frame {:?}", [left, top, right, bottom]);
        }
    };
    lie_right("at first");
    let before = boxes()[0].0.top;
    turn_wheel(&app, app.page());
    assert!(boxes()[0].0.top < before, "the page has moved");
    lie_right("after the wheel");
    send(app.page(), WM_VSCROLL, SB_BOTTOM.0 as usize, 0);
    app.settle();
    lie_right("at the end");
}

/// Left, top, right and bottom on the screen.
fn corners(part: &Json) -> [i32; 4] {
    [0, 1, 2, 3].map(|n| part["place"][n].as_i64().expect("a number") as i32)
}

/// With it the slider goes on while the pointer is outside of the window.
#[test]
fn a_button_that_is_held_keeps_the_pointer() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Power");
    let holds_it = || {
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        // SAFETY: the structure knows its size and lives here.
        unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(app.hidden, None), &mut info) }.expect("the thread");
        info.hwndCapture
    };
    let [left, top, right, bottom] = app.slider("Sleep after").corners();
    let (x, y) = ((left + right) / 2, (top + bottom) / 2);
    assert!(holds_it().is_invalid());
    app.down(app.page(), x, y);
    assert_eq!(holds_it(), app.page());
    app.up(app.page(), x, y);
    assert!(holds_it().is_invalid());
}

#[test]
fn the_text_behind_the_question_mark_goes_along_with_the_page() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Performance");
    low(&app);
    let mark = app.button("About Sensitivity stages");
    app.press(VK_TAB, &[]); // from now on by keyboard
    app.pretend(Pretend::Focus(mark.told()["key"].as_i64().expect("a number") as i32));
    let text = || windows_of(app.id(), "MyelinMouseExplanation").into_iter().find(|&w| is_visible(w));
    let window = until("the text", text);
    let away = || place(window).top - corners(&mark.told())[3];
    let (first, top) = (away(), place(window).top);
    // One line, so that the mark stays in sight.
    send(app.page(), WM_VSCROLL, SB_LINEDOWN.0 as usize, 0);
    app.settle();
    assert_eq!(text(), Some(window));
    assert!(place(window).top < top, "it has moved");
    assert_eq!(away(), first, "as far below the mark as before");
}

#[test]
fn title_and_scroll_bars_are_as_dark_as_the_theme() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &["--controls"]);
    app.press(VK_F1, &[]);
    let features = until("Features", || app.features());
    let is_dark = |color: u32| [16, 8, 0].iter().all(|part| color >> part & 0xFF < 0x60);
    for (theme, dark) in [(Pretend::Light, false), (Pretend::Dark, true)] {
        app.pretend(theme);
        for (window, bar) in [(app.window, app.page()), (features, features)] {
            is_seen(|| {
                let title = Picture::of(window, true);
                right_so(is_dark(title.at(title.width / 2, 12)) == dark, || format!("the title in {theme:?}"))?;
                let whole = Picture::of(bar, true);
                // Below the thumb and above the arrow.
                let bar = whole.at(whole.width - 14, whole.height - 60);
                right_so(is_dark(bar) == dark, || format!("the scroll bar in {theme:?}"))
            });
        }
    }
}

#[test]
fn the_windows_have_the_icon_of_the_program() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    app.press(VK_F1, &[]);
    for window in [app.window, until("Features", || app.features())] {
        // SAFETY: only numbers are passed.
        assert_ne!(unsafe { GetClassLongPtrW(window, GCLP_HICON) }, 0);
    }
}

#[test]
fn every_screen_has_a_sign_of_its_own_in_the_list() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Overview");
    let signs = |but: &str| {
        let picture = Picture::of(app.window, false);
        let rows = app.list("Screens").choices();
        let sign = |name: &String| {
            let [left, top, _, bottom] = app.list("Screens").choice(name).corners();
            (name.clone(), dots(&picture, [left + 10, top + 4, left + 30, bottom - 4]))
        };
        rows.iter().filter(|name| *name != but).map(sign).collect::<Vec<_>>()
    };
    // The chosen one has other colors.
    for chosen in ["Overview", "Device"] {
        app.go_to(chosen);
        let signs = signs(chosen);
        assert_eq!(signs.len(), 5);
        for (n, (one, of_one)) in signs.iter().enumerate() {
            assert!(count(of_one, of_one[0]) < of_one.len() - 20, "{one} has a sign");
            for (other, of_other) in &signs[n + 1..] {
                assert_ne!(of_one, of_other, "{one} and {other}");
            }
        }
    }
}

/// Seen side by side with one that can be used.
#[test]
fn what_is_grey_looks_grey() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &["--controls"]);
    let ground = color(&app, "bar");
    let stands_out = |name: &str| {
        let place = app.button(name).corners();
        let dots = dots(&Picture::of(app.page(), false), place);
        dots.iter().map(|dot| contrast(*dot, ground)).fold(0.0, f64::max)
    };
    is_seen(|| {
        let (usable, grey) = (stands_out("Press"), stands_out("Grey"));
        right_so(usable > 7.0 && grey > 1.6 && grey < 3.0, || {
            format!("the words stand out by {usable:.1} and {grey:.1}")
        })
    });
}

/// A solid line and a dashed one of the same length are told apart by how much of it is there.
#[test]
fn a_control_that_was_given_another_job_has_a_dashed_outline() {
    hidden();
    let home = Home::new();
    let app = App::on_outside(&home, "Buttons", "hold 02/8C:05 01010500000000");
    let [ground, usual, changed] = ["bar", "frame", "text"].map(|name| color(&app, name));
    let look = || {
        let raw = app.asks("parts");
        let all = raw.as_array().expect("parts");
        let label =
            all.iter().find(|part| part["name"].as_str().is_some_and(|n| n.starts_with("Thumb button, front:")));
        let id = label.expect("its label")["id"].as_str().expect("an id").to_owned();
        // Its part of the drawing has the same name with a higher number.
        let (name, number) = id.split_once('.').expect("a number");
        let its = format!("{name}.{}", number.parse::<u32>().expect("a number") + 0x2000);
        let part = all.iter().find(|part| part["id"] == its.as_str()).expect("its part of the drawing");
        let ([left, top, right, bottom], corner) = (corners(part), place(app.page()));
        let area = [left - corner.left, top - corner.top, right - corner.left, bottom - corner.top];
        dots(&Picture::of(app.page(), false), area)
    };
    let before = look();
    app.steer("hold 02/8C:05 00000000000000");
    app.press(VK_F5, &[]);
    until_so("it is read", || {
        app.list("Controls of the mouse").choices().iter().any(|c| c.ends_with("front: Nothing"))
    });
    is_seen(|| right_so(look() != before, || "it looks as before".into()));
    let after = look();
    let green = |color: u32| f64::from(color >> 8 & 0xFF);
    let line = |dots: &[u32], of: u32| -> f64 {
        let other = before.iter().zip(&after).map(|(one, other)| one != other);
        let its = dots.iter().zip(other).filter(|(_, other)| *other);
        its.map(|(dot, _)| (green(*dot) - green(ground)) / (green(of) - green(ground))).sum()
    };
    let (solid, dashed) = (line(&before, usual), line(&after, changed));
    assert!(solid > 20.0 && (0.3..0.75).contains(&(dashed / solid)), "{dashed:.0} of {solid:.0}");
}

#[test]
fn the_hue_slider_shows_every_hue_in_its_place() {
    hidden();
    let home = Home::new();
    let app = App::on_outside(&home, "Lighting", "hold 0F/82 01000001FF3B30000000");
    let [left, top, end, bottom] = app.slider("Hue").corners();
    is_seen(|| {
        let line = dots(&Picture::of(app.page(), false), [left, (top + bottom) / 2, end, (top + bottom) / 2 + 1]);
        let far = |dot: u32, wanted: [i32; 3]| -> i32 {
            [16, 8, 0].iter().zip(wanted).map(|(part, is)| ((dot >> part & 0xFF) as i32 - is).abs()).sum()
        };
        for (wanted, place) in
            [([255, 255, 0], 17), ([0, 255, 0], 33), ([0, 255, 255], 50), ([0, 0, 255], 67), ([255, 0, 255], 83)]
        {
            let (at, dot) = line.iter().enumerate().min_by_key(|(_, dot)| far(**dot, wanted)).expect("a dot");
            let at = at * 100 / line.len();
            right_so(far(*dot, wanted) < 40 && at.abs_diff(place) <= 3, || {
                format!("{wanted:?} not at {place} %: {at} %")
            })?;
        }
        Ok(())
    });
}

#[test]
fn the_chosen_color_has_a_tick() {
    hidden();
    let home = Home::new();
    let app = App::on_outside(&home, "Lighting", "hold 0F/82 01000001FF3B30000000");
    assert_eq!(app.group("Color").chosen().as_deref(), Some("Red"));
    let picture = || Picture::of(app.page(), false);
    let inside = |name: &str| {
        let [left, top, right, bottom] = app.group("Color").choice(name).corners();
        dots(&picture(), [left + 2, top + 2, right - 2, bottom - 2])
    };
    let is_plain = |name: &str| {
        let dots = inside(name);
        dots.iter().all(|dot| *dot == dots[0])
    };
    let only = |chosen: &str| {
        let ticked: Vec<&str> = ["Red", "White", "Blue"].into_iter().filter(|name| !is_plain(name)).collect();
        right_so(ticked == [chosen], || format!("{ticked:?} have a tick, not {chosen}"))
    };
    is_seen(|| only("Red"));
    app.group("Color").choose("White");
    app.message("Wheel light set to Static, #FFFFFF");
    app.pretend(Pretend::Pointer(true, 1, 1));
    is_seen(|| only("White"));
}

#[test]
fn the_drawn_battery_is_as_full_as_the_number_beside_it() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Power");
    let size = app.asks("tables")["sizes"]["controls"]["large_battery"].clone();
    let muted = color(&app, "muted");
    let fill = || {
        let raw = app.asks("parts");
        let corner = place(app.page());
        let its = |part: &&Json| {
            let [left, top, right, bottom] = corners(part);
            part["window"] == "page" && size == serde_json::json!([right - left, bottom - top])
        };
        let found = raw.as_array().into_iter().flatten().find(its).expect("the drawing");
        let [left, top, right, bottom] = corners(found);
        let middle = (top + bottom) / 2 - corner.top;
        let line = dots(&Picture::of(app.page(), false), [left - corner.left, middle, right - corner.left, middle + 1]);
        count(&line, muted) * 100 / line.len()
    };
    for (percent, raw) in [(41, None), (90, Some(230)), (10, Some(26))] {
        if let Some(raw) = raw {
            app.steer(&format!("battery {raw} {raw}"));
            app.press(VK_F5, &[]);
        }
        until_so("it is read", || app.says(&format!("{percent}%")));
        is_seen(|| {
            let is = fill();
            right_so(is.abs_diff(percent) <= 6, || format!("{is} % are filled at {percent} %"))
        });
    }
}

/// Windows tells of devices only when one comes or goes; one that came while the computer slept is there already.
#[test]
fn after_the_computer_slept_the_mouse_is_looked_for_at_once() {
    hidden();
    let home = Home::new();
    let app = App::of(start_with(&home, &["--quiet"], "unplugged"));
    until_so("it was looked for", || app.state()["connection"] == "no mouse");
    app.steer("receiver");
    send(app.hidden, WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC as usize, 0);
    until_so("the mouse", || app.state()["connection"] == "ready");
}

/// How far two colors are apart, as the guidelines for accessible pages measure it.
fn contrast(one: u32, other: u32) -> f64 {
    let light = |color: u32| -> f64 {
        [(16, 0.2126), (8, 0.7152), (0, 0.0722)]
            .iter()
            .map(|(part, share)| {
                let part = f64::from(color >> part & 0xFF) / 255.0;
                share * if part <= 0.040_45 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
            })
            .sum()
    };
    let (one, other) = (light(one), light(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// The colors are right by the numbers, but of a sign with thin lines not all of it arrives on the screen.
#[test]
fn every_small_sign_can_be_seen_in_every_theme() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &["--controls"]);
    app.check("Wake on lift").click();
    for theme in [Pretend::Light, Pretend::Contrast, Pretend::Dark] {
        app.pretend(theme);
        let [left, top, _, bottom] = app.check("Wake on lift").corners();
        let tick = [left, top + 4, left + 16, bottom - 4];
        for (what, [left, top, end, bottom], wide) in [
            ("the arrow of a link", app.link("Lighting").corners(), 10),
            ("the arrow of a list to choose from", app.drop_down("Other keys").corners(), 20),
            ("the tick in a box", tick, 14),
            ("the arrow that opens more", app.button("Show more").corners(), 24),
        ] {
            is_seen(|| {
                let area = [end.max(left + wide) - wide, top + 3, end - 2, bottom - 3];
                let sign = dots(&Picture::of(app.page(), false), area);
                let most = sign.iter().map(|dot| contrast(*dot, sign[0])).fold(0.0, f64::max);
                right_so(most >= 3.0, || format!("{what} in {theme:?} stands out by only {most:.1} to 1"))
            });
        }
    }
}

#[test]
fn the_wheel_turns_features_too() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    app.press(VK_F1, &[]);
    let features = until("Features", || app.features());
    turn_wheel(&app, features);
    assert!(scrolled(features) > 0);
}

/// At once and not only at the end, which the program does not hear of when the computer loses its power.
#[test]
fn the_place_of_the_window_is_kept_soon_after_it_was_moved() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    // SAFETY: only numbers are passed.
    unsafe { SetWindowPos(app.window, None, 137, 61, 0, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE) }
        .expect("another place");
    until_so("it is written down", || {
        let kept = std::fs::read_to_string(home.settings()).unwrap_or_default();
        kept.contains("137") && kept.contains("61")
    });
}

/// Of a window that reaches out of the screen.
#[test]
fn a_tip_is_whole_on_the_screen() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    // SAFETY: only a number is passed.
    let right = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let wide = place(app.window).right - place(app.window).left;
    // SAFETY: only numbers are passed.
    unsafe { SetWindowPos(app.window, None, right - wide + 45, 0, 0, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE) }
        .expect("another place");
    app.settle();
    let button = app.button("Features");
    button.point_at();
    // The pointer rests.
    let [left, top, end, bottom] = button.corners();
    const WM_MOUSEHOVER: u32 = 0x02A1;
    post(app.window, WM_MOUSEHOVER, 0, at((left + end) / 2, (top + bottom) / 2));
    let tip = until("the tip", || app.tip());
    until_so("it is whole on the screen", || place(tip).right <= right && place(tip).left > right - 200);
}

/// How many of these dots are in this color of the dark theme.
fn in_color(app: &App, area: [i32; 4], name: &str) -> usize {
    count(&dots(&Picture::of(app.page(), false), area), color(app, name))
}

#[test]
fn what_is_chosen_is_marked_by_more_than_its_ground() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &["--controls"]);
    // A strip at the edge, or a dot in the circle, for whoever does not tell the grounds apart.
    let [left, _, right, bottom] = app.group("Report rate").choice_beginning("1000").corners();
    is_seen(|| {
        let strip = in_color(&app, [left + 4, bottom - 2, right - 4, bottom], "chosen_accent") as i32;
        right_so(strip == 2 * (right - left - 8), || format!("{strip} dots of the strip below a choice"))
    });
    let [left, _, _, bottom] = app.group("Report rate").choice_beginning("125").corners();
    assert_eq!(in_color(&app, [left + 4, bottom - 2, left + 40, bottom], "chosen_accent"), 0);
    let circle = |name: &str| {
        let [left, top, _, bottom] = app.group("Media").choice(name).corners();
        let middle = (top + bottom) / 2;
        in_color(&app, [left + 5, middle - 3, left + 11, middle + 3], "accent")
    };
    is_seen(|| right_so(circle("Play / pause") > 16 && circle("Volume up") == 0, || "the dot of a choice".into()));

    let [left, top, _, bottom] = app.list("Screens").choice("Overview").corners();
    let strip = dots(&Picture::of(app.window, false), [left, top + 2, left + 3, bottom - 2]);
    assert_eq!(count(&strip, color(&app, "chosen_accent")), strip.len(), "the strip of a row");
}

#[test]
fn a_slider_shows_how_far_it_is_and_that_it_has_the_keyboard() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Power");
    let slider = app.slider("Sleep after");
    let [left, top, right, bottom] = slider.corners();
    let middle = (top + bottom) / 2;
    let line = |from: i32, to: i32| in_color(&app, [from, middle, to, middle + 1], "accent");
    // At 5 of 1 to 15 minutes.
    is_seen(|| right_so(line(left + 10, left + 60) == 50, || "the part that is reached".into()));
    assert_eq!(line(right - 60, right - 10), 0);
    let around = || in_color(&app, [left, top, right, middle - 9], "accent");
    let knob = around();
    slider.focus();
    is_seen(|| right_so(around() > knob + 8, || "the frame around the knob".into()));
}

#[test]
fn a_failure_looks_like_one() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Power");
    let danger = color(&app, "danger");
    let seen = || {
        let picture = Picture::of(app.window, false);
        count(&dots(&picture, [0, 0, picture.width, picture.height]), danger)
    };
    app.pretend(Pretend::Confirmed);
    assert_eq!(seen(), 0);
    app.pretend(Pretend::Failed);
    is_seen(|| right_so(seen() > 60, || "its edge and its sign".into()));
}

#[test]
fn the_line_from_the_chosen_control_to_its_name_is_green() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Buttons");
    // From the edge of the names to the drawing, at the height of this name.
    let green = |name: &str| {
        let [_, top, end, bottom] = app.list("Controls of the mouse").choice_beginning(name).corners();
        let area = dots(&Picture::of(app.page(), false), [end + 5, top, end + 12, bottom]);
        area.iter().filter(|dot| (**dot >> 8 & 0xFF) > (**dot >> 16 & 0xFF) + 0x30).count()
    };
    let (one, other) = ("Thumb button, front: ", "HyperShift button: ");
    app.list("Controls of the mouse").choice_beginning(one).click();
    is_seen(|| right_so(green(one) > 4 && green(other) == 0, || format!("{} and {}", green(one), green(other))));
    app.list("Controls of the mouse").choice_beginning(other).click();
    is_seen(|| right_so(green(one) == 0 && green(other) > 4, || format!("{} and {}", green(one), green(other))));
}

/// Windows' menu takes the keys, and the program never hears that the arrow came up: the value is written then.
#[test]
fn a_key_that_is_held_is_let_go_when_a_menu_opens() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Power");
    app.slider("Sleep after").focus();
    let written = app.writes(|| app.press_in(app.page(), VK_RIGHT, &[], true));
    assert!(written.is_empty(), "while it is held: {written:?}");
    send(app.window, WM_INITMENU, 0, 0);
    app.until_mouse_holds("07/83", "014A");
}
