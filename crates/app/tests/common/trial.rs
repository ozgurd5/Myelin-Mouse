//! What the trial does with the program: the same on the real mouse and, in its rehearsal, on the recorded one.
//!
//! It is for what only a real mouse can show: that it takes every kind of value the program writes, up to the ends of
//! each, and holds it; and that it falls asleep and wakes. How the screens behave is tried on the recorded mouse, in
//! the file of each. It takes the mouse as it finds it, so it asks what is there before it changes it.
//!
//! The program of a trial has no recorded mouse in it, and does not tell when it has dealt with everything. So every
//! step waits for what comes of it.

use std::os::windows::io::{AsHandle as _, AsRawHandle as _};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde_json::{json, Value as Json};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::Threading::TerminateProcess;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::{GetMenuState, HMENU, MF_BYPOSITION, MF_HILITE, WM_KEYDOWN};

use super::menu::Menu;
use super::parts::{wait_only, Part};
use super::{post, send, text, App};

/// Over Bluetooth a first change can take long: everything is read and saved before it.
const PATIENCE: Duration = Duration::from_secs(60);
/// A mouse that sleeps after a minute, and a program that asks it something once a minute.
const UNTIL_ASLEEP: Duration = Duration::from_secs(240);

/// The longest that everything may take for which nobody is needed. The mouse falls asleep 15 minutes after it was moved
/// last, and has to be put back before that.
pub const BY_ITSELF: Duration = Duration::from_secs(600);
/// What somebody beside the mouse adds to it: that it falls asleep, and that it wakes. It is moved at its beginning.
pub const WITH_HANDS: Duration = UNTIL_ASLEEP.saturating_mul(2);

const STAGES: &str = "sensitivity.stages";
const CURRENT: &str = "sensitivity.current";
const RATE: &str = "report_rate";
const EFFECT: &str = "lighting.wheel.effect";
const BRIGHTNESS: &str = "lighting.wheel.brightness";
const SLEEP: &str = "power.sleep";
const LOW_POWER: &str = "power.low_power";
const BATTERY: &str = "battery";

const MOUSE: &str = "Mouse button";
const KEY: &str = "Keyboard key or shortcut";
const MEDIA: &str = "Media and apps";
const NOTHING: &str = "Nothing";
const HYPERSHIFT: &str = "HyperShift";

/// What is asked of whoever sits beside the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    MoveThenLetLie,
    LeaveAlone,
    Move,
}

impl Hand {
    pub fn words(self) -> &'static str {
        match self {
            Self::MoveThenLetLie => "NOW: move the mouse for five seconds, then let it lie and take your hand away.",
            Self::LeaveAlone => "Leave it alone. It falls asleep after a minute; this takes up to four.",
            Self::Move => "NOW: move the mouse until this goes on.",
        }
    }
}

/// Changes one setting after the other and takes each back, then changes several and takes all back at once.
/// `say` is told what comes next. With `hand` it also lets the mouse fall asleep, which needs somebody beside it.
pub fn on(app: &App, say: &dyn Fn(&str), hand: Option<&dyn Fn(Hand)>) {
    wait_only(PATIENCE);
    until_ready(app);
    let in_time = end_unless_dropped(app, BY_ITSELF);
    let trial = Trial { app, began: app.state()["holds"].clone() };
    let steps: [(&str, &dyn Fn()); 7] = [
        ("what the mouse is", &|| trial.it_says_what_it_is()),
        ("the sensitivity stages", &|| trial.sensitivity()),
        ("the report rate", &|| trial.report_rate()),
        ("the buttons and the wheel", &|| trial.buttons()),
        ("the light", &|| trial.light()),
        ("the sleep timer and the low power mode", &|| trial.power()),
        ("undo all changes", &|| trial.everything_goes_back_at_once()),
    ];
    for (name, step) in steps {
        say(name);
        step();
    }
    drop(in_time);
    if let Some(hand) = hand {
        say("asleep and awake");
        trial.it_sleeps_and_wakes(hand);
    }
}

/// Ends the program after this time, also when it hangs, unless what is given back was dropped before.
pub fn end_unless_dropped(app: &App, longest: Duration) -> Sender<()> {
    let process = app.process.as_handle().try_clone_to_owned().expect("its handle");
    let (kept, dropped) = channel();
    std::thread::spawn(move || {
        if dropped.recv_timeout(longest) == Err(RecvTimeoutError::Timeout) {
            // SAFETY: the handle is this thread's own, and open until it ends.
            let _ = unsafe { TerminateProcess(HANDLE(process.as_raw_handle()), 1) };
        }
    });
    kept
}

