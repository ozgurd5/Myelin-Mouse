//! Every control in the running program, on the page that has them all: used with the pointer, with the keyboard and by
//! a screen reader.

mod common;

use std::io::{BufRead as _, BufReader, Write as _};
use std::ops::Deref;
use std::thread;
use std::time::{Duration, Instant};

use common::menu::Menu;
use common::parts::Part;
use common::picture::Picture;
use common::reader::{name, Heard, Reader};
use common::{
    at, hidden, inside, is_visible, place, post, screen, send, start_with, until, until_so, windows_of, App,
    Connection, Home, Pretend,
};
use serde_json::{json, Value as Json};
use windows::core::w;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Of the light theme: that of the dark one is one of the colors a person can choose.
const ACCENT: u32 = 0x1C7510;

/// The program with the page of all controls.
struct All {
    app: App,
    _home: Home,
}

impl Deref for All {
    type Target = App;

    fn deref(&self) -> &App {
        &self.app
    }
}

impl All {
    fn open() -> Self {
        hidden();
        let home = Home::new();
        Self { app: App::start(&home, &["--controls"]), _home: home }
    }

    /// How many points there on the page stand out from the ground as an edge has to, three times as bright or dark.
    fn standing_out(&self, there: RECT) -> usize {
        let light = |color: u32| {
            let part = |at: u32| {
                let c = f64::from(color >> at & 255) / 255.0;
                if c <= 0.03928 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0) + 0.05
        };
        let picture = Picture::of(self.page(), false);
        let ground = light(picture.at(there.left, there.top));
        let points = (there.top..there.bottom).flat_map(|y| (there.left..there.right).map(move |x| (x, y)));
        points.map(|(x, y)| light(picture.at(x, y)) / ground).filter(|by| *by >= 3.0 || *by <= 1.0 / 3.0).count()
    }

    /// How often the page was told something, and what last.
    fn told(&self) -> (u32, String) {
        let parts = self.parts();
        let mut names = parts.iter().filter_map(|part| part["name"].as_str());
        let (times, last) = names.find_map(|name| name.split_once(" times, last: ")).expect("what was told");
        (times.parse().expect("a number"), last.trim().to_owned())
    }

    fn times(&self) -> u32 {
        self.told().0
    }

    /// Where it stands on the page, as far as that is scrolled. `Part::corners` would scroll to it.
    fn place(&self, part: &Part) -> RECT {
        let corner = place(self.page());
        let [left, top, right, bottom] = place_of(&part.told());
        RECT {
            left: left - corner.left,
            top: top - corner.top,
            right: right - corner.left,
            bottom: bottom - corner.top,
        }
    }

    /// The keyboard goes there as a screen reader sends it, past everything on the way.
    fn send_keyboard(&self, to: &Part) {
        self.pretend(Pretend::Focus(to.told()["key"].as_i64().expect("a number") as i32));
    }

    /// The name of what has the keyboard, by what the program says and by what Windows says.
    fn keyboard(&self) -> Option<String> {
        let parts = self.parts();
        let part = parts.iter().find(|part| part["keyboard"] == true)?;
        let window = match part["field"].as_u64() {
            Some(field) => HWND(field as *mut _),
            None if part["window"] == "main" => self.window,
            None => self.page(),
        };
        assert_eq!(self.focus(), Some(window), "Windows has the keyboard elsewhere than at {part:#}");
        part["name"].as_str().map(str::to_owned)
    }

    fn explanation(&self) -> Option<HWND> {
        windows_of(self.id(), "MyelinMouseExplanation").into_iter().find(|&w| is_visible(w))
    }

    /// The key goes down and stays, sent again so many times.
    fn hold(&self, key: VIRTUAL_KEY, times: usize) {
        for n in 0..times {
            self.press_in(self.page(), key, &[], n > 0);
        }
    }
}

/// Left, top, right and bottom on the screen.
fn place_of(told: &Json) -> [i32; 4] {
    [0, 1, 2, 3].map(|i| told["place"][i].as_i64().expect("a number") as i32)
}

fn middle([left, top, right, bottom]: [i32; 4]) -> (i32, i32) {
    ((left + right) / 2, (top + bottom) / 2)
}

// --- What a screen reader is told

#[test]
fn every_control_has_name_role_and_state() {
    let all = All::open();
    let reader = Reader::new();
    let find = |kind, wanted: &str| reader.find(all.window, kind, wanted).unwrap_or_else(|| panic!("no {wanted}"));
    let kinds: Vec<(UIA_CONTROLTYPE_ID, String)> =
        reader.seen(all.window).into_iter().map(|(kind, name, _)| (kind, name)).collect();
    let wanted = [
        (UIA_ButtonControlTypeId, "Press"),
        (UIA_ButtonControlTypeId, "About buttons"),
        (UIA_ButtonControlTypeId, "Remove"),
        (UIA_ButtonControlTypeId, "Other keys"),
        (UIA_ButtonControlTypeId, "Show more"),
        (UIA_HyperlinkControlTypeId, "Lighting"),
        (UIA_GroupControlTypeId, "Report rate"),
        (UIA_RadioButtonControlTypeId, "1000 Hz, every 1 ms"),
        (UIA_CheckBoxControlTypeId, "Wake on lift"),
        (UIA_RadioButtonControlTypeId, "Volume down"),
        (UIA_ListControlTypeId, "Kind of action"),
        (UIA_ListItemControlTypeId, "Media and apps"),
        (UIA_RadioButtonControlTypeId, "Green"),
        (UIA_SliderControlTypeId, "Sensitivity"),
        (UIA_EditControlTypeId, "Sensitivity, DPI"),
        (UIA_SliderControlTypeId, "Hue"),
        (UIA_TextControlTypeId, "Connection: USB receiver"),
        (UIA_TextControlTypeId, "Battery: 41%"),
        (UIA_TextControlTypeId, "Old battery: Unknown"),
        (UIA_ImageControlTypeId, "The light is off"),
        (UIA_ImageControlTypeId, "The mouse"),
        (UIA_ListItemControlTypeId, "14:02:12, set stages, refused"),
    ];
    for (kind, text) in wanted {
        let of = |(k, t): &&(UIA_CONTROLTYPE_ID, String)| t == text && *k == kind;
        assert!(kinds.iter().filter(of).count() >= 1, "{text} ({}) in {kinds:#?}", kind.0);
    }
    for (kind, text) in &kinds {
        let nameless = [UIA_TitleBarControlTypeId, UIA_ScrollBarControlTypeId, UIA_ThumbControlTypeId];
        assert!(!text.is_empty() || nameless.contains(kind), "a part without a name: {kinds:#?}");
    }

    // SAFETY: calls of counted interfaces.
    unsafe {
        let help = |kind, text: &str| find(kind, text).CurrentHelpText().expect("a text").to_string();
        assert_eq!(help(UIA_ButtonControlTypeId, "About buttons"), "Each does something when it is let go.");
        assert_eq!(help(UIA_ButtonControlTypeId, "Grey"), "Only through the receiver.");
        let enabled = |kind, text: &str| find(kind, text).CurrentIsEnabled().expect("a state").as_bool();
        assert!(!enabled(UIA_ButtonControlTypeId, "Grey") && enabled(UIA_ButtonControlTypeId, "Press"));
        assert!(!enabled(UIA_SliderControlTypeId, "Grey sleep") && !enabled(UIA_EditControlTypeId, "Grey sleep, min"));

        let rate = find(UIA_RadioButtonControlTypeId, "1000 Hz, every 1 ms");
        let item: IUIAutomationSelectionItemPattern =
            reader.pattern(&rate, UIA_SelectionItemPatternId).expect("a choice");
        assert!(item.CurrentIsSelected().expect("a state").as_bool());
        assert_eq!(name(&item.CurrentSelectionContainer().expect("its group")), "Report rate");
        let newer: IUIAutomationElement4 = windows::core::Interface::cast(&rate).expect("a newer Windows");
        assert_eq!((newer.CurrentPositionInSet(), newer.CurrentSizeOfSet()), (Ok(3), Ok(3)));

        let toggle = |text: &str| {
            let tick = find(UIA_CheckBoxControlTypeId, text);
            reader.pattern::<IUIAutomationTogglePattern>(&tick, UIA_TogglePatternId).expect("a tick")
        };
        assert_eq!(toggle("Grey and ticked").CurrentToggleState(), Ok(ToggleState_On));
        assert!(toggle("Grey and ticked").Toggle().is_err(), "a grey one cannot be changed");
        assert_eq!(toggle("Wake on lift").CurrentToggleState(), Ok(ToggleState_Off));
        let heard = reader.listen(all.window);
        toggle("Wake on lift").Toggle().expect("changed");
        assert_eq!(toggle("Wake on lift").CurrentToggleState(), Ok(ToggleState_On));
        let said = until("it is said that it writes", || match heard.try_recv() {
            Ok(Heard::Said(text, urgent)) => Some((text, urgent)),
            _ => None,
        });
        assert_eq!(said, ("writing...".to_owned(), false));

        let more = find(UIA_ButtonControlTypeId, "Show more");
        let opens: IUIAutomationExpandCollapsePattern =
            reader.pattern(&more, UIA_ExpandCollapsePatternId).expect("it opens");
        assert_eq!(opens.CurrentExpandCollapseState(), Ok(ExpandCollapseState_Collapsed));
        opens.Expand().expect("opened");
        until_so("it is open", || opens.CurrentExpandCollapseState() == Ok(ExpandCollapseState_Expanded));
        assert!(all.says("This is more."));
    }
}

// --- The keyboard

