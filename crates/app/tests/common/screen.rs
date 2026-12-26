//! What holds for every screen, whatever is on it.

use std::collections::BTreeSet;

use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_TAB;

use super::reader::{name, Reader};
use super::*;

/// The screen that is open can be read, told apart and reached: with a screen reader, by name and with the keyboard.
#[track_caller]
pub fn stands(app: &App) {
    as_a_reader_has_it(app);
    has_one_of_each_name(app);
    can_be_walked_round(app);
}

/// What the program tells a test of the window is what it tells a screen reader.
#[track_caller]
pub fn as_a_reader_has_it(app: &App) {
    let reader = Reader::new();
    // The program names Windows' own fields only once a reader has asked, so the first look may come too early.
    reader.all(app.window);
    app.settle();
    let mut left = app.parts();
    assert!(left.len() > 10, "only {} parts", left.len());
    for part in reader.all(app.window) {
        // SAFETY: calls of counted interfaces.
        unsafe {
            let said = name(&part);
            let role = part.CurrentControlType().expect("a role").0;
            // One of Windows' own fields has the number of its window, and an id that Windows gave.
            let window = part.CurrentNativeWindowHandle().map_or(0, |window| window.0 as u64);
            let id = part.CurrentAutomationId().expect("an id").to_string();
            let is_it = |told: &Json| match told["field"].as_u64() {
                Some(field) => field == window,
                None => told["id"] == id.as_str(),
            };
            let Some(at) = left.iter().position(is_it) else { continue };
            let told = left.remove(at);
            let same = |what: &str, here: Json| assert_eq!(told[what], here, "{what} of {said:?} ({id})");
            same("name", said.as_str().into());
            same("type", role.into());
            same("enabled", part.CurrentIsEnabled().expect("a state").as_bool().into());
            let words = reader.pattern::<IUIAutomationValuePattern>(&part, UIA_ValuePatternId);
            let words = words.map(|words| words.CurrentValue().expect("words").to_string());
            same("value", words.into());
            // The rest of a field of Windows is Windows' own.
            if !told["field"].is_null() {
                continue;
            }
            same("keyboard", part.CurrentHasKeyboardFocus().expect("the keyboard").as_bool().into());
            same("in_sight", (!part.CurrentIsOffscreen().expect("in sight").as_bool()).into());
            let r = part.CurrentBoundingRectangle().expect("its place");
            same("place", serde_json::json!([r.left, r.top, r.right, r.bottom]));
            let help = part.CurrentHelpText().expect("help").to_string();
            same("help", Some(help).filter(|help| !help.is_empty()).into());
            let range = reader.pattern::<IUIAutomationRangeValuePattern>(&part, UIA_RangeValuePatternId);
            same(
                "number",
                range.map_or(Json::Null, |range| {
                    serde_json::json!({
                        "at": range.CurrentValue().expect("a number"),
                        "low": range.CurrentMinimum().expect("a number"),
                        "high": range.CurrentMaximum().expect("a number"),
                        "step": range.CurrentSmallChange().expect("a number"),
                        "large": range.CurrentLargeChange().expect("a number"),
                    })
                }),
            );
            let ticked = reader.pattern::<IUIAutomationTogglePattern>(&part, UIA_TogglePatternId);
            same("ticked", ticked.map(|tick| tick.CurrentToggleState() == Ok(ToggleState_On)).into());
            let member = reader.pattern::<IUIAutomationSelectionItemPattern>(&part, UIA_SelectionItemPatternId);
            same("chosen", member.map(|item| item.CurrentIsSelected().expect("chosen or not").as_bool()).into());
            let opens = reader.pattern::<IUIAutomationExpandCollapsePattern>(&part, UIA_ExpandCollapsePatternId);
            let is_open = |opens: IUIAutomationExpandCollapsePattern| {
                opens.CurrentExpandCollapseState() == Ok(ExpandCollapseState_Expanded)
            };
            same("open", opens.map(is_open).into());
        }
    }
    assert!(left.is_empty(), "a screen reader does not find {left:#?}");
}

