//! The program as a screen reader has it: read, used and heard through UI Automation, from another process.

mod common;

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use common::picture::Picture;
use common::reader::{name, role, Heard, Reader};
use common::{hidden, hidden_alone, inside, place, title, until, until_so, App, Connection, Home, Pretend};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const LOST: &str =
    "The mouse stopped answering. Checking again every 2 seconds; the values below are the last ones read.";

/// Waits until all of these were told, in whatever order.
fn hear(heard: &Receiver<Heard>, wanted: &[Heard]) {
    let mut told = Vec::new();
    while !wanted.iter().all(|one| told.contains(one)) {
        match heard.recv_timeout(Duration::from_secs(5)) {
            Ok(one) => told.push(one),
            Err(_) => panic!("never told of all of {wanted:?}, only of {told:?}"),
        }
    }
}

#[test]
fn every_part_has_a_name_and_a_role() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let reader = Reader::new();
    assert_eq!(name(&reader.window(app.window)), title(app.window));
    let parts: Vec<(UIA_CONTROLTYPE_ID, String)> = reader.all(app.window).iter().map(|e| (role(e), name(e))).collect();
    let wanted = [
        (UIA_TextControlTypeId, "Basilisk V3 X HyperSpeed"),
        (UIA_TextControlTypeId, "USB receiver"),
        (UIA_TextControlTypeId, "Battery 41%"),
        (UIA_ButtonControlTypeId, "Refresh"),
        (UIA_ButtonControlTypeId, "Features"),
        (UIA_ButtonControlTypeId, "Menu"),
        (UIA_ListControlTypeId, "Screens"),
        (UIA_ListItemControlTypeId, "Overview"),
        (UIA_ListItemControlTypeId, "Device"),
        (UIA_ImageControlTypeId, "Basilisk V3 X HyperSpeed"),
        (UIA_SliderControlTypeId, "Sensitivity"),
        (UIA_EditControlTypeId, "Sensitivity in DPI"),
        (UIA_ButtonControlTypeId, "Remap Scroll up"),
    ];
    for (kind, text) in wanted {
        let times = parts.iter().filter(|(k, t)| *k == kind && t == text).count();
        assert_eq!(times, 1, "{text} ({}) stands there once in {parts:#?}", kind.0);
    }
    // Of the title bar Windows says no name.
    for (kind, text) in &parts {
        assert!(!text.is_empty() || *kind == UIA_TitleBarControlTypeId, "a part without a name: {parts:#?}");
    }
}

/// It would connect to the programs of all later tests, and the keyboard would move there when a reader uses something.
#[test]
fn a_reader_that_is_gone_hears_of_nothing() {
    hidden_alone();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let reader = Reader::new();
    let heard = reader.listen_to_keyboard(app.window);
    drop(reader);
    // Nobody is left who could tell something.
    let end = loop {
        if let Err(end) = heard.recv_timeout(Duration::from_secs(5)) {
            break end;
        }
    };
    assert_eq!(end, RecvTimeoutError::Disconnected);
}

#[test]
fn the_slider_can_be_read_moved_and_heard() {
    hidden_alone();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let reader = Reader::new();
    let find = || reader.find(app.window, UIA_SliderControlTypeId, "Sensitivity").expect("the slider");
    let slider = find();
    let range: IUIAutomationRangeValuePattern = reader.pattern(&slider, UIA_RangeValuePatternId).expect("a number");
    let value: IUIAutomationValuePattern = reader.pattern(&slider, UIA_ValuePatternId).expect("its words");
    // SAFETY: calls of counted interfaces.
    unsafe {
        assert_eq!(range.CurrentValue(), Ok(1600.0));
        assert_eq!((range.CurrentMinimum(), range.CurrentMaximum()), (Ok(100.0), Ok(18000.0)));
        assert_eq!((range.CurrentSmallChange(), range.CurrentLargeChange()), (Ok(50.0), Ok(150.0)));
        assert_eq!(value.CurrentValue().expect("words"), "1600 DPI");
        assert!(slider.CurrentIsEnabled().expect("enabled").as_bool());
        let heard = reader.listen_to_keyboard(app.window);
        range.SetValue(812.0).expect("moved");
        hear(&heard, &[Heard::Value("Sensitivity".into(), 800.0), Heard::Said("Stage 3 set to 800 DPI".into(), false)]);
        assert_eq!(value.CurrentValue().expect("words"), "800 DPI");

        slider.SetFocus().expect("the keyboard");
        hear(&heard, &[Heard::Focus("Sensitivity".into())]);
        assert!(slider.CurrentHasKeyboardFocus().expect("it has it").as_bool());
        app.press(VK_RIGHT, &[]);
        hear(&heard, &[Heard::Value("Sensitivity".into(), 850.0)]);

        app.pretend(Pretend::Failed);
        let words =
            "Couldn't change the sleep timer. The mouse stopped answering; it may be asleep. Move it, then try again.";
        hear(&heard, &[Heard::Said(words.into(), true)]);

        // The mouse stops answering: the last values stay to be read.
        app.pretend(Pretend::Connection(Connection::Lost));
        hear(&heard, &[Heard::Said(LOST.into(), false)]);
        assert!(!find().CurrentIsEnabled().expect("grey").as_bool());
        let range: IUIAutomationRangeValuePattern = reader.pattern(&find(), UIA_RangeValuePatternId).expect("a number");
        assert!(range.SetValue(500.0).is_err(), "a grey one cannot be moved");
    }
}