/// Every stop of the page once, each with a frame that can be seen, and inside a group every choice.
#[test]
fn everything_can_be_reached_with_the_keyboard_and_shows_it() {
    let all = All::open();
    let app = &all.app;
    let mut way: Vec<String> = Vec::new();
    let mut before = Picture::of(app.window, false);
    app.press(VK_TAB, &[]);
    for _ in 0..60 {
        let now = Picture::of(app.window, false);
        assert!(!now.is_like(&before), "nothing shows where the keyboard is, after {way:?}");
        now.keep(&format!("walk-{:02}", way.len()));
        before = now;
        let here = all.keyboard().unwrap_or_else(|| panic!("nowhere after {way:?}"));
        if way.len() > 5 && here == way[0] {
            break;
        }
        way.push(here);
        app.press(VK_TAB, &[]);
    }
    let from = way.iter().position(|n| n == "Add it").expect("the first of the page");
    let page: Vec<&str> =
        way[from..].iter().map(String::as_str).take_while(|n| !["Refresh", "Overview"].contains(n)).collect();
    let wanted = [
        "Add it",
        "Back to stage 2",
        "About buttons",
        "Lighting",
        "Press",
        "Remove",
        "Show more",
        "Other keys",
        "1000 Hz, every 1 ms",
        "1",
        "Wake on lift",
        "Play / pause",
        "Media and apps",
        "Green",
        "Sensitivity",
        "Sensitivity, DPI",
        "About Sleep after",
        "Sleep after",
        "Sleep after, min",
        "Color value",
        "Hue",
        "Stage 1",
        "On a chosen row",
        "On a chosen row, DPI",
        "Remove stage 1",
        "A check box alone",
        "Key or shortcut",
        "Top button: Set by other software",
        "Hide the exchanges",
        "About exchanges",
        "Copy",
        "One more",
        "14:02:11, read battery, ok",
        "One kind",
    ];
    assert_eq!(page, wanted);
}

#[test]
fn arrows_move_among_written_choices_and_only_space_or_enter_chooses() {
    let all = All::open();
    all.send_keyboard(&all.group("Report rate").choice("1000 Hz, every 1 ms"));
    let press = |key, held: &[VIRTUAL_KEY]| {
        all.app.press(key, held);
        all.keyboard().expect("somewhere")
    };
    assert_eq!(press(VK_RIGHT, &[]), "125 Hz, every 8 ms", "around the end");
    assert_eq!(press(VK_DOWN, &[]), "500 Hz, every 2 ms");
    assert_eq!(press(VK_HOME, &[]), "125 Hz, every 8 ms");
    assert_eq!(press(VK_END, &[]), "1000 Hz, every 1 ms");
    assert_eq!(press(VK_LEFT, &[]), "500 Hz, every 2 ms");
    assert_eq!(press(VK_RIGHT, &[VK_CONTROL]), "500 Hz, every 2 ms", "with Ctrl it is another key");
    assert_eq!(all.times(), 0, "nothing was chosen on the way");
    press(VK_SPACE, &[]);
    assert_eq!(all.told(), (1, "rate.1 Pressed".into()));
    // Away and back: the group is one stop, at what is chosen.
    assert_eq!(press(VK_LEFT, &[]), "125 Hz, every 8 ms");
    press(VK_TAB, &[]);
    assert_eq!(press(VK_TAB, &[VK_SHIFT]), "500 Hz, every 2 ms");

    // A list stops at its ends. Of the kinds of action one or two are written at once, so passing by chooses none.
    all.send_keyboard(&all.list("Kind of action").choice("Media and apps"));
    assert_eq!(press(VK_DOWN, &[]), "Nothing");
    assert_eq!(press(VK_DOWN, &[]), "Nothing");
    assert_eq!(all.times(), 1);
    press(VK_RETURN, &[]);
    assert_eq!(all.told(), (2, "kind.3 Pressed".into()));

    // Where nothing is written the arrows choose at once.
    all.send_keyboard(&all.list("Exchanges").choice("14:02:11, read battery, ok"));
    assert_eq!(press(VK_DOWN, &[]), "14:02:12, set stages, refused");
    assert_eq!(all.told(), (3, "log.1 Pressed".into()));
    press(VK_DOWN, &[]);
    assert_eq!(all.times(), 3);
}

/// The page describes the one that is pointed at, else the one with the keyboard.
#[test]
fn a_page_can_say_something_about_what_is_meant() {
    let all = All::open();
    let media = all.group("Media");
    assert!(all.says("About Play / pause"), "what is chosen");
    all.send_keyboard(&media.choice("Play / pause"));
    all.press(VK_DOWN, &[]);
    assert!(all.says("About Next track"), "with the keyboard");
    media.choice("Volume up").point_at();
    assert!(all.says("About Volume up"), "pointed at");
    all.pretend(Pretend::Pointer(true, 1, 1));
    assert!(all.says("About Next track"), "with the keyboard again");
    assert_eq!(all.times(), 0);
}

#[test]
fn the_keyboard_goes_on_from_what_is_gone() {
    let all = All::open();
    all.send_keyboard(&all.button("Back to stage 2"));
    all.app.press(VK_RETURN, &[]);
    assert_eq!(all.told().1, "notice.back.0 Pressed");
    assert_eq!(all.keyboard().as_deref(), Some("Lighting"), "the one that stands at its place now");
    // The mouse goes and comes back: so does the keyboard.
    all.send_keyboard(&all.button("Press"));
    for away in [Connection::Lost, Connection::Asleep, Connection::Looking] {
        all.app.pretend(Pretend::Connection(away));
        assert_eq!(all.keyboard().as_deref(), Some("Overview"), "{away:?}");
    }
    all.app.pretend(Pretend::Connection(Connection::Ready));
    assert_eq!(all.keyboard().as_deref(), Some("Press"));
    // A link leads to the row of its screen.
    all.link("Lighting").click();
    until_so("the other screen", || all.keyboard().as_deref() == Some("Lighting") && !all.has("link", "Lighting"));
    assert_eq!(all.list("Screens").chosen().as_deref(), Some("Lighting"));
}

// --- Sliders and their boxes

#[test]
fn a_slider_is_told_once_however_it_is_moved() {
    let all = All::open();
    let app = &all.app;
    let (slider, field) = (all.slider("Sensitivity"), all.field("Sensitivity, DPI"));
    // With the pointer: the box goes along, nothing is told before it is let go.
    let [left, top, right, bottom] = slider.corners();
    let (x, y) = middle([left, top, right, bottom]);
    app.down(app.page(), x, y);
    for step in 1..=5 {
        app.pretend(Pretend::Pointer(true, x + step * 30, y));
    }
    let shown = field.text();
    assert_ne!(shown, "1600", "the box goes along");
    assert_eq!(slider.number().to_string(), shown);
    assert_eq!(all.times(), 0);
    app.up(app.page(), x + 150, y);
    assert_eq!(all.told(), (1, format!("dpi.0 Slid({shown}.0)")));
    assert!(right - left > 300);

    // A key that is held down: the same.
    let before = slider.number();
    all.hold(VK_RIGHT, 10);
    assert_eq!(slider.number(), before + 500.0);
    assert_eq!(field.text(), (before + 500.0).to_string());
    assert_eq!(all.times(), 1, "not before it comes up");
    app.lift_key(VK_RIGHT);
    assert_eq!(all.told(), (2, format!("dpi.0 Slid({:?})", before + 500.0)));
    // Two keys at once: it is the last one that counts.
    all.hold(VK_RIGHT, 2);
    app.press_in(app.page(), VK_LEFT, &[], false);
    app.lift_key(VK_RIGHT);
    assert_eq!(all.times(), 2);
    app.lift_key(VK_LEFT);
    assert_eq!(all.times(), 3);
    // Back to where it was: nothing to be done. Esc takes back the whole way.
    all.hold(VK_RIGHT, 1);
    app.press_in(app.page(), VK_LEFT, &[], false);
    app.lift_key(VK_LEFT);
    let now = slider.number();
    all.hold(VK_RIGHT, 5);
    app.press_in(app.page(), VK_ESCAPE, &[], false);
    app.lift_key(VK_RIGHT);
    assert_eq!((all.times(), slider.number()), (3, now));
    // To the ends, and further with the page keys.
    for (key, to) in [(VK_HOME, 100.0), (VK_PRIOR, 150.0), (VK_END, 18000.0), (VK_NEXT, 16350.0)] {
        app.press(key, &[]);
        assert_eq!(slider.number(), to, "{key:?}");
    }
}

/// The key's coming up can be lost: then the value is meant at once, and once.
#[test]
fn a_key_that_is_not_heard_to_come_up_loses_nothing() {
    let all = All::open();
    let app = &all.app;
    let slider = all.slider("Sleep after");
    let mut times = 0;
    let mut minutes = 5.0;
    let mut goes = |how: &str, away: &dyn Fn()| {
        all.send_keyboard(&slider);
        all.hold(VK_RIGHT, 3);
        assert_eq!(all.times(), times, "{how}");
        away();
        app.settle();
        (times, minutes) = (times + 1, minutes + 1.5);
        until_so(how, || all.times() >= times);
        app.lift_key(VK_RIGHT);
        assert_eq!(all.told(), (times, format!("sleep.0 Slid({minutes:?})")), "{how}");
    };
    goes("the keyboard goes to another control", &|| app.press_in(app.page(), VK_TAB, &[], false));
    goes("the pointer is used", &|| app.click(app.page(), 5, 5));
    goes("another window has the keyboard", &|| {
        app.press_in(app.page(), VK_F1, &[], false);
        let features = until("Features", || app.features());
        app.press_in(features, VK_ESCAPE, &[], false);
    });
    goes("the window is no longer in front", &|| {
        post(app.window, WM_ACTIVATE, WA_INACTIVE as usize, 0);
    });
    goes("a menu opens", &|| {
        let r = inside(app.window);
        app.down(app.window, r.right - r.left - 6 - 16, 20);
        let menu = until("the menu", || app.menu());
        post(menu, WM_KEYDOWN, VK_ESCAPE.0 as usize, 1);
        until_so("it closes", || app.menu().is_none());
    });
}