/// No two things that can be used have one role and one name, so whoever hears them can tell them apart.
/// The rows of the exchanges are left out: two of the same second are rightly called the same.
#[track_caller]
pub fn has_one_of_each_name(app: &App) {
    let mut names = BTreeSet::new();
    let parts = app.parts();
    let of_the_exchanges = |row: &Json| {
        parts.iter().any(|list| list["role"] == "list" && list["name"] == "Exchanges" && list["id"] == row["parent"])
    };
    for part in &parts {
        if part["role"] == "row" && of_the_exchanges(part) {
            continue;
        }
        if ["words", "heading", "picture", "note", "status"].iter().any(|role| part["role"] == *role) {
            continue;
        }
        // A choice is heard with the name of its group, and the button of a message after the message.
        let within = part["parent"].to_string();
        let said = format!("{} {} in {within}", part["role"], part["name"]);
        assert!(part["name"].as_str().is_some_and(|name| !name.is_empty()), "no name: {part:#}");
        assert!(names.insert(said.clone()), "there are two: {said}");
    }
}

/// `Tab` comes to every stop once and then begins again.
#[track_caller]
pub fn can_be_walked_round(app: &App) {
    let id = |part: &Json| format!("{} {} ({})", part["role"], part["name"], part["id"]);
    let stops: BTreeSet<String> = app.parts().iter().filter(|part| part["stop"] == true).map(id).collect();
    let mut seen = BTreeSet::new();
    for _ in 0..stops.len() {
        app.press(VK_TAB, &[]);
        let parts = app.parts();
        let here = parts.iter().find(|part| part["keyboard"] == true).map(id);
        let here = here.unwrap_or_else(|| panic!("the keyboard is nowhere after {seen:?}"));
        assert!(seen.insert(here.clone()), "Tab comes to {here} again before it was everywhere: {seen:#?}");
    }
    assert_eq!(seen, stops);
}

// --- Where things stand

/// Left, top, width and height in the inside of the window.
#[track_caller]
pub fn place(app: &App, role: &str, name: &str) -> [i32; 4] {
    let corner = inside(app.window);
    let told = app.part(role, name).told();
    let [left, top, right, bottom] = [0, 1, 2, 3].map(|i| told["place"][i].as_i64().expect("a place") as i32);
    [left - corner.left, top - corner.top, right - left, bottom - top]
}

/// What is wrong with the page at this scale: a part that reaches out of it, one that lies over another, a text that is
/// cut. Empty when nothing is.
#[track_caller]
pub fn faults(app: &App, dpi: i64) -> Vec<String> {
    let px = |units: i64| (units * dpi + 48) / 96;
    // Room is kept for a scroll bar, which lies outside the page's own inside once it is there.
    let edge = i64::from(inside(app.window).right) - px(17 + 7) + 1;
    let parts: Vec<Json> = app.parts().into_iter().filter(|part| part["window"] == "page").collect();
    faults_among(&parts, (i64::from(inside(app.page()).left) + px(15), edge), dpi)
}

/// The same for these parts, which have to stay between these two edges.
pub fn faults_among(parts: &[Json], (first, last): (i64, i64), dpi: i64) -> Vec<String> {
    let px = |units: i64| (units * dpi + 48) / 96;
    // A letter of the font is six tenths of its size wide.
    let letter = (px(13) * 6 + 5) / 10;
    let number = |part: &Json, i: usize| part["place"][i].as_i64().expect("a place");
    // These hold others.
    let holds = |part: &&Json| ["group", "list", "note"].iter().any(|role| part["role"] == *role);
    let alone: Vec<&Json> = parts.iter().filter(|part| !holds(part)).collect();
    let mut found = Vec::new();
    for (n, part) in alone.iter().enumerate() {
        let name = part["name"].as_str().unwrap_or_default();
        let [left, top, right, bottom] = [0, 1, 2, 3].map(|i| number(part, i));
        // The slider's knob stands out by 5.
        if left < first || right > last {
            found.push(format!("outside: {name}"));
        }
        let long = name.chars().count() as i64 * letter;
        if part["role"] == "words" && bottom - top < px(2 * 18) && !name.contains(": ") && right - left < long {
            found.push(format!("cut: {name}"));
        }
        for other in &alone[n + 1..] {
            let [l, t, r, b] = [0, 1, 2, 3].map(|i| number(other, i));
            // Joined buttons share an edge.
            if left.max(l) + px(1) < right.min(r) && top.max(t) + px(1) < bottom.min(b) {
                found.push(format!("over each other: {name} and {}", other["name"]));
            }
        }
    }
    found
}