#[track_caller]
fn within(patience: Duration, what: &str, mut is_so: impl FnMut() -> bool) {
    let end = Instant::now() + patience;
    while !is_so() {
        assert!(Instant::now() < end, "waited in vain: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Everything is read from the mouse. The program shows its first values long before, and a battery that is not measured
/// yet comes later still.
#[track_caller]
fn until_ready(app: &App) {
    let end = Instant::now() + PATIENCE;
    loop {
        let state = app.state();
        let (connection, battery) = (&state["connection"], &state["battery"]);
        let is_still = state["writing"].as_object().is_some_and(serde_json::Map::is_empty);
        if connection == "ready" && !battery.is_null() && is_still {
            return;
        }
        assert!(Instant::now() < end, "waited in vain for the mouse: {connection}, its battery at {battery}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The same for what stands in a field, and a failure says what did.
#[track_caller]
fn shows(field: &Part, wanted: &str) {
    let end = Instant::now() + PATIENCE;
    loop {
        let now = field.text();
        if now == wanted {
            return;
        }
        assert!(Instant::now() < end, "waited in vain for {wanted:?} in {field:?}: {now:?} stands there");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The row of the open menu that is lit, from 0.
pub fn lit_row(app: &App, menu: &Menu) -> Option<usize> {
    const MN_GETHMENU: u32 = 0x01E1;
    let handle = HMENU(send(app.menu()?, MN_GETHMENU, 0, 0) as *mut _);
    (0..menu.rows().len()).find(|&at| {
        // SAFETY: only numbers are passed, and Windows knows whether there is such a menu.
        let state = unsafe { GetMenuState(handle, at as u32, MF_BYPOSITION) };
        state != u32::MAX && state & MF_HILITE.0 != 0
    })
}

/// Takes a row of the open menu. `Menu::choose` counts on a program that tells when it has dealt with a key; here every
/// arrow is waited for by looking which row is lit. It may be another one than the arrows lit, as a pointer that lies
/// over the menu lights one too.
#[track_caller]
pub fn take_row(app: &App, menu: &Menu, text: &str) {
    let rows = menu.rows();
    let wanted = rows.iter().position(|row| row.text == text).unwrap_or_else(|| panic!("no {text:?} in {rows:#?}"));
    let window = app.menu().expect("the menu");
    let press = |key: VIRTUAL_KEY| post(window, WM_KEYDOWN, key.0 as usize, 1);
    for _ in 0..3 * rows.len() {
        let before = lit_row(app, menu);
        if before == Some(wanted) {
            break;
        }
        press(VK_DOWN);
        within(PATIENCE, "the arrow goes on in the menu", || {
            assert!(app.menu().is_some(), "the menu closed before {text:?} was taken");
            lit_row(app, menu) != before
        });
    }
    assert_eq!(lit_row(app, menu), Some(wanted), "the row that is lit, for {text:?}");
    press(VK_RETURN);
    within(PATIENCE, "the menu closed", || app.menu().is_none());
}

/// A failure lists what stands on the page, and on Device that is the serial number too.
pub fn without_serial(text: &str) -> String {
    let lines = text.lines().map(|line| match line.split_once("Serial number: ") {
        Some((before, _)) => format!("{before}Serial number: ...\""),
        None => line.to_owned(),
    });
    lines.collect::<Vec<_>>().join("\n")
}

struct Trial<'a> {
    app: &'a App,
    /// Every value as the trial found it.
    began: Json,
}

impl Trial<'_> {
    #[track_caller]
    fn holds(&self, setting: &str) -> Json {
        self.app.state()["holds"][setting]["value"].clone()
    }

    /// Whether this can be written over the present connection.
    fn is_reached(&self, setting: &str) -> bool {
        let state = self.app.state();
        let none = state["mouse"]["unreachable"].as_array().expect("what is not reached").iter().all(|s| s != setting);
        none && !state["holds"][setting].is_null()
    }

    /// Does this, and waits until the mouse gave the new value back.
    #[track_caller]
    fn change(&self, setting: &str, what: &str, act: impl FnOnce(), is_so: impl Fn(&Json) -> bool) {
        act();
        let is_so = || {
            if let Some(failed) = self.failure() {
                panic!("{setting}: {what}: {failed}");
            }
            // Taking away scrolling or HyperShift is asked about.
            if self.app.dialog().is_some() {
                let question = self.app.question();
                let yes = question.buttons().first().expect("its buttons").clone();
                question.answer(&yes);
            }
            let state = self.app.state();
            state["writing"].as_object().is_some_and(|all| all.is_empty()) && is_so(&state["holds"][setting]["value"])
        };
        let end = Instant::now() + PATIENCE;
        while !is_so() {
            assert!(Instant::now() < end, "waited in vain: {setting}: {what}. {}", self.stands(setting));
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Why a change may not have come: a number that still stands in its field was not taken.
    fn stands(&self, setting: &str) -> String {
        let state = self.app.state();
        let parts = self.app.parts();
        let fields = parts.iter().filter_map(|part| {
            let window = HWND(part["field"].as_u64()? as *mut _);
            Some(format!("{}: {:?}", part["name"].as_str()?, text(window)))
        });
        let fields = fields.collect::<Vec<_>>().join(", ");
        let holds = &state["holds"][setting]["value"];
        format!("The mouse holds {holds}; being written: {}; in the fields: {fields}", state["writing"])
    }

    fn failure(&self) -> Option<String> {
        let state = self.app.state();
        let all = state["messages"].as_array().expect("the messages");
        all.iter().find(|message| message["kind"] == "failed").map(|message| message["text"].to_string())
    }

    /// A change that is taken back with the button beside its message.
    #[track_caller]
    fn change_and_undo(&self, setting: &str, what: &str, act: impl FnOnce(), is_so: impl Fn(&Json) -> bool) {
        let was = self.holds(setting);
        assert!(!is_so(&was), "{setting} is {what} already");
        self.change(setting, what, act, is_so);
        self.change(setting, "undone", || self.app.button("Undo").click(), |now| *now == was);
    }

    // --- The steps

    fn it_says_what_it_is(&self) {
        let state = self.app.state();
        assert!(state["battery"].as_i64().is_some_and(|percent| (1..=100).contains(&percent)), "{}", state["battery"]);
        self.app.go_to("Device");
        let over = if state["mouse"]["over"] == "bluetooth" { "Bluetooth" } else { "USB receiver" };
        within(PATIENCE, "its connection is told", || self.app.says(&format!("Connection: {over}")));
        for known in ["Serial number", "Firmware"] {
            assert!(!self.app.says(&format!("{known}: Unknown")), "{known} was not read");
        }
    }

    /// The box of a stage; a mouse with two values in one shows both.
    fn box_of(&self, stage: usize, direction: &str) -> Part<'_> {
        let names = [format!("Stage {stage}, DPI"), format!("Stage {stage}, {direction}, DPI")];
        let mut there = None;
        within(PATIENCE, "the box of the stage", || {
            there = names.iter().find(|name| self.app.has("field", name));
            there.is_some()
        });
        self.app.field(there.expect("it is there"))
    }

    fn sensitivity(&self) {
        let app = self.app;
        app.go_to("Performance");
        let (first, stages) = {
            let held = self.holds(STAGES);
            (held["stages"][0].clone(), held["stages"].as_array().expect("the stages").len())
        };
        for end in [100, 18000] {
            if first["x"] != end {
                let is_so = |now: &Json| now["stages"][0]["x"] == end;
                let what = format!("a stage of {end} DPI");
                self.change_and_undo(STAGES, &what, || self.box_of(1, "horizontal").enter(&end.to_string()), is_so);
            }
        }
        // One direction alone, with a number that is on no step of the slider.
        let separate = app.check("Separate horizontal and vertical");
        if !separate.is_ticked() {
            separate.click();
        }
        let apart = if first["y"] == 1234 { 1235 } else { 1234 };
        let is_so = |now: &Json| now["stages"][0]["y"] == apart && now["stages"][0]["x"] == first["x"];
        let type_it = || app.field("Stage 1, vertical, DPI").enter(&apart.to_string());
        self.change_and_undo(STAGES, "two values in one stage", type_it, is_so);

        let count = |now: &Json| now["stages"].as_array().map_or(0, Vec::len);
        if stages > 1 {
            let active = self.holds(STAGES)["active"].as_u64().unwrap_or(0);
            let other = if active == 1 { 2 } else { 1 };
            let values = self.holds(STAGES)["stages"][other as usize - 1].clone();
            let choose = || app.group("Active stage").choose(&format!("Stage {other}"));
            self.change(STAGES, "another active stage", choose, |now| now["active"] == other);
            within(PATIENCE, "the pointer has its speed", || self.holds(CURRENT) == values);
            let was = &self.began[STAGES]["value"];
            self.change(STAGES, "undone", || app.button("Undo").click(), |now| now == was);
            let remove = || app.button("Remove stage 1").click();
            self.change_and_undo(STAGES, "one stage less", remove, |now| count(now) == stages - 1);
        }
        if stages < 5 {
            let add = || app.button("Add stage").click();
            self.change_and_undo(STAGES, "one stage more", add, |now| count(now) == stages + 1);
        }
    }

    fn report_rate(&self) {
        let group = self.app.group("Report rate");
        if !self.is_reached(RATE) {
            assert!(group.is_grey(), "it is not reached and can be chosen");
            return;
        }
        for (hz, name) in [(125, "125 Hz, every 8 ms"), (500, "500 Hz, every 2 ms"), (1000, "1000 Hz, every 1 ms")] {
            if self.holds(RATE) != hz {
                self.change_and_undo(RATE, name, || group.choose(name), |now| *now == hz);
            }
        }
    }

    /// Every control but the left button takes something else, and among them they take every kind there is.
    fn buttons(&self) {
        let app = self.app;
        app.go_to("Buttons");
        // The second is for a control that does the first already.
        let given = [
            ("Right button", "right", [(MOUSE, "Back"), (MOUSE, "Forward")]),
            ("Wheel click", "wheel_click", [(MOUSE, "Forward"), (MOUSE, "Back")]),
            ("Wheel up", "wheel_up", [(MEDIA, "Volume up"), (MEDIA, "Mute")]),
            ("Wheel down", "wheel_down", [(NOTHING, NOTHING), (MEDIA, "Mute")]),
            ("Thumb button, front", "thumb_front", [(NOTHING, NOTHING), (MEDIA, "Mute")]),
            ("Thumb button, back", "thumb_back", [(MEDIA, "Mute"), (MEDIA, "Play / pause")]),
            ("HyperShift button", "hypershift", [(HYPERSHIFT, HYPERSHIFT), (MOUSE, "Back")]),
            ("Top button", "top", [(KEY, "Ctrl+F13"), (KEY, "Ctrl+F14")]),
        ];
        for (control, id, choices) in given {
            let setting = format!("buttons.{id}");
            let was = self.holds(&setting);
            let label = app.list("Controls of the mouse").choice_beginning(&format!("{control}: "));
            let does = |action: &str| label.name() == format!("{control}: {action}");
            let (kind, action) = choices.into_iter().find(|(_, action)| !does(action)).expect("it does only one");
            label.click();
            within(PATIENCE, "its panel", || label.is_chosen() && app.has("heading", control));
            let act = || self.give(kind, action);
            self.change(&setting, action, act, |now| *now != was);
            within(PATIENCE, "its label says it", || does(action));
            self.change(&setting, "undone", || app.button("Undo").click(), |now| *now == was);
        }
    }

    fn give(&self, kind: &str, action: &str) {
        let app = self.app;
        app.list("Kind of action").choose(kind);
        match kind {
            NOTHING => app.button("Set it to do nothing").click(),
            HYPERSHIFT => {}
            KEY => {
                let recorder = app.recorder("Key or shortcut");
                recorder.click();
                app.stroke(VK_CONTROL, 0x1D, true);
                shows(&recorder, "Ctrl");
                app.stroke(VK_CONTROL, 0x1D, false);
                let key = action.split_once('+').expect("a shortcut").1;
                take_row(app, &app.drop_down("Other keys").menu(), key);
                shows(&recorder, action);
                app.button("Use this key").click();
            }
            _ => app.group(kind).choose(action),
        }
    }

    /// Nothing here is taken back: that is left to the last step.
    fn light(&self) {
        let app = self.app;
        app.go_to("Lighting");
        let group = app.group("Effect");
        for effect in ["Off", "Spectrum", "Wave", "Breathing", "Static", "Reactive"] {
            if group.chosen().as_deref() != Some(effect) {
                let id = effect.to_lowercase();
                self.change(EFFECT, effect, || group.choose(effect), |now| now["effect"] == id.as_str());
            }
        }
        for speed in ["1", "2", "3", "4"] {
            if app.group("Speed").chosen().as_deref() != Some(speed) {
                let was = self.holds(EFFECT);
                self.change(EFFECT, "another speed", || app.group("Speed").choose(speed), |now| *now != was);
            }
        }
        for color in ["#010203", "#FFFFFF"] {
            let was = self.holds(EFFECT);
            self.change(EFFECT, color, || app.field("Color value").enter(color), |now| *now != was);
        }
        self.change_and_undo(EFFECT, "Static", || group.choose("Static"), |now| now["effect"] == "static");
        let half = if self.holds(BRIGHTNESS) == 128 { ("60", 153) } else { ("50", 128) };
        for (percent, level) in [("0", 0), ("100", 255), half] {
            if self.holds(BRIGHTNESS) != level {
                let type_it = || app.field("Brightness, %").enter(percent);
                self.change(BRIGHTNESS, &format!("{percent}%"), type_it, |now| *now == level);
            }
        }
    }

    /// One minute is left to the step with somebody beside the mouse: one that lay still for longer falls asleep the
    /// moment it is told.
    fn power(&self) {
        let app = self.app;
        app.go_to("Power");
        if self.is_reached(SLEEP) {
            self.sleep_after("14.5", 870);
        }
        for (percent, wanted) in [("1", 1..=3), ("100", 255..=255)] {
            let is_so = |now: &Json| now.as_i64().is_some_and(|level| wanted.contains(&level));
            if !is_so(&self.holds(LOW_POWER)) {
                let type_it = || app.field("Low power mode from, %").enter(percent);
                self.change(LOW_POWER, &format!("{percent}%"), type_it, is_so);
            }
        }
    }

    fn sleep_after(&self, minutes: &str, seconds: i64) {
        let type_it = || self.app.field("Sleep after, min").enter(minutes);
        self.change(SLEEP, &format!("{minutes} min"), type_it, |now| *now == seconds);
    }

    fn everything_goes_back_at_once(&self) {
        let app = self.app;
        let changed = app.state()["undo_all"].as_str().expect("something is changed").to_owned();
        assert!(changed.contains("Wheel light: ") && changed.contains("Wheel light brightness: "), "{changed}");
        app.go_to("Device");
        app.button("Undo all changes...").click();
        within(PATIENCE, "the question", || app.dialog().is_some());
        app.question().answer("Undo all changes");
        within(PATIENCE, "all is back", || {
            if let Some(failed) = self.failure() {
                panic!("undo all: {failed}");
            }
            app.state()["undo_all"].is_null()
        });
        self.is_as_it_began();
    }

    #[track_caller]
    fn is_as_it_began(&self) {
        // The battery goes down by itself.
        let without = |values: &Json| {
            let mut values = values.clone();
            values[BATTERY] = json!(null);
            values
        };
        let wanted = without(&self.began);
        let end = Instant::now() + PATIENCE;
        loop {
            let now = without(&self.app.state()["holds"]);
            if now == wanted {
                return;
            }
            assert!(Instant::now() < end, "the mouse holds {now:#}, and not as it began {wanted:#}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Over Bluetooth a mouse can lose some of its settings in its sleep; the program puts them back.
    fn it_sleeps_and_wakes(&self, hand: &dyn Fn(Hand)) {
        let app = self.app;
        if !self.is_reached(SLEEP) {
            return;
        }
        app.go_to("Power");
        let long = self.began[SLEEP]["value"].as_i64().expect("its sleep timer");
        hand(Hand::MoveThenLetLie);
        self.sleep_after("1", 60);
        hand(Hand::LeaveAlone);
        within(UNTIL_ASLEEP, "the mouse falls asleep", || app.state()["connection"] != "ready");
        hand(Hand::Move);
        within(UNTIL_ASLEEP, "the mouse is awake", || app.state()["connection"] == "ready");
        until_ready(app);
        within(PATIENCE, "it is read", || self.holds(SLEEP) == 60);
        self.sleep_after(&(long / 60).to_string(), long);
        self.is_as_it_began();
    }
}