#[test]
fn a_question_that_opens_meanwhile_loses_nothing_either() {
    let all = All::open();
    let hue = all.slider("Hue");
    all.send_keyboard(&hue);
    all.hold(VK_RIGHT, 4);
    all.pretend(Pretend::Question);
    let question = all.question();
    all.lift_key(VK_RIGHT);
    question.cancel();
    // The button, the value, and the answer.
    until_so("all of it is told", || all.times() == 3);
    assert_eq!(hue.number(), 115.0);
    assert!(all.told().1.contains("Answered(None)"));
    assert_eq!(all.keyboard().as_deref(), Some("Hue"), "the keyboard is back where it was");
}

/// Closing the window while a key is held: the mouse gets the value before the program ends.
#[test]
fn closing_meanwhile_writes_it() {
    hidden();
    let home = Home::new();
    let mut app = App::start(&home, &[]);
    app.steer("stop at write");
    while app.focus() != Some(app.page()) {
        app.press(VK_TAB, &[]);
    }
    for n in 0..3 {
        app.press_in(app.page(), VK_RIGHT, &[], n > 0);
    }
    let steer = app.steering();
    post(app.window, WM_CLOSE, 0, 0);
    assert_eq!(steer("stopped"), "ok", "a write has begun");
    assert!(!app.has_ended(), "it is finished first");
    assert_eq!(steer("go"), "ok");
    until_so("it ends", || app.has_ended());
}

#[test]
fn a_box_is_taken_on_enter_and_on_leaving_and_esc_brings_the_value_back() {
    let all = All::open();
    let (slider, field) = (all.slider("Sleep after"), all.field("Sleep after, min"));
    assert_eq!(field.text(), "5");
    let window = HWND(field.told()["field"].as_u64().expect("a window of Windows") as *mut _);
    // SAFETY: only numbers are passed.
    let style = unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as i32;
    assert_ne!(style & ES_RIGHT, 0, "numbers stand at the right");
    // Pressed on the edge, where Windows' own field does not reach.
    let (_, y) = middle(slider.corners());
    all.click(all.page(), place(window).left - place(all.page()).left - 6, y);
    assert_eq!(all.focus(), Some(window));
    field.type_text("7");
    all.press(VK_ESCAPE, &[]);
    assert_eq!((field.text().as_str(), all.times()), ("5", 0));
    field.enter("7");
    until_so("taken", || all.told() == (1, "sleep.0 Typed(\"7\")".into()));
    assert_eq!((field.text().as_str(), slider.number()), ("7", 7.0));
    field.type_text("much");
    all.press(VK_TAB, &[]);
    until_so("left", || all.times() == 2);
    assert_eq!(field.text(), "7", "what is no number changes nothing");
}

/// Whoever types a color in capitals can still hold `Shift` at `Enter`. With `Ctrl` or `Alt` it is another key.
#[test]
fn a_box_is_taken_on_enter_with_shift_too() {
    for (held, taken) in [(None, true), (Some(VK_SHIFT), true), (Some(VK_CONTROL), false), (Some(VK_MENU), false)] {
        let all = All::open();
        let field = all.field("Sleep after, min");
        field.type_text("7");
        all.press(VK_RETURN, held.as_slice());
        let told = if taken { (1, "sleep.0 Typed(\"7\")".into()) } else { (0, String::new()) };
        assert_eq!((all.told(), field.text().as_str()), (told, "7"), "held: {held:?}");
    }
}

// --- The pointer

/// How each looks when it is pointed at, pressed and let go: something changes, and changes back.
#[test]
fn everything_shows_that_it_is_pointed_at_and_pressed() {
    let all = All::open();
    let app = &all.app;
    let rate = app.group("Report rate");
    for (text, part) in [
        ("Press", app.button("Press")),
        ("Remove", app.button("Remove")),
        ("Show more", app.button("Show more")),
        ("Other keys", app.drop_down("Other keys")),
        ("About buttons", app.button("About buttons")),
        ("Lighting", app.link("Lighting")),
        ("500 Hz", rate.choice("500 Hz, every 2 ms")),
        ("1000 Hz", rate.choice("1000 Hz, every 1 ms")),
        ("Wake on lift", app.check("Wake on lift")),
        ("Volume up", app.group("Media").choice("Volume up")),
        ("Mouse button", app.list("Kind of action").choice("Mouse button")),
        ("Red", app.group("Color").choice("Red")),
        ("Sensitivity", app.slider("Sensitivity")),
    ] {
        let (x, y) = middle(part.corners());
        app.pretend(Pretend::Pointer(true, 1, 1));
        let rest = Picture::of(app.page(), false);
        app.pretend(Pretend::Pointer(true, x, y));
        let hot = Picture::of(app.page(), false);
        hot.keep(&format!("hot-{}", text.replace(' ', "-")));
        assert!(!hot.is_like(&rest), "{text} pointed at");
        // What acts when it is pressed does something at once, and a slider moves.
        let waits = !["Other keys", "Mouse button", "Sensitivity"].contains(&text);
        if waits {
            app.down(app.page(), x, y);
            let down = Picture::of(app.page(), false);
            down.keep(&format!("down-{}", text.replace(' ', "-")));
            if text != "About buttons" && text != "Red" {
                assert!(!down.is_like(&hot), "{text} pressed");
            }
            // Drawn away and let go there, nothing happens.
            app.pretend(Pretend::Pointer(true, 1, 1));
            app.up(app.page(), 1, 1);
        }
        app.pretend(Pretend::Pointer(true, 1, 1));
    }
    assert_eq!(all.times(), 0);
    // A field of Windows covers its middle: that it is pointed at shows all the same.
    let window = HWND(app.field("Sensitivity, DPI").told()["field"].as_u64().expect("a window") as *mut _);
    let rest = Picture::of(app.page(), false);
    post(window, WM_MOUSEMOVE, 0, at(5, 5));
    app.settle();
    assert!(!Picture::of(app.page(), false).is_like(&rest), "a field that is pointed at");
}

// --- The recorder

/// What stands in it.
fn recorded(all: &All) -> String {
    all.recorder("Key or shortcut").text()
}

/// The keyboard is in the recorder, put there with the pointer.
fn recording() -> All {
    let all = All::open();
    all.recorder("Key or shortcut").click();
    assert_eq!(all.keyboard().as_deref(), Some("Key or shortcut"));
    assert_eq!((recorded(&all), all.times()), ("Press a key...".into(), 0));
    all
}

/// Nobody can type into it, so a screen reader must not offer it.
#[test]
fn a_recorder_is_told_as_a_field_that_is_only_read() {
    let all = All::open();
    let reader = Reader::new();
    for (wanted, stands) in [("Key or shortcut", "Press a key..."), ("Grey key", "Ctrl+C")] {
        let part = reader.find(all.window, UIA_EditControlTypeId, wanted).expect(wanted);
        let value: IUIAutomationValuePattern = reader.pattern(&part, UIA_ValuePatternId).expect("what stands there");
        // SAFETY: calls of a counted interface.
        unsafe {
            assert!(value.CurrentIsReadOnly().expect("whether it can be written").as_bool(), "{wanted}");
            assert_eq!(value.CurrentValue().expect("a text").to_string(), stands);
        }
    }
}

#[test]
fn a_recorder_takes_every_key_but_tab() {
    let all = recording();
    let app = &all.app;
    let told = |place: u16| format!("key.0 Recorded {{ place: {place}, held: 0 }}");
    // Keys that do something else everywhere: Enter, Space, Esc, F1, F5, F10, an arrow; and a letter.
    let keys = [
        (VK_RETURN, 0x1C),
        (VK_SPACE, 0x39),
        (VK_ESCAPE, 0x01),
        (VK_F1, 0x3B),
        (VK_F5, 0x3F),
        (VK_F10, 0x44),
        (VK_DOWN, 0xE050),
        (VK_A, 0x1E),
    ];
    for (n, (key, place)) in keys.into_iter().enumerate() {
        app.stroke(key, place, true);
        app.stroke(key, place, false);
        assert_eq!(all.told(), (n as u32 + 1, told(place)));
    }
    assert!(app.features().is_none(), "F1 was recorded");
    // A key that stays down is told once.
    let times = all.times();
    app.press_in(app.window, VK_A, &[], false);
    app.press_in(app.window, VK_A, &[], true);
    app.lift_key(VK_A);
    assert_eq!(all.times(), times + 1);
    // Tab goes on, and back.
    app.press(VK_TAB, &[]);
    assert_eq!(all.keyboard().as_deref(), Some("Top button: Set by other software"));
    app.press(VK_TAB, &[VK_SHIFT]);
    assert_eq!(all.keyboard().as_deref(), Some("Key or shortcut"));
    assert_eq!((all.times(), recorded(&all)), (times + 1, "1E".into()), "neither was recorded");
}