#[test]
fn the_field_is_named_and_what_is_typed_is_taken() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let reader = Reader::new();
    let field = reader.find(app.window, UIA_EditControlTypeId, "Sensitivity in DPI").expect("the field");
    let value: IUIAutomationValuePattern = reader.pattern(&field, UIA_ValuePatternId).expect("its text");
    // SAFETY: calls of counted interfaces.
    unsafe {
        assert_eq!(value.CurrentValue().expect("text"), "1600");
        // On this desktop Windows brings no window to the front, and so gives its own field no keyboard when a reader
        // asks.
        let its = HWND(field.CurrentNativeWindowHandle().expect("a window of Windows").0);
        app.click(its, 5, 5);
        assert_eq!(app.focus(), Some(its), "the field has the keyboard");
        // Typed and given up, then typed and taken.
        value.SetValue(&"777".into()).expect("typed");
        app.press(VK_ESCAPE, &[]);
        assert_eq!(value.CurrentValue().expect("text"), "1600", "Esc brings back what holds");
        value.SetValue(&"3210".into()).expect("typed");
        app.press(VK_RETURN, &[]);
        until_so("taken", || value.CurrentValue().is_ok_and(|text| text == "3200"));
        // What is no number changes nothing.
        value.SetValue(&"much".into()).expect("typed");
        app.press(VK_TAB, &[]);
        until_so("given back", || value.CurrentValue().is_ok_and(|text| text == "3200"));
        // The keys of the program go on working in it.
        app.click(its, 5, 5);
        app.press(VK_F1, &[]);
        until("Features from inside a field", || app.features());
    }
}

#[test]
fn the_list_and_the_buttons_can_be_used() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let reader = Reader::new();
    let find = |kind, name: &str| reader.find(app.window, kind, name);
    // SAFETY: calls of counted interfaces.
    unsafe {
        let list = find(UIA_ListControlTypeId, "Screens").expect("the list");
        let chosen = || {
            let pattern: IUIAutomationSelectionPattern =
                reader.pattern(&list, UIA_SelectionPatternId).expect("what is chosen");
            let all = pattern.GetCurrentSelection().expect("one");
            assert_eq!(all.Length(), Ok(1));
            name(&all.GetElement(0).expect("one"))
        };
        assert_eq!(chosen(), "Overview");
        let power = find(UIA_ListItemControlTypeId, "Power").expect("a row");
        let item: IUIAutomationSelectionItemPattern =
            reader.pattern(&power, UIA_SelectionItemPatternId).expect("to be chosen");
        item.Select().expect("chosen");
        assert_eq!(chosen(), "Power");
        assert!(find(UIA_SliderControlTypeId, "Sensitivity").is_none(), "another page is there");

        let press = |name: &str| {
            let button = find(UIA_ButtonControlTypeId, name).expect("the button");
            let invoke: IUIAutomationInvokePattern =
                reader.pattern(&button, UIA_InvokePatternId).expect("to be pressed");
            invoke.Invoke().expect("pressed");
        };
        press("Features");
        let features = until("Features", || app.features());
        let rows = reader.all(features);
        assert!(
            rows.iter().any(|e| name(e) == "F1: Opens and closes this list. Esc closes it too."),
            "its rows are read"
        );
        let texts: Vec<String> = rows.iter().filter(|e| role(e) == UIA_TextControlTypeId).map(name).collect();
        let at = |text: &str| texts.iter().position(|t| t == text).unwrap_or_else(|| panic!("{text} in {texts:#?}"));
        assert!(at("Device") < at("About") && at("About") < at("Keys"), "the sections in their order");
        assert!(texts.last().is_some_and(|last| last.starts_with("F1: ")), "F1 is the last row: {texts:#?}");
        assert!(rows.iter().any(|e| name(e) == "Trademarks: Not affiliated with Razer."));
        press("Menu");
        until("the menu", || app.menu());
    }
}