#[test]
fn a_shortcut_is_recorded_with_what_is_held() {
    let all = recording();
    let app = &all.app;
    let shows = |text: &str| assert_eq!(recorded(&all), text);
    app.stroke(VK_CONTROL, 0x1D, true);
    shows("Ctrl");
    app.stroke(VK_SHIFT, 0x2A, true);
    shows("Ctrl+Shift");
    app.stroke(VK_A, 0x1E, true);
    shows("Ctrl+Shift+1E");
    for (key, place) in [(VK_A, 0x1E), (VK_SHIFT, 0x2A), (VK_CONTROL, 0x1D)] {
        app.stroke(key, place, false);
    }
    shows("Ctrl+Shift+1E");
    // Alt alone opens no menu, and neither does it with Space.
    app.stroke(VK_MENU, 0x38, true);
    shows("Alt");
    app.stroke(VK_SPACE, 0x39, true);
    app.stroke(VK_SPACE, 0x39, false);
    app.stroke(VK_MENU, 0x38, false);
    shows("Alt+39");
    app.stroke(VK_MENU, 0x38, true);
    app.stroke(VK_MENU, 0x38, false);
    shows("Alt+39");
    // F10 goes to a menu too, and the next letter would be lost in it.
    app.stroke(VK_MENU, 0x38, true);
    app.stroke(VK_F10, 0x44, true);
    app.stroke(VK_F10, 0x44, false);
    app.stroke(VK_MENU, 0x38, false);
    shows("Alt+44");
    app.stroke(VK_A, 0x1E, true);
    app.stroke(VK_A, 0x1E, false);
    shows("1E");
    assert!(app.menu().is_none(), "the menu of the window");
    // Print Screen is told only when it comes up.
    app.stroke(VK_SNAPSHOT, 0xE037, false);
    shows("Print Screen");
    // What is down when the window goes behind another is not held for ever.
    app.stroke(VK_CONTROL, 0x1D, true);
    shows("Ctrl");
    send(app.window, WM_ACTIVATE, WA_INACTIVE as usize, 0);
    app.settle();
    shows("Print Screen");
    app.stroke(VK_A, 0x1E, true);
    shows("1E");
}

#[test]
fn alt_f4_closes_the_window_and_is_not_recorded() {
    let mut all = recording();
    all.app.stroke(VK_MENU, 0x38, true);
    all.app.press_alt_f4();
    until_so("the program ends", || all.app.has_ended());
}

// --- The mouse with its labels

#[test]
fn labels_and_drawing_choose_the_same() {
    let all = All::open();
    let app = &all.app;
    let labels = app.list("Controls of the mouse");
    let label = |name: &str| labels.choice(name);
    let chosen = |name: &str| label(name).is_chosen();
    assert!(chosen("Top button: Set by other software"));
    label("Wheel click: Middle click").click();
    assert!(chosen("Wheel click: Middle click"));
    assert_eq!(all.told(), (1, "control.2 Pressed".into()));

    // The arrows choose at once, down and across.
    app.press(VK_DOWN, &[]);
    assert_eq!(all.told(), (2, "control.4 Pressed".into()));
    app.press(VK_LEFT, &[]);
    assert_eq!(all.told(), (3, "control.6 Pressed".into()));
    assert_eq!(all.keyboard().as_deref(), Some("HyperShift button: HyperShift"));

    // In the drawing the body is nothing to press, but the right button is.
    label("Thumb button, back: Volume down").corners();
    let (left, right) = (all.place(&label("Left button: Left click")), all.place(&label("Right button: Right click")));
    let (middle, top) = ((left.right + right.left) / 2, left.top);
    app.click(app.page(), middle, top + 220);
    assert_eq!(all.times(), 3);
    let on = (middle + 45, top + 90);
    app.pretend(Pretend::Pointer(true, middle, top + 220));
    let plain = Picture::of(app.page(), true);
    app.pretend(Pretend::Pointer(true, on.0, on.1));
    let hot = Picture::of(app.page(), true);
    let differs = |x: i32, y: i32| plain.at(x, y) != hot.at(x, y);
    assert!(differs(on.0, on.1) && differs(right.right - 6, right.top + 6), "both show it");
    app.click(app.page(), on.0, on.1);
    assert_eq!(all.told(), (4, "control.1 Pressed".into()));
    assert_eq!(all.keyboard().as_deref(), Some("Right button: Right click"));
    Picture::of(app.window, false).keep("mouse");
}

/// The menu that Windows' scroll bar has, and its arrows.
#[test]
fn the_scroll_bar_goes_to_both_ends() {
    let all = All::open();
    let page = all.page();
    let (first, last) = (all.part("heading", "What was told"), all.list("Exchanges"));
    let last = last.choice("14:02:12, set stages, refused");
    let top = || all.place(&first).top;
    let at_first = top();
    send(page, WM_VSCROLL, SB_BOTTOM.0 as usize, 0);
    let r = inside(page);
    assert!(all.place(&last).bottom < r.bottom - r.top && top() < at_first, "the last row is in sight");
    send(page, WM_VSCROLL, SB_LINEUP.0 as usize, 0);
    send(page, WM_VSCROLL, SB_TOP.0 as usize, 0);
    assert_eq!(top(), at_first);
}

// --- The text behind "?"

#[test]
fn the_text_behind_the_question_mark_stays_as_long_as_it_is_read() {
    let all = All::open();
    let app = &all.app;
    let mark = all.button("About Sleep after");
    assert!(all.explanation().is_none());
    mark.point_at();
    let window = until("the text", || all.explanation());
    Picture::of(window, true).keep("explanation");
    assert_ne!(app.focus(), Some(window), "it never takes the keyboard");
    let r = place(window);
    let (m, page) = (all.place(&mark), place(app.page()));
    assert_eq!(r.top, page.top + m.bottom + 6, "below the mark");
    assert_eq!(r.left, page.left + 20, "at the start of its row");
    assert!(r.right - r.left <= 380);
    thread::sleep(Duration::from_millis(6500));
    assert_eq!(all.explanation(), Some(window), "no time runs out");

    // The pointer goes over to the text, and may rest there.
    app.pretend(Pretend::Pointer(true, 1, 1));
    post(window, WM_MOUSEMOVE, 0, at(10, 10));
    thread::sleep(Duration::from_millis(800));
    assert_eq!(all.explanation(), Some(window), "it can be read with the pointer on it");
    app.pretend(Pretend::Pointer(true, 1, 1));
    until_so("left, it goes", || all.explanation().is_none());

    // Esc closes it, and it comes back when the mark is meant anew.
    mark.point_at();
    until("the text", || all.explanation());
    app.press(VK_ESCAPE, &[]);
    assert!(all.explanation().is_none());
    app.pretend(Pretend::Pointer(true, 1, 1));
    mark.point_at();
    until("the text again", || all.explanation());
    app.pretend(Pretend::Pointer(true, 1, 1));
    until_so("it goes", || all.explanation().is_none());
}

/// The text lies over what stands below, so it may not come to a pointer on its way there, nor keep a press from it.
#[test]
fn the_text_behind_a_question_mark_is_not_in_the_way() {
    let all = All::open();
    let app = &all.app;
    let mark = all.button("About Sleep after");
    // A computer that is busy may take longer for this than a hand: that is no passing by.
    let passed_by = (0..20).any(|_| {
        app.pretend(Pretend::Pointer(true, 1, 1));
        until_so("no text", || all.explanation().is_none());
        let before = Instant::now();
        mark.point_at();
        app.pretend(Pretend::Pointer(true, 1, 1));
        before.elapsed() < Duration::from_millis(100)
    });
    assert!(passed_by, "the computer is too busy to pass by");
    let end = Instant::now() + Duration::from_millis(250);
    while Instant::now() < end {
        assert!(all.explanation().is_none(), "somebody only passed by");
        thread::sleep(Duration::from_millis(5));
    }

    mark.point_at();
    let window = until("the text", || all.explanation());
    post(window, WM_MOUSEMOVE, 0, at(10, 10));
    app.click(window, 10, 10);
    assert!(all.explanation().is_none(), "a press puts it away");
    thread::sleep(Duration::from_millis(400));
    assert!(all.explanation().is_none(), "and it does not come back by itself");
}

/// Every "?" of the page by keyboard: the text is there with it, whole on the screen, and gone with the next `Tab`.
#[test]
fn every_question_mark_answers_the_keyboard() {
    let all = All::open();
    let app = &all.app;
    let parts = app.parts();
    let names = parts.iter().filter(|part| part["role"] == "button").filter_map(|part| part["name"].as_str());
    let marks: Vec<Part> = names.filter(|name| name.starts_with("About ")).map(|name| app.button(name)).collect();
    assert_eq!(marks.len(), 3);
    for mark in marks {
        app.press(VK_TAB, &[]); // from now on by keyboard
        all.send_keyboard(&mark);
        let window = until("the text", || all.explanation());
        assert_eq!(common::title(window), mark.help());
        app.press(VK_TAB, &[]);
        assert!(all.explanation().is_none(), "at once");
    }
}

// --- Menus and questions

#[test]
fn a_menu_opens_below_its_button_with_the_pointer_and_with_the_keyboard() {
    let all = All::open();
    let app = &all.app;
    let button = all.drop_down("Other keys");
    let (x, y) = middle(button.corners());
    app.down(app.page(), x, y);
    let menu = Menu::opened(app);
    let (r, m, page) = (all.place(&button), place(app.menu().expect("the menu")), place(app.page()));
    assert_eq!((m.left, m.top), (page.left + r.left, page.top + r.bottom), "below, from its left edge");
    Picture::of(app.window, false).keep("menu-open");
    menu.choose(&["Pause"]);
    until_so("it is told", || all.told() == (2, "key.2 Pressed".into()));
    // With the keyboard too.
    all.send_keyboard(&button);
    app.press_in(app.page(), VK_DOWN, &[], false);
    let menu = until("the menu", || app.menu());
    post(menu, WM_KEYDOWN, VK_ESCAPE.0 as usize, 1);
    until_so("it closes", || app.menu().is_none());
}