#[test]
fn every_part_tells_where_it_stands() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let reader = Reader::new();
    let r = place(app.window);
    for kind in [UIA_SliderControlTypeId, UIA_ImageControlTypeId, UIA_ListControlTypeId] {
        let part = reader.all(app.window).into_iter().find(|e| role(e) == kind).expect("a part");
        // SAFETY: calls of counted interfaces.
        unsafe {
            let its = part.CurrentBoundingRectangle().expect("its place");
            assert!(
                its.left >= r.left && its.right <= r.right && its.top >= r.top && its.bottom <= r.bottom,
                "{its:?}"
            );
        }
    }
}

/// The whole way round with Tab: where the keyboard is, is told, and can be seen.
#[test]
fn tab_goes_everywhere_and_shows_where_it_is() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    app.pretend(Pretend::Failed);
    let reader = Reader::new();
    let parts = reader.all(app.window);
    let r = inside(app.window);
    // SAFETY: calls of counted interfaces.
    let has = |part: &&IUIAutomationElement| unsafe { part.CurrentHasKeyboardFocus() }.is_ok_and(|has| has.as_bool());
    let here = || match app.focus() {
        // On this desktop Windows tells of no field of its own that it has the keyboard.
        Some(window) if window != app.window && window != app.page() => {
            parts.iter().find(|p| role(p) == UIA_EditControlTypeId)
        }
        _ => parts.iter().find(has),
    };
    let mut way: Vec<(String, RECT, Picture)> = Vec::new();
    for _ in 0..30 {
        app.press(VK_TAB, &[]);
        let part = here().expect("the keyboard is somewhere");
        if way.iter().any(|(text, ..)| *text == name(part)) {
            break;
        }
        // SAFETY: a call of a counted interface.
        let mut its = unsafe { part.CurrentBoundingRectangle() }.expect("its place");
        if role(part) == UIA_EditControlTypeId {
            // The upper edge of the frame, which lies around the field of Windows. In that itself the caret blinks: it
            // would pass for the frame, and be missing in every other picture.
            let field = app.parts().into_iter().find(|p| p["role"] == "field" && p["name"] == name(part));
            let field = field.expect("the field");
            let at = |i: usize| field["place"][i].as_i64().expect("a number") as i32;
            its = RECT { left: at(0), top: at(1), right: at(2), bottom: at(1) };
        }
        let its = RECT {
            left: its.left - r.left - 3,
            top: its.top - r.top - 3,
            right: its.right - r.left + 3,
            bottom: its.bottom - r.top + 3,
        };
        way.push((name(part), its, Picture::of(app.window, false)));
    }
    let names: Vec<&str> = way.iter().map(|(text, ..)| text.as_str()).collect();
    let i = names.iter().position(|n| *n == "Refresh").expect("the first one");
    let from_the_bar: Vec<&str> = names[i..].iter().chain(&names[..i]).copied().collect();
    let wanted = [
        "Refresh",
        "Features",
        "Menu",
        "Overview",
        "Try again",
        "Close",
        "Sensitivity",
        "Sensitivity in DPI",
        "Remap Scroll up",
    ];
    assert_eq!(from_the_bar, wanted);
    for (i, (text, its, with)) in way.iter().enumerate() {
        let (.., without) = &way[(i + 1) % way.len()];
        assert!(!with.same_in(without, *its), "{text} looks the same with and without the keyboard");
        with.keep(&format!("focus-{i}"));
    }
    // And back again.
    let last = name(here().expect("somewhere"));
    app.press(VK_TAB, &[]);
    app.press(VK_TAB, &[VK_SHIFT]);
    assert_eq!(name(here().expect("somewhere")), last);
}