#[test]
fn a_question_of_a_page_gives_back_which_answer_it_got() {
    let all = All::open();
    let press = all.button("Press");
    for (button, answer) in [("Do it", "Some(0)"), ("Do something else", "Some(1)"), ("Cancel", "None")] {
        all.send_keyboard(&press);
        all.press_in(all.page(), VK_SPACE, &[], false);
        all.question().answer(button);
        until_so("the answer comes", || all.told().1 == format!("ask.0 Answered({answer})"));
        assert_eq!(all.keyboard().as_deref(), Some("Press"));
    }
}

// --- While there is no mouse to speak of

#[test]
fn each_state_without_a_mouse_says_what_to_do() {
    hidden();
    let home = Home::new();
    let app = App::of(start_with(&home, &["--quiet", "--controls"], "unplugged"));
    let names = || -> Vec<String> { app.parts().iter().filter_map(|p| Some(p["name"].as_str()?.to_owned())).collect() };
    let there = |text: &str| names().iter().any(|name| name == text);
    let look = |name: &str| {
        Picture::of(app.window, false).keep(name);
        screen::as_a_reader_has_it(&app);
    };
    until_so("no mouse", || there("No supported mouse found"));
    for text in [
        "Plug in the receiver, or switch the mouse on.",
        "Myelin Mouse notices when it is there.",
        "Supported mice",
        "Razer Basilisk V3 X HyperSpeed",
        "1532:00B9",
    ] {
        assert!(there(text), "{text} in {:#?}", names());
    }
    look("away-no-mouse");
    app.pretend(Pretend::Connection(Connection::Looking));
    assert!(there("Reading the mouse..."));
    look("away-looking");
    app.pretend(Pretend::Connection(Connection::Asleep));
    assert!(there("The mouse isn't answering") && there("Move it or press a button to wake it."));
    look("away-asleep");
    app.pretend(Pretend::Connection(Connection::Synapse));
    assert!(there("Razer Synapse is running"));
    let waits =
        |name: &String| name.starts_with("Why Myelin Mouse waits: ") && name.ends_with("sends the mouse nothing.");
    assert!(names().iter().any(waits), "{:#?}", names());
    assert!(there("Checking again every 2 seconds."));
    look("away-synapse");
}

/// The mouse stops answering: its last values stay and nothing can be done with them.
#[test]
fn a_lost_mouse_leaves_its_values_to_be_read() {
    let all = All::open();
    let app = &all.app;
    app.pretend(Pretend::Light);
    app.pretend(Pretend::Connection(Connection::Lost));
    let only_read = ["words", "heading", "picture", "note", "status"];
    let parts = app.parts();
    let used = || parts.iter().filter(|p| p["window"] == "page" && !only_read.iter().any(|role| p["role"] == *role));
    assert!(used().count() > 60, "only {} controls were looked at", used().count());
    for part in used() {
        assert_eq!(part["enabled"], false, "{} can be used", part["name"]);
    }
    assert_eq!(app.slider("Sensitivity").number(), 1600.0);
    let picture = Picture::of(app.page(), false);
    assert_eq!(picture.count(ACCENT), 0, "nothing on the page asks to be used");
}

/// The uppermost labels of the mouse begin where the page does, so there is no room above them.
#[test]
fn the_frame_of_the_keyboard_is_whole_at_the_top_of_a_page() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Buttons");
    app.pretend(Pretend::Light);
    let label = app.list("Controls of the mouse").choice_beginning("Right button: ");
    label.focus();
    let ([left, top, right, bottom], picture) = (label.corners(), Picture::of(app.page(), false));
    let (across, middle) = ((left + right) / 2, (top + bottom) / 2);
    let has = |mut points: Box<dyn Iterator<Item = (i32, i32)>>| points.any(|(x, y)| picture.at(x, y) == ACCENT);
    assert!(has(Box::new((0..top + 3).map(|y| (across, y)))), "above");
    assert!(has(Box::new((bottom..bottom + 4).map(|y| (across, y)))), "below");
    assert!(has(Box::new((left - 4..left).map(|x| (x, middle)))), "at the left");
    assert!(has(Box::new((right..right + 4).map(|x| (x, middle)))), "at the right");
}

/// The frame stands a little outside of what has the keyboard, and words may begin right beside that.
#[test]
fn the_frame_of_the_keyboard_covers_no_words() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Overview");
    let mut tried = 0;
    for screen in ["Overview", "Performance", "Buttons", "Lighting", "Power", "Device"] {
        app.go_to(screen);
        let (page, parts) = (inside(app.page()), app.parts());
        let on_page = |part: &Json| {
            let side = |i: usize| part["place"][i].as_i64().expect("a place") as i32;
            RECT {
                left: side(0) - page.left,
                top: side(1) - page.top,
                right: side(2) - page.left,
                bottom: side(3) - page.top,
            }
        };
        let of_the_page = || parts.iter().filter(|part| part["window"] == "page");
        let words: Vec<_> = of_the_page().filter(|part| part["role"] == "heading" || part["role"] == "words").collect();
        let before = Picture::of(app.page(), false);
        let ground = before.at(1, 1);
        for stop in of_the_page().filter(|part| part["stop"] == true) {
            let (role, name) = (stop["role"].as_str().expect("a role"), stop["name"].as_str().expect("a name"));
            // One of several is focused as part of its list.
            if ["choice", "option", "row"].contains(&role) {
                continue;
            }
            app.part(role, name).focus();
            assert_eq!(app.parts().len(), parts.len(), "{screen}, {name}: the page is another one");
            let (after, own) = (Picture::of(app.page(), false), on_page(stop));
            for text in &words {
                let r = on_page(text);
                let covered = (r.top.max(0)..r.bottom.min(page.bottom - page.top))
                    .flat_map(|y| (r.left..r.right).map(move |x| (x, y)))
                    .filter(|&(x, y)| !(own.left..own.right).contains(&x) || !(own.top..own.bottom).contains(&y))
                    .filter(|&(x, y)| before.at(x, y) != ground && before.at(x, y) != after.at(x, y))
                    .count();
                assert_eq!(covered, 0, "{screen}: the frame of {name} covers a part of {}", text["name"]);
            }
            tried += 1;
        }
    }
    assert!(tried > 30, "only {tried} were looked at");
}

/// Windows draws its own signs far too pale in this size, so they are not left to it.
#[test]
fn the_small_signs_can_be_seen_in_both_themes() {
    let all = All::open();
    for theme in [Pretend::Dark, Pretend::Light] {
        all.pretend(theme);
        let parts = all.parts();
        let first = |role: &str| {
            let fits = |part: &&Json| part["role"] == role && part["enabled"] == true && part["ticked"] != true;
            all.part(role, parts.iter().find(fits).expect(role)["name"].as_str().expect("a name"))
        };
        let can_be_seen = |sign: &str, there: RECT| {
            let points = all.standing_out(there);
            assert!(points >= 6, "{theme:?}, {sign}: {points} points stand out");
        };
        for (role, wide) in [("link", 12), ("drop", 20)] {
            let [_, top, right, bottom] = first(role).corners();
            can_be_seen(role, RECT { left: right - wide, top: top + 2, right: right - 2, bottom: bottom - 2 });
        }
        let check = first("check");
        check.click();
        let [left, top, _, bottom] = check.corners();
        let middle = (top + bottom) / 2;
        can_be_seen("a tick", RECT { left: left + 2, top: middle - 5, right: left + 14, bottom: middle + 5 });
        check.click();
        // Before "Left click", whose end is that of the label.
        let label = all.list("Controls of the mouse").choice_beginning("Left button: ");
        let [_, _, right, bottom] = label.corners();
        let left = right - 4 - "Left click".len() as i32 * 8 - 18;
        can_be_seen("the lock", RECT { left, top: bottom - 20, right: left + 12, bottom: bottom - 4 });
    }
}

/// Windows makes new fields for the page then, and knows none of their names by itself.
#[test]
fn fields_keep_their_names_when_the_mouse_is_gone_and_back() {
    let all = All::open();
    let app = &all.app;
    let reader = Reader::new();
    let names = || {
        let fields = reader.seen(app.window).into_iter().filter(|(kind, ..)| *kind == UIA_EditControlTypeId);
        fields.map(|(_, name, _)| name).collect::<Vec<_>>()
    };
    let before = names();
    assert!(before.len() > 3 && before.iter().all(|name| !name.is_empty()), "{before:?}");
    for _ in 0..2 {
        for connection in [Connection::Lost, Connection::NoMouse, Connection::Ready] {
            app.pretend(Pretend::Connection(connection));
        }
        assert_eq!(names(), before);
    }
}

// --- What the page is told, and what it asks for

/// The number behind these words, where the page says how often something was.
fn count_of(app: &App, words: &str) -> u32 {
    let parts = app.parts();
    let text = parts.iter().find_map(|p| p["name"].as_str()?.split_once(words)?.1.into());
    let text: &str = text.expect("the page says it");
    text.split(',').next().and_then(|n| n.trim().parse().ok()).expect("a number")
}

#[test]
fn a_page_hears_when_it_comes_into_sight_and_when_it_is_gone() {
    hidden();
    let home = Home::new();
    home.remember("keep_in_tray = yes\r\n");
    let app = App::start(&home, &["--controls"]);
    let seen = || (count_of(&app, "Came into sight: "), count_of(&app, "gone: "));
    let (came, gone) = seen();
    assert!(came >= 1 && gone == 0, "{came} and {gone}");
    app.go_to("Power");
    app.go_to("Overview");
    assert_eq!(seen(), (came + 1, 1));
    send(app.window, WM_ACTIVATE, WA_INACTIVE as usize, 0);
    app.settle();
    assert_eq!(seen(), (came + 1, 1), "it is still in sight");
    send(app.window, WM_ACTIVATE, WA_ACTIVE as usize, 0);
    app.settle();
    assert_eq!(seen(), (came + 2, 1));
    // It goes with the window, and comes with the next one.
    post(app.window, WM_CLOSE, 0, 0);
    until_so("it is closed", || app.main_window().is_none());
    const SHOW: u32 = WM_APP + 2;
    send(app.hidden, SHOW, 0, 0);
    until("the window again", || app.main_window());
    until_so("it is read", || app.is_read());
    let (again, gone) = seen();
    assert!(again > came + 2, "{again}");
    assert_eq!(gone, 2);
}

#[test]
fn what_is_true_only_for_a_time_is_laid_out_again_after_it() {
    let all = All::open();
    let button = all.button("Remove");
    assert!(all.says("Told a while ago, or never"));
    // It stands for less than half a second. On a busy computer that can be over before the page is read.
    until_so("it is said while it is so", || {
        button.click();
        all.says("Told just now")
    });
    until_so("the time is over", || all.says("Told a while ago, or never"));
}

#[test]
fn a_page_can_open_what_a_message_is_about_before_the_keyboard_goes_there() {
    let all = All::open();
    all.pretend(Pretend::Confirmed);
    assert!(!all.says("This is more."));
    all.button("Undo").click();
    assert!(all.says("This is more."));
    assert_eq!(all.state()["keyboard"]["id"], "more");
}

#[test]
fn new_rows_on_top_move_neither_the_choice_nor_the_keyboard() {
    let all = All::open();
    let app = &all.app;
    let row = "14:02:12, set stages, refused";
    let list = all.list("Exchanges");
    list.choose(row);
    until_so("it shows more", || all.says("All of number 1"));
    send(app.page(), WM_VSCROLL, SB_BOTTOM.0 as usize, 0);
    app.settle();
    Picture::of(app.window, false).keep("all-row-open");
    let top = |part: Part| place_of(&part.told())[1];
    assert_eq!(top(all.part("words", "All of number 1")), top(list.choice(row)) + 22, "below the chosen row");
    let state = || {
        let state = app.state();
        (state["keyboard"]["id"].clone(), state["keyboard"]["window"].clone())
    };
    assert_eq!(state(), (json!("log.1"), json!("page")));
    // A screen reader presses it, which leaves the keyboard where it is.
    let reader = Reader::new();
    let more = reader.find(app.window, UIA_ButtonControlTypeId, "One more").expect("its button");
    let press: IUIAutomationInvokePattern = reader.pattern(&more, UIA_InvokePatternId).expect("to be pressed");
    let read = |n: usize| format!("14:02:13, read number {n}, ok");
    for n in 0..3 {
        // SAFETY: a call of a counted interface.
        unsafe { press.Invoke() }.expect("pressed");
        until_so("a new row", || all.has("row", &read(n)));
    }
    assert!(top(list.choice(&read(2))) < top(list.choice(&read(0))), "the newest is the first");
    assert_eq!(state(), (json!("log.1"), json!("page")), "moved by {:#}", app.state()["moved"]);
    assert!(all.says("All of number 1"));
    // From there the arrows go on, and what they choose shows more.
    app.press(VK_UP, &[]);
    assert_eq!(state().0, "log");
    until_so("the other shows more", || all.says("All of number 0") && !all.says("All of number 1"));
    app.press(VK_HOME, &[]);
    until_so("the newest", || all.says("All of number 4"));
}

#[test]
fn a_heading_opens_and_closes_what_stands_below_it() {
    let all = All::open();
    let rows = || all.has("row", "14:02:11, read battery, ok");
    assert!(rows());
    all.button("Hide the exchanges").click();
    assert!(!rows() && all.has("heading", "Exchanges"), "the heading stays");
    assert_eq!(all.state()["keyboard"]["id"], "log.open");
    all.press(VK_SPACE, &[]);
    assert!(rows());
}

/// The line beside a column that stands last goes down to the end of the page.
#[test]
fn a_line_beside_the_last_column_reaches_the_end() {
    let all = All::open();
    let app = &all.app;
    let page = app.state()["page"].clone();
    let number = |value: &Json| value.as_i64().expect("a number");
    let end = number(&page["place"][1]) - number(&page["down"]) + number(&page["high"]);
    assert!(number(&page["high"]) > number(&page["seen"]), "the page is longer than the window");
    let parts = app.asks("parts");
    let lines = parts.as_array().into_iter().flatten().filter(|p| {
        let place = |i: usize| number(&p["place"][i]);
        p["role"] == "shade" && place(2) - place(0) == 1 && place(3) == end
    });
    assert_eq!(lines.count(), 1);
}

// --- What a test may ask the program

/// Asked past `App`, which first waits for a window and takes no error for an answer.
fn answer_of(process: u32, words: &str) -> String {
    let name = format!(r"\\.\pipe\MyelinMouse.{process}");
    let pipe = until("the pipe", || std::fs::OpenOptions::new().read(true).write(true).open(&name).ok());
    (&pipe).write_all(format!("{words}\n").as_bytes()).expect("sent");
    let mut answer = String::new();
    BufReader::new(&pipe).read_line(&mut answer).expect("answered");
    answer
}

#[test]
fn features_and_the_tables_can_be_asked_for() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    assert_eq!(app.asks("parts features"), json!([]));
    app.press(VK_F1, &[]);
    until("Features", || app.features());
    let tables = app.asks("tables");
    let parts = app.asks("parts features");
    let shown: Vec<&str> = parts.as_array().into_iter().flatten().filter_map(|p| p["name"].as_str()).collect();
    let mut wanted = Vec::new();
    for section in tables["features"].as_array().expect("the sections") {
        wanted.push(section["title"].as_str().expect("a title").to_owned());
        for row in section["rows"].as_array().expect("its rows") {
            let words = |which: &str| row[which].as_str().expect("words").to_owned();
            wanted.push(format!("{}: {}", words("first"), words("text")));
        }
    }
    assert_eq!(shown, wanted);
    assert_eq!(tables["commands"][0], json!({ "name": "Refresh", "keys": "F5", "tip": "Refresh (F5)" }));
    let accents = ["dark", "light", "contrast"].map(|theme| tables["colors"][theme]["accent"].clone());
    assert_eq!(accents, ["#44D62C", "#1C7510", "#1AEBFF"]);
    assert_eq!((&tables["sizes"]["bar"], &tables["sizes"]["features"]), (&json!(41), &json!([720, 620])));
    assert!(answer_of(app.id(), "parts of everything").starts_with("error: not understood"));
}

#[test]
fn the_state_tells_what_is_written_and_what_the_mouse_holds() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let state = app.state();
    assert_eq!(
        (&state["screen"], &state["connection"], &state["theme"]),
        (&"Overview".into(), &"ready".into(), &"dark".into())
    );
    assert_eq!((&state["battery"], &state["dpi"], &state["asking"]), (&json!(41), &json!(96), &json!(false)));
    let before = state["holds"]["sensitivity.stages"].clone();
    assert_eq!(before["value"]["active"], 3, "{state:#}");
    assert!(state["holds"]["identity"].is_null(), "the serial number is nobody's business: {state:#}");
    assert_eq!(state["writing"], json!({}));

    app.slider("Sensitivity").focus();
    app.steer("stop at write");
    app.press(VK_RIGHT, &[]);
    app.steer("stopped");
    let state = app.state();
    assert_eq!(state["writing"]["sensitivity.stages"]["value"]["stages"][2]["x"], 1650);
    assert_eq!(state["holds"]["sensitivity.stages"], before, "the mouse does not hold it yet");
    assert_eq!(state["keyboard"], json!({ "window": "page", "id": "dpi", "name": "Sensitivity", "shown": true }));
    app.steer("go");
    until_so("it is said", || app.pretend(Pretend::Notices) == 1);
    let state = app.state();
    assert_eq!(state["writing"], json!({}));
    assert_eq!(state["holds"]["sensitivity.stages"]["value"]["stages"][2]["x"], 1650);
    let message = &state["messages"][0];
    assert_eq!((&message["text"], &message["button"]), (&"Stage 3 set to 1650 DPI".into(), &"Undo".into()));
    assert_eq!((&message["setting"], &message["stage"]), (&"sensitivity.stages".into(), &json!(3)));
}

/// What `frame/pretend.rs` does with these numbers.
const PRETEND: u32 = WM_APP + 3;
const FAILED: usize = 7;
const OWN_SETTINGS: usize = 20;
const GIVEN: usize = 21;

#[test]
fn the_tray_hears_afterwards_of_what_came_in_the_middle_of_a_change() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    // SAFETY: the name is a literal with a zero at its end.
    let new_taskbar = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let given = || [WM_SETTINGCHANGE, new_taskbar].map(|m| send(app.hidden, PRETEND, GIVEN, m as isize));
    let [colors, _] = given();
    app.pretend(Pretend::InTheMiddle(false));
    let after = given();
    assert!(after[0] > colors, "that something of Windows changed: {after:?}, before {colors}");
    assert_eq!(after[1], 1, "that the taskbar is a new one");
}

// --- "Also on this mouse"

/// What stands on the page from the heading of the section on.
fn also_there(app: &App) -> Vec<Json> {
    let page = app.parts().into_iter().filter(|part| part["window"] == "page");
    page.skip_while(|part| part["name"] != "Also on this mouse").collect()
}

/// What each of them is: its role, its name, what it shows, and whether it can be used.
fn told_of(parts: &[Json]) -> Vec<(String, String, String, bool)> {
    let text = |part: &Json, key: &str| part[key].as_str().unwrap_or_default().to_owned();
    let shows = |part: &Json| match (&part["ticked"], &part["chosen"]) {
        (Json::Bool(ticked), _) => if *ticked { "ticked" } else { "not ticked" }.into(),
        (_, Json::Bool(true)) => "chosen".into(),
        _ => text(part, "value"),
    };
    let all = parts.iter().map(|p| (text(p, "role"), text(p, "name"), shows(p), p["enabled"] == true));
    // The lines from the top down, each from the left, as a person reads them.
    let mut all: Vec<_> = parts.iter().map(|p| (p["place"][1].as_i64(), p["place"][0].as_i64())).zip(all).collect();
    all.sort_by_key(|(place, _)| *place);
    all.into_iter().map(|(_, told)| told).collect()
}

const FAR: &str = "Only through the receiver. The mouse is on Bluetooth, which doesn't reach this setting.";

#[test]
fn a_setting_only_one_mouse_has_is_shown_by_its_kind_on_the_screen_of_its_name() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    const SCREENS: [&str; 6] = ["Overview", "Performance", "Buttons", "Lighting", "Power", "Device"];
    for screen in SCREENS {
        app.go_to(screen);
        assert!(also_there(&app).is_empty(), "the verified mouse has none on {screen}");
    }
    send(app.hidden, PRETEND, OWN_SETTINGS, 0);
    let has = |all: &[(String, String, String, bool)], role: &str, name: &str, shows: &str, usable: bool| {
        let wanted = (role.to_owned(), name.to_owned(), shows.to_owned(), usable);
        assert_eq!(all.iter().filter(|one| **one == wanted).count(), 1, "{wanted:?} in {all:#?}");
    };
    for screen in SCREENS {
        app.go_to(screen);
        let parts = also_there(&app);
        let all = told_of(&parts);
        let controls = parts.iter().filter(|p| p["stop"] == true).count();
        match screen {
            "Overview" => assert!(parts.is_empty(), "no name belongs there: {all:#?}"),
            "Performance" => {
                has(&all, "group", "performance.debounce", "", true);
                has(&all, "choice", "2 Hz", "", true);
                has(&all, "choice", "4 Hz", "chosen", true);
                has(&all, "group", "performance.filter", "", true);
                has(&all, "choice", "3000 Hz", "chosen", true);
                has(&all, "choice", "20000 Hz", "", true);
                assert_eq!(all.iter().filter(|one| one.0 == "choice").count(), 3 + 20);
                assert_eq!(controls, 2, "Tab stops once at each");
            }
            "Buttons" => {
                has(&all, "check", "buttons.wake_on_lift", "ticked", true);
                assert_eq!((all.len(), controls), (2, 1));
            }
            "Lighting" => {
                has(&all, "slider", "lighting.logo.brightness", "60%", true);
                has(&all, "field", "lighting.logo.brightness, %", "60", true);
                has(&all, "words", "0% to 100%", "", true);
            }
            "Power" => {
                has(&all, "slider", "power.wake_time", "30 s", true);
                has(&all, "field", "power.wake_time, min", "0.5", true);
                has(&all, "words", "5 s to 2 min", "", true);
                let words: Vec<&str> = all.iter().map(|one| one.1.as_str()).collect();
                assert!(words.ends_with(&["power.charging_cycles", "112"]), "to be read, in one line: {words:?}");
                assert_eq!(controls, 2, "nothing to use beside a value to read");
            }
            _ => {
                has(&all, "slider", "tilt_wheel_speed", "5", true);
                has(&all, "words", "lift_height", "", true);
                has(&all, "words", "Unknown", "", true);
                has(&all, "check", "channel", "not ticked", false);
                has(&all, "words", FAR, "", true);
                let grey = parts.iter().find(|p| p["name"] == "channel").expect("it");
                assert_eq!((&grey["help"], &grey["stop"]), (&json!(FAR), &json!(false)), "why it is grey");
                assert_eq!(controls, 2);
            }
        }
        Picture::of(app.window, false).keep(&format!("also-{screen}"));
    }
    // As narrow as the window can be, everything still has room.
    // SAFETY: only numbers are passed.
    unsafe { SetWindowPos(app.window, None, 0, 0, 1, 1, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) }.expect("small");
    app.settle();
    for screen in &SCREENS[1..] {
        app.go_to(screen);
        let page = place(app.page());
        let parts = also_there(&app);
        let places: Vec<[i64; 4]> = parts
            .iter()
            .filter(|p| p["role"] != "group")
            .map(|p| [0, 1, 2, 3].map(|i| p["place"][i].as_i64().expect("a number")))
            .collect();
        for (n, a) in places.iter().enumerate() {
            assert!(a[0] >= i64::from(page.left) && a[2] <= i64::from(page.right), "{screen}: in sight: {}", parts[n]);
            // Joined choices share an edge.
            let over = |b: &[i64; 4]| a[0] + 1 < b[2] && b[0] + 1 < a[2] && a[1] < b[3] && b[1] < a[3];
            assert!(!places[n + 1..].iter().any(over), "{screen}: lies over another: {}", parts[n]);
        }
        Picture::of(app.window, false).keep(&format!("also-{screen}-small"));
    }
}

/// The recorded mouse has none of them, so it says no to each: which setting that was shows that the right one was asked
/// for. What is written for each kind is looked at in `screens/also.rs`.
#[test]
fn each_of_them_is_written_when_it_is_used() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    send(app.hidden, PRETEND, OWN_SETTINGS, 0);
    // The only message, which names this setting.
    let refused = |setting: &str| {
        until_so(setting, || !app.messages().is_empty());
        let messages = app.messages();
        let [message] = messages.as_slice() else { panic!("not one message: {messages:#?}") };
        assert!(message.starts_with(&format!("Couldn't change {setting}. ")), "{message}");
        app.message(message)
    };
    let close = |message: Part| {
        message.button("Close").click();
        assert_eq!(app.messages(), [""; 0]);
    };
    for (screen, role, name, setting) in [
        ("Performance", "choice", "8 Hz", "performance.debounce"),
        ("Performance", "choice", "7000 Hz", "performance.filter"),
        ("Buttons", "check", "buttons.wake_on_lift", "buttons.wake_on_lift"),
        ("Lighting", "slider", "lighting.logo.brightness", "lighting.logo.brightness"),
        ("Power", "slider", "power.wake_time", "power.wake_time"),
        ("Device", "slider", "tilt_wheel_speed", "tilt_wheel_speed"),
    ] {
        app.go_to(screen);
        // From a message the keyboard goes back to the setting: to the one of its choices that the mouse holds. It holds
        // already what is tried again, and is asked for it all the same.
        send(app.hidden, PRETEND, FAILED, if setting == "performance.filter" { 2 } else { 1 });
        refused(setting).button("Try again").click();
        let on = match setting {
            "performance.debounce" => "also.performance.debounce.1".to_owned(),
            "performance.filter" => "also.performance.filter.2".to_owned(),
            _ => format!("also.{setting}"),
        };
        assert_eq!(app.state()["keyboard"]["id"], json!(on));
        close(refused(setting));

        let used = app.part(role, name);
        let (x, y) = middle(used.corners());
        // Beside the middle, where the number of one of them is already.
        app.click(app.page(), if role == "slider" { x + 90 } else { x }, y);
        close(refused(setting));
    }
    // What is typed. The same number again is no change.
    app.go_to("Power");
    let field = app.field("power.wake_time, min");
    for (typed, is_written) in [("0.5 min", false), ("1.5", true)] {
        field.enter(typed);
        if is_written {
            close(refused("power.wake_time"));
        } else {
            assert_eq!(app.messages(), [""; 0]);
        }
        assert_eq!(field.text(), "0.5", "it shows what holds");
    }
}

/// Whoever asks as soon as there is a pipe waits for the windows instead of being told nothing.
#[test]
fn it_answers_from_its_first_moment() {
    hidden();
    let home = Home::new();
    let process = start_with(&home, &["--quiet"], "");
    let first: Json = serde_json::from_str(&answer_of(process.id(), "state")).expect("a state");
    assert!(first["connection"].is_string(), "{first:#}");
    App::of(process);
}

// --- The frame and the model

const KEEP: &str = "Keep Myelin Mouse in the tray";
const UNDO_ALL: &str = "Undo all changes";

#[test]
fn undo_all_changes_asks_first_and_then_puts_everything_back() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    assert_eq!(app.state()["undo_all"], Json::Null, "nothing was changed");
    let before = app.steer("holds 04/86");
    app.slider("Sensitivity").focus();
    app.press(VK_RIGHT, &[]);
    until_so("it is said", || app.pretend(Pretend::Notices) == 1);
    let changed = app.steer("holds 04/86");
    assert_ne!(changed, before);
    let question = app.state()["undo_all"].as_str().expect("a question").to_owned();
    assert!(question.contains("1600") && question.contains("1650"), "{question}");

    app.button("Menu").menu().choose(&["Undo all changes..."]);
    let question = app.question();
    thread::sleep(Duration::from_millis(300)); // for the picture: it draws itself a little later
    Picture::of(app.dialog().expect("the question"), true).keep("undo-all");
    assert_eq!(app.state()["asking"], true);
    question.cancel();
    assert_eq!(app.steer("holds 04/86"), changed, "Cancel changes nothing");

    app.button("Menu").menu().choose(&["Undo all changes..."]);
    app.question().answer(UNDO_ALL);
    until_so("all is back", || app.steer("holds 04/86") == before);
    until_so("one message tells it", || {
        let messages = app.messages();
        messages.len() == 1 && messages[0].starts_with("Every setting is back as it was at ")
    });
    until_so("nothing is left to undo", || app.state()["undo_all"].is_null());
}

/// The model asks back when something needs the tray, and gets the answer whoever began.
#[test]
fn the_tray_is_kept_and_let_go_through_the_model() {
    hidden();
    let home = Home::new();
    home.remember("keep_in_tray = no\r\n");
    let app = App::start(&home, &[]);
    let tray = || app.state()["settings"]["tray"] == true;
    app.button("Menu").menu().choose(&[KEEP]);
    assert!(tray() && app.dialog().is_none(), "nothing needs an answer");
    app.button("Menu").menu().choose(&[KEEP]);
    assert!(!tray());
    drop(app);

    home.remember("keep_in_tray = yes\r\nlow_battery = yes\r\n");
    let mut app = App::start(&home, &[]);
    let settings = || app.state()["settings"].clone();
    app.button("Menu").menu().choose(&[KEEP]);
    app.question().cancel();
    assert_eq!((&settings()["tray"], &settings()["low_battery"]), (&json!(true), &json!(true)), "Cancel");
    app.button("Menu").menu().choose(&[KEEP]);
    app.question().answer("Switch them off");
    assert_eq!((&settings()["tray"], &settings()["low_battery"]), (&json!(false), &json!(false)), "both together");
    app.button("Menu").menu().choose(&[KEEP]);
    post(app.window, WM_CLOSE, 0, 0);
    until_so("the window is gone", || app.main_window().is_none());
    assert!(!app.has_ended(), "it stays in the tray");
    let state = app.state();
    assert_eq!((&state["open"], &state["settings"]["tray"]), (&json!(false), &json!(true)));
}

/// The tray asks also while no window is open, and hears the answer.
#[test]
fn a_question_of_the_tray_is_answered_without_a_window() {
    hidden();
    let home = Home::new();
    home.remember("keep_in_tray = yes\r\nlow_battery = yes\r\n");
    let process = start_with(&home, &["--tray"], "");
    let app = App::in_the_tray(process);
    let settings = || {
        let settings = app.state()["settings"].clone();
        (settings["tray"].clone(), settings["low_battery"].clone())
    };
    let ask = || {
        app.pretend(Pretend::TrayMenu(900, 500));
        Menu::opened(&app).choose(&[KEEP]);
        until("the question", || app.dialog());
        assert!(app.main_window().is_none(), "no window is open");
    };
    assert_eq!(settings(), (json!(true), json!(true)));
    let before = std::fs::read_to_string(home.settings()).expect("the settings");
    ask();
    app.question().cancel();
    assert_eq!(settings(), (json!(true), json!(true)), "Cancel changes nothing");
    assert_eq!(std::fs::read_to_string(home.settings()).expect("the settings"), before);
    ask();
    app.question().answer("Switch them off");
    assert_eq!(settings(), (json!(false), json!(false)), "the first button does it");
    assert_eq!(app.state()["open"], false);
}

#[test]
fn every_screen_has_its_row_before_the_first_mouse_is_found() {
    hidden();
    let home = Home::new();
    let app = App::of(start_with(&home, &["--quiet"], "unplugged"));
    let rows = || app.list("Screens").choices().len();
    until_so("it was looked for", || app.state()["connection"] == "no mouse");
    assert_eq!(rows(), 6);
    app.steer("receiver");
    send(app.hidden, WM_DEVICECHANGE, 7, 0);
    until_so("the mouse", || app.is_read());
    assert_eq!(rows(), 6);
    app.steer("unplugged");
    send(app.hidden, WM_DEVICECHANGE, 7, 0);
    until_so("it is gone", || app.state()["connection"] == "no mouse");
    assert_eq!(rows(), 6, "it keeps the screens it had");
}

#[test]
fn what_was_changed_in_windows_is_seen_when_the_window_comes_to_the_front() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    let was = app.state()["pointer_precision"].as_bool().expect("on or off");
    app.steer(if was { "precision off" } else { "precision on" });
    send(app.window, WM_ACTIVATE, WA_ACTIVE as usize, 0);
    app.settle();
    assert_eq!(app.state()["pointer_precision"], !was);
}

// --- To be looked at

#[test]
fn pictures() {
    let all = All::open();
    let app = &all.app;
    let page = |part: usize| {
        send(app.page(), WM_VSCROLL, SB_TOP.0 as usize, 0);
        for _ in 0..part {
            send(app.page(), WM_VSCROLL, SB_PAGEDOWN.0 as usize, 0);
        }
        app.settle();
    };
    for (theme, name) in [(Pretend::Dark, "dark"), (Pretend::Light, "light"), (Pretend::Contrast, "contrast")] {
        app.pretend(theme);
        for part in 0..3 {
            page(part);
            Picture::of(app.window, false).keep(&format!("all-{name}-{part}"));
        }
        app.pretend(Pretend::Connection(Connection::Lost));
        page(1);
        Picture::of(app.window, false).keep(&format!("lost-{name}"));
        app.pretend(Pretend::Connection(Connection::Ready));
    }
    app.pretend(Pretend::Dark);
    for dpi in [120, 144, 192] {
        app.pretend(Pretend::Scale(dpi));
        for part in 0..3 {
            page(part);
            Picture::of(app.window, false).keep(&format!("scale-{dpi}-{part}"));
        }
        send(app.page(), WM_VSCROLL, SB_BOTTOM.0 as usize, 0);
        app.settle();
        Picture::of(app.window, false).keep(&format!("scale-{dpi}-end"));
    }
}

/// The longest shortcut there is, and a window with the least room: no word lies over another or goes on outside.
#[test]
fn what_is_long_has_its_room_in_the_smallest_window_too() {
    hidden();
    let home = Home::new();
    let outside: Vec<_> = ["04", "05"].map(|n| format!("hold 02/8C:{n} 0202CF46000000")).into();
    let app = App::on_outside(&home, "Buttons", &outside.join(";"));
    let labels = app.parts().into_iter().filter(|p| p["role"] == "row" && p["window"] == "page");
    let places: Vec<Vec<i64>> = labels
        .map(|p| p["place"].as_array().expect("a place").iter().map(|n| n.as_i64().expect("a number")).collect())
        .collect();
    assert!(places.len() >= 9, "{places:?}");
    for (n, one) in places.iter().enumerate() {
        for other in &places[n + 1..] {
            let apart = one[2] <= other[0] || other[2] <= one[0] || one[3] <= other[1] || other[3] <= one[1];
            assert!(apart, "{one:?} and {other:?}");
        }
    }
    Picture::of(app.window, false).keep("long-buttons");

    // Only where the screen has no room for it, a window is narrower than its smallest size.
    let high = |app: &App| {
        let parts = app.parts();
        let place = &parts.iter().find(|p| p["id"] == "sentence").expect("the sentence")["place"];
        place[3].as_i64().expect("a number") - place[1].as_i64().expect("a number")
    };
    app.pretend(Pretend::Scale(288));
    // SAFETY: only numbers are passed.
    unsafe { SetWindowPos(app.window, None, 0, 0, 1000, 640, SWP_NOZORDER | SWP_NOACTIVATE) }.expect("another size");
    app.go_to("Device");
    assert_eq!(high(&app), 159, "two lines");
    Picture::of(app.window, false).keep("long-device");
    app.go_to("Overview");
    assert_eq!(high(&app), 120, "one");
    app.settle();
    Picture::of(app.window, false).keep("long-overview");
    send(app.page(), WM_VSCROLL, SB_BOTTOM.0 as usize, 0);
    app.settle();
    Picture::of(app.window, false).keep("long-overview-end");
}

#[test]
fn the_words_of_a_grey_field_are_as_grey_as_its_box() {
    const OFF: u32 = 0x5C6169;
    const MUTED: u32 = 0x9198A1;
    hidden();
    let home = Home::new();
    let app = App::on_outside(&home, "Power", "");
    let picture = Picture::of(app.window, false);
    picture.keep("grey-field");
    let corner = inside(app.window);
    let parts = app.parts();
    let count = |name: &str, color: u32| {
        let part = parts.iter().find(|p| p["role"] == "words" && p["name"] == name).expect("the words");
        let [left, top, right, bottom] = place_of(part);
        let (across, down) = (left - corner.left..right - corner.left, top - corner.top..bottom - corner.top);
        down.flat_map(|y| across.clone().map(move |x| (x, y))).filter(|&(x, y)| picture.at(x, y) == color).count()
    };
    assert!(count("Notify me at", OFF) > 20 && count("Notify me at", MUTED) == 0);
    assert!(count("%", OFF) == 0, "only the words of the field");
}

/// A small sign has the color of the words beside it: every pixel lies between that and the ground, in all of its parts.
#[test]
fn a_small_sign_has_no_colored_edges() {
    const GROUND: u32 = 0x1E1F22;
    const TEXT: u32 = 0xDADDE2;
    let all = All::open();
    all.app.pretend(Pretend::Dark);
    let corner = inside(all.app.window);
    let [left, top, right, bottom] = place_of(&all.button("Show more").told());
    let picture = Picture::of(all.app.window, false);
    picture.keep("small-sign");
    let mut drawn = 0;
    for y in top - corner.top..bottom - corner.top {
        for x in left - corner.left..right - corner.left {
            let shares = [16, 8, 0].map(|part| {
                let of = |rgb: u32| f64::from(rgb >> part & 0xFF);
                (of(picture.at(x, y)) - of(GROUND)) / (of(TEXT) - of(GROUND))
            });
            drawn += i32::from(shares[0] > 0.2);
            let apart = shares.iter().fold(0.0, |most: f64, one| most.max((one - shares[0]).abs()));
            assert!(apart < 0.08, "{:06X} at {x}, {y}", picture.at(x, y));
        }
    }
    assert!(drawn > 8, "it is there: {drawn}");
}
