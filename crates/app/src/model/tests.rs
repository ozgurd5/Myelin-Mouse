//! The model with the real worker on a recorded mouse and a pretended Windows, and with news made by hand.

mod controls;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use myelin_core::features::{identity, power, report_rate};
use myelin_core::value::{Action, Effect, Identity, Rgb};
use myelin_core::Code;
use myelin_host::contract::{
    Battery, RepairEvent, UndoAllEvent, UndoFailure, UndoPreview, ValueRead, WriteEvent, WritePhase,
};
use myelin_host::recorded::{Cell, Lost, Recorded};
use myelin_host::system::pretended::{Pretended, Refusal};
use myelin_host::{start, Beats, Paths};

use super::notices::{About, Help, Kind};
use super::*;

const SLEEP: &str = power::SLEEP;
const LOW_POWER: &str = power::LOW_POWER;
const STAGES: &str = sensitivity::STAGES;
const LIGHT: &str = "lighting.wheel.effect";
const TOP: &str = "buttons.top";
const STOPPED: &str = "The mouse stopped answering; it may be asleep. Move it, then try again.";
const PATIENCE: Duration = Duration::from_secs(20);

/// Looks again at once, and does nothing else by itself.
fn quick() -> Beats {
    let (soon, never) = (Duration::from_millis(10), Duration::from_secs(3600));
    Beats {
        look_again: soon,
        look_again_tray: soon,
        look_after_news: Duration::from_millis(50),
        synapse: never,
        synapse_tray: never,
        battery: never,
        battery_tray: never,
        battery_again: soon,
        news_apart: soon,
        ..Beats::usual()
    }
}

/// A folder that goes with the test, and says so when it cannot.
struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        // Windows gives a process number again, and a run that was killed leaves its folders.
        let now = std::time::UNIX_EPOCH.elapsed().map_or(0, |since| since.as_nanos());
        let folder = std::env::temp_dir().join(format!("myelin-model-{}-{now}-{n}", std::process::id()));
        std::fs::create_dir(&folder).expect("a new folder");
        Self(folder)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let removed = std::fs::remove_dir_all(&self.0);
        if !std::thread::panicking() {
            removed.expect("the test's folder can be removed");
        }
    }
}

/// The worker, which also ends with a test that failed: it could still be writing into the folder that goes.
struct Works {
    worker: Option<Worker>,
    mouse: Recorded,
}

impl std::ops::Deref for Works {
    type Target = Worker;

    fn deref(&self) -> &Worker {
        self.worker.as_ref().expect("it works until the test ends")
    }
}

impl Drop for Works {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            // A write may still be held up inside the mouse.
            self.mouse.go();
            let _ = worker.finish(PATIENCE);
        }
    }
}

/// What stands first goes first: the worker before its folder.
struct Rig {
    model: Model,
    worker: Works,
    events: Receiver<Event>,
    mouse: Recorded,
    windows: Arc<Pretended>,
    folder: Scratch,
}

impl Rig {
    fn start(mouse: Recorded) -> Self {
        let (folder, windows) = (Scratch::new(), Arc::new(Pretended::default()));
        let paths = Paths::in_folder(&folder.0);
        let (worker, events) = start(&paths, mouse.connect(), Arc::clone(&windows) as _, quick(), Box::new(|| ()));
        let store = Store::open(folder.0.join("settings.ini"));
        // From the beginning, however far the worker is already: what it told until now still waits, and would lead a
        // later beginning through all of it once more in the middle of a test.
        let beginning = Snapshot {
            connection: Connection::Looking,
            mouse: None,
            values: Default::default(),
            battery: None,
            lighting: Default::default(),
            supported: worker.snapshot().supported,
        };
        let model = Model::new(beginning, store, Arc::clone(&windows) as _);
        let worker = Works { worker: Some(worker), mouse: mouse.clone() };
        Self { model, worker, events, mouse, windows, folder }
    }

    /// With an ordinary mouse, read whole.
    fn ready() -> Self {
        let mut rig = Self::start(Recorded::new());
        rig.until("everything is read", |m| m.connection() == Connection::Ready);
        rig
    }

    /// Takes news, one at a time, until this is so.
    fn until(&mut self, what: &str, so: impl Fn(&Model) -> bool) {
        let end = Instant::now() + PATIENCE;
        while !so(&self.model) {
            let left = end.saturating_duration_since(Instant::now());
            let event = self.events.recv_timeout(left).unwrap_or_else(|_| panic!("waited in vain: {what}"));
            self.model.apply(&event);
        }
        self.model.catch_up(&self.worker);
    }

    /// Takes news until nothing is being written any more.
    fn settled(&mut self) {
        self.until("every write ends", |m| {
            [SLEEP, LOW_POWER, STAGES, LIGHT, TOP, report_rate::SETTING].iter().all(|s| m.writing(s).is_none())
        });
    }

    fn change(&mut self, setting: &str, value: Value) {
        self.model.write(&self.worker, setting, value);
        self.settled();
    }

    fn undo_all(&mut self) {
        let question = self.model.undo_all_question().expect("there is something to undo");
        self.model.answered(&self.worker, question.asks);
        assert_eq!(self.model.undo_all_question(), None, "gray while one runs");
        assert!(self.model.is_undoing_all());
        self.until("Undo all ends", |m| m.notices().iter().any(|n| n.about().is_none()));
    }

    /// What every message says, the oldest first.
    fn says(&self) -> Vec<&str> {
        self.model.notices().iter().map(|notice| notice.text.as_str()).collect()
    }

    fn last(&self) -> (Kind, &str, Option<Help>) {
        let last = self.model.notices().last().expect("a message");
        (last.kind, &last.text, last.help())
    }

    fn help(&mut self) {
        let id = self.model.notices().last().expect("a message").id;
        self.model.help(&self.worker, id);
    }

    fn told(&mut self, event: Event) {
        self.model.apply(&event);
    }

    /// The end of a write that nobody asked the worker for.
    fn wrote(&mut self, setting: &str, value: Value, phase: WritePhase) {
        let write = WriteEvent { ticket: 0, setting: setting.into(), value, undo: false, phase };
        self.told(Event::Write(write));
    }

    fn failed(&mut self, setting: &str, value: Value, code: Code, value_now: Option<Value>) {
        self.wrote(setting, value, WritePhase::Failed { code, detail: String::new(), value_now });
    }

    fn battery(&mut self, percent: u8) {
        self.told(Event::Battery(Battery { percent, at_ms: 0 }));
    }

    /// Ends the worker. What the model knows of the mouse must be what the worker knows.
    fn end(mut self) {
        let end = Instant::now() + PATIENCE;
        while self.model.snapshot != self.worker.snapshot() {
            let left = end.saturating_duration_since(Instant::now());
            let Ok(event) = self.events.recv_timeout(left) else {
                panic!("the model: {:?}\nthe worker: {:?}", self.model.snapshot, self.worker.snapshot());
            };
            self.model.apply(&event);
        }
        self.leave();
    }

    /// Ends the worker, after news made by hand that it knows nothing of.
    fn leave(mut self) {
        let worker = self.worker.worker.take().expect("it still works");
        assert!(worker.finish(PATIENCE), "nothing is left");
    }
}

fn n(n: u32) -> Value {
    Value::Number(n)
}

fn both(v: u16) -> Dpi {
    Dpi { x: v, y: v }
}

fn stages(values: &[u16], active: u8) -> Value {
    Value::Stages(Stages { stages: values.iter().map(|&v| both(v)).collect(), active })
}

fn green() -> Rgb {
    Rgb { r: 0x44, g: 0xD6, b: 0x2C }
}

fn confirmed(before: Value, after: Value) -> WritePhase {
    WritePhase::Confirmed { before: Some(before), after }
}

// Words.

#[test]
fn every_setting_of_the_mouse_has_a_name_of_its_own() {
    let rig = Rig::ready();
    let words = rig.model.words();
    let mut names = std::collections::BTreeSet::new();
    let changed: Vec<_> = rig.model.specs.iter().filter(|spec| spec.writable || spec.restorable).collect();
    assert!(changed.len() > 10);
    for spec in changed.iter().filter(|spec| spec.id != sensitivity::CURRENT) {
        let (name, inside) = (words.name(&spec.id), words.inside(&spec.id));
        assert!(name.starts_with(|c: char| c.is_uppercase()), "{name}");
        assert!(name != spec.id && inside != spec.id, "{} has no words", spec.id);
        assert!(names.insert(name), "{} is named as another", spec.id);
    }
    assert_eq!(words.name("weight.of_the_mouse"), "weight.of_the_mouse", "one nobody knows keeps its id");
    rig.end();
}

#[test]
fn a_value_is_written_the_same_way_everywhere() {
    let rig = Rig::ready();
    let words = rig.model.words();
    let xy = Dpi { x: 800, y: 400 };
    let light = |effect| Value::Effect(effect);
    let does = |action| Value::Action(action);
    for (setting, value, text) in [
        (SLEEP, n(300), "5 min"),
        (SLEEP, n(290), "4 min 50 s"),
        (SLEEP, n(45), "45 s"),
        (report_rate::SETTING, n(500), "500 Hz"),
        (LOW_POWER, Value::Level(13), "5%"),
        (sensitivity::CURRENT, Value::Dpi(both(1600)), "1600 DPI"),
        (sensitivity::CURRENT, Value::Dpi(xy), "800 × 400 DPI"),
        (STAGES, stages(&[400, 800], 1), "400, 800 DPI"),
        (STAGES, Value::Stages(Stages { stages: vec![both(400), xy], active: 1 }), "400, 800 × 400 DPI"),
        (LIGHT, light(Effect::Static { colour: green() }), "Static, #44D62C"),
        (LIGHT, light(Effect::Breathing { colour: green() }), "Breathing, #44D62C"),
        (LIGHT, light(Effect::Reactive { colour: green(), speed: 3 }), "Reactive, #44D62C, speed 3"),
        (LIGHT, light(Effect::Spectrum), "Spectrum"),
        (LIGHT, light(Effect::Unknown { raw: vec![1] }), "Set by other software"),
        (TOP, does(Action::Mouse { button: 4 }), "Back"),
        (TOP, does(Action::Mouse { button: 9 }), "9"),
        (TOP, does(Action::Media { usage: 0x00CD }), "Play / pause"),
        (TOP, does(Action::Media { usage: 0x0ABC }), "0x0ABC"),
        (TOP, does(Action::Key { modifiers: 3, key: 6 }), "Ctrl+Shift+C"),
        (TOP, does(Action::Unknown { raw: vec![1] }), "Set by other software"),
        (TOP, does(Action::HyperShift), "HyperShift"),
        ("one.of_its_own", Value::Switch(true), "On"),
        ("one.of_its_own", n(7), "7"),
    ] {
        assert_eq!(words.value(setting, &value), text);
    }
    rig.end();
}

#[test]
fn a_setting_that_is_not_reached_cannot_be_used_though_its_value_is_known() {
    let mut rig = Rig::ready();
    assert!(rig.model.is_usable(SLEEP));
    rig.model.snapshot.mouse.as_mut().expect("a mouse").unreachable = vec![SLEEP.into()];
    assert!(!rig.model.is_usable(SLEEP) && rig.model.value(SLEEP).is_some());
    rig.leave();
}

#[test]
fn the_bar_says_how_the_mouse_is_connected_or_why_it_is_not() {
    let mut rig = Rig::ready();
    assert_eq!(rig.model.title(), "Basilisk V3 X HyperSpeed - Myelin Mouse");
    assert_eq!((rig.model.name(), rig.model.link()), (Some("Basilisk V3 X HyperSpeed"), "USB receiver"));
    rig.battery(41);
    rig.told(Event::Value(ValueRead { setting: STAGES.into(), value: stages(&[400, 800, 1600], 3) }));
    assert_eq!(rig.model.tooltip(), "Myelin Mouse · Battery 41% · Stage 3, 1600 DPI");
    for (connection, link, known) in [
        (Connection::Lost, "Not answering", true),
        (Connection::Asleep, "Mouse asleep", false),
        (Connection::SynapseRunning, "Synapse running", false),
        (Connection::Looking, "Looking for the mouse...", false),
        (Connection::NoMouse, "No mouse", false),
    ] {
        rig.told(Event::Connection(connection));
        assert_eq!((rig.model.link(), rig.model.is_known(), rig.model.name().is_some()), (link, known, known));
        assert_eq!(rig.model.tooltip(), format!("Myelin Mouse · {link}"));
    }
    assert_eq!(rig.model.title(), "Myelin Mouse");
    assert_eq!(
        (words::battery(rig.model.battery()), words::battery(Some(7))),
        ("Battery unknown".into(), "Battery 7%".into())
    );
    rig.leave();
}

#[test]
fn the_battery_tells_when_it_was_read() {
    let mut rig = Rig::ready();
    let read = 1_767_268_920_000; // 12:02 UTC
    rig.windows.minutes_ahead(120);
    rig.told(Event::Battery(Battery { percent: 41, at_ms: read }));
    // How much later it is, what is said then, and how long that stays true.
    for (later, text, left) in [
        (0, "Read just now", Some(60_000)),
        (59_999, "Read just now", Some(1)),
        (60_000, "Read 1 minute ago", Some(60_000)),
        (119_999, "Read 1 minute ago", Some(1)),
        (120_000, "Read 2 minutes ago", Some(60_000)),
        (59 * 60_000, "Read 59 minutes ago", Some(60_000)),
        (3_599_999, "Read 59 minutes ago", Some(1)),
        (3_600_000, "Read at 14:02", None),
    ] {
        let told = (text.to_owned(), left.map(Duration::from_millis));
        assert_eq!(rig.model.battery_read(read + later), Some(told), "after {later} ms");
    }
    let set_back = ("Read just now".to_owned(), Some(Duration::from_millis(65_000)));
    assert_eq!(rig.model.battery_read(read - 5000), Some(set_back), "the clock was set back");
    rig.leave();
}

#[test]
fn no_text_begs_shouts_or_curls() {
    let code = [include_str!("words.rs"), include_str!("buttons.rs"), include_str!("lighting.rs")].concat();
    let code = code.lines().filter(|line| !line.trim_start().starts_with("//"));
    for line in code {
        let small = line.to_lowercase();
        for word in ["please", "error", "success", "sorry", "\u{2018}", "\u{2019}", "\u{201C}", "\u{201D}", "\u{2026}"]
        {
            assert!(!small.contains(word), "{word} in {line}");
        }
        assert!(!line.split('"').skip(1).step_by(2).any(|text| text.contains('!')), "{line}");
    }
}

// Messages about a write.

#[test]
fn a_change_is_confirmed_with_undo_and_its_undo_without() {
    let mut rig = Rig::ready();
    rig.change(SLEEP, n(600));
    assert_eq!(rig.last(), (Kind::Done, "Sleep timer set to 10 min", Some(Help::Undo)));
    let about = About { setting: SLEEP.into(), stage: None };
    assert_eq!(rig.model.notices()[0].about(), Some(&about));
    rig.help();
    assert_eq!(rig.model.notices(), [], "its message goes at once");
    assert_eq!(rig.model.shown(SLEEP), Some(&n(300)), "what is being written back");
    rig.settled();
    assert_eq!(rig.last(), (Kind::Done, "Sleep timer back to 5 min", None));
    assert_eq!(rig.model.value(SLEEP), Some(&n(300)));
    rig.end();
}

#[test]
fn choosing_what_the_mouse_holds_writes_nothing() {
    let mut rig = Rig::ready();
    rig.change(SLEEP, n(300));
    assert!(rig.mouse.writes().is_empty() && rig.model.notices().is_empty());
    rig.end();
}

#[test]
fn a_control_shows_the_new_value_while_it_is_written_and_what_the_mouse_holds_after_it() {
    let mut rig = Rig::ready();
    rig.mouse.stop_at_write();
    rig.model.write(&rig.worker, SLEEP, n(600));
    assert!(rig.mouse.stopped());
    assert_eq!((rig.model.writing(SLEEP), rig.model.value(SLEEP)), (Some(&n(600)), Some(&n(300))));
    // Back to the value the mouse still holds: this is a change, as the first one is on its way.
    rig.model.write(&rig.worker, SLEEP, n(420));
    rig.model.write(&rig.worker, SLEEP, n(300));
    rig.mouse.go();
    rig.until("the first ends", |m| !m.notices().is_empty());
    assert_eq!(rig.says(), ["Sleep timer set to 10 min"]);
    assert_eq!(rig.model.shown(SLEEP), Some(&n(300)), "the newest still waits");
    rig.settled();
    assert_eq!((rig.says(), rig.model.value(SLEEP)), (vec!["Sleep timer set to 5 min"], Some(&n(300))));
    rig.end();
}

#[test]
fn the_message_about_the_stages_names_the_one_thing_that_changed() {
    let mut rig = Rig::ready();
    let five = [400, 800, 1600, 3200, 6400];
    let told = |rig: &mut Rig, before: Value, after: Value, undo: bool| {
        let phase = confirmed(before, after.clone());
        rig.told(Event::Write(WriteEvent { ticket: 0, setting: STAGES.into(), value: after, undo, phase }));
        let last = rig.model.notices().last().expect("a message");
        (last.text.clone(), last.about().and_then(|about| about.stage))
    };
    let held = || stages(&five, 2);
    for (after, undo, text, stage) in [
        (stages(&[400, 800, 1800, 3200, 6400], 2), false, "Stage 3 set to 1800 DPI", Some(3)),
        (stages(&[400, 800, 1800, 3200, 6400], 2), true, "Stage 3 back to 1800 DPI", Some(3)),
        (stages(&five, 3), false, "Stage 3 is active, 1600 DPI", Some(3)),
        (stages(&five, 3), true, "Stage 3 is active, 1600 DPI", Some(3)),
        (stages(&five[..4], 2), false, "Stage 5 removed", None),
        (stages(&five[..4], 2), true, "Sensitivity stages put back", None),
        (stages(&[400, 900, 1800, 3200, 6400], 2), false, "Sensitivity stages changed", None),
    ] {
        assert_eq!(told(&mut rig, held(), after, undo), (text.into(), stage));
    }
    let added = told(&mut rig, stages(&five[..4], 2), held(), false);
    assert_eq!(added, ("Stage 5 added, 6400 DPI".into(), Some(5)));
    rig.leave();
}

#[test]
fn a_failure_says_why_and_offers_again_what_can_help() {
    let mut rig = Rig::ready();
    let ten = || n(600);
    for (code, now, why, help) in [
        (Code::Asleep, None, STOPPED, true),
        (Code::Lost, None, STOPPED, true),
        (Code::Io, None, STOPPED, true),
        (Code::NoMouse, None, STOPPED, true),
        (Code::Refused, Some(n(300)), "The mouse refused 10 min.", true),
        (Code::OutOfRange, None, "The mouse doesn't take 10 min.", false),
        (Code::BackupFailed, None, "Couldn't save a backup, so nothing was changed.", true),
        (
            Code::Synapse,
            None,
            "Razer Synapse is running, so nothing was sent to the mouse. Close Synapse, then try again.",
            true,
        ),
        (
            Code::ReadbackDiffers,
            Some(n(270)),
            "The mouse holds 4 min 30 s instead of 10 min. It may not support that value.",
            false,
        ),
        (Code::Forbidden, None, "Something went wrong; the details are in Diagnostics.", false),
        (Code::Internal, None, "Something went wrong; the details are in Diagnostics.", false),
        (Code::OpenFailed, None, "Something went wrong; the details are in Diagnostics.", false),
    ] {
        rig.failed(SLEEP, ten(), code, now);
        let text = format!("Couldn't change the sleep timer. {why}");
        assert_eq!(rig.last(), (Kind::Failed, text.as_str(), help.then_some(Help::TryAgain)));
        assert_eq!(rig.model.notices().len(), 1, "each settles the one before");
    }
    // Two lists of stages that read the same: the active one is named, also when the mouse did not tell again.
    rig.failed(STAGES, stages(&[400, 800, 1600, 3200, 6400], 1), Code::Refused, None);
    assert_eq!(rig.last().1, "Couldn't change the sensitivity stages. The mouse refused Stage 1, 400 DPI.");
    let list = |active| stages(&[400, 800], active);
    rig.failed(STAGES, list(1), Code::ReadbackDiffers, Some(list(2)));
    assert!(rig.last().1.contains(" The mouse holds Stage 2, 800 DPI instead of Stage 1, 400 DPI. It may"));
    rig.leave();
}

#[test]
fn a_failure_stays_until_it_is_closed_or_its_setting_is_settled() {
    let mut rig = Rig::ready();
    rig.failed(SLEEP, n(600), Code::Refused, None);
    rig.failed(TOP, Value::Action(Action::Nothing), Code::Refused, None);
    let of_the_top_button = "Couldn't change the top button. The mouse refused Nothing.";
    // Confirmations about something else leave both, and replace each other.
    rig.wrote(LOW_POWER, Value::Level(26), confirmed(Value::Level(13), Value::Level(26)));
    rig.wrote(report_rate::SETTING, n(500), confirmed(n(1000), n(500)));
    assert_eq!(rig.says()[1..], [of_the_top_button, "Report rate set to 500 Hz"]);
    assert_eq!(rig.model.notices().len(), 3);
    // The one about the same setting takes its failure away.
    rig.wrote(SLEEP, n(600), confirmed(n(300), n(600)));
    assert_eq!(rig.says(), [of_the_top_button, "Sleep timer set to 10 min"]);
    // And a failure takes away the confirmation that is no longer true.
    rig.failed(SLEEP, n(900), Code::Refused, None);
    assert_eq!(rig.says(), [of_the_top_button, "Couldn't change the sleep timer. The mouse refused 15 min."]);
    let id = rig.model.notices()[0].id;
    rig.model.close(id);
    rig.model.close(id);
    assert_eq!(rig.model.notices().len(), 1);
    // The stages are one setting.
    let (before, after) = (stages(&[400, 800], 1), stages(&[400, 900], 1));
    rig.failed(STAGES, stages(&[500, 800], 1), Code::Refused, None);
    rig.wrote(STAGES, after.clone(), confirmed(before, after));
    assert_eq!(rig.says()[1..], ["Stage 2 set to 900 DPI"]);
    rig.leave();
}

#[test]
fn the_ids_of_messages_go_round_past_those_that_stand() {
    let mut rig = Rig::ready();
    rig.failed(SLEEP, n(600), Code::Refused, None);
    let stands = rig.model.notices()[0].id;
    for _ in 0..=u32::from(u16::MAX) {
        rig.model.say("Copied".into());
        assert_ne!(rig.model.notices()[1].id, stands);
    }
    assert_eq!(rig.says().len(), 2);
    rig.leave();
}

#[test]
fn a_refused_value_can_be_tried_again() {
    let mut rig = Rig::ready();
    rig.mouse.refuses(power::SLEEP_WRITE, true);
    rig.change(SLEEP, n(600));
    let text = "Couldn't change the sleep timer. The mouse refused 10 min.";
    assert_eq!(rig.last(), (Kind::Failed, text, Some(Help::TryAgain)));
    assert_eq!(rig.model.shown(SLEEP), Some(&n(300)), "the control goes back");
    rig.mouse.refuses(power::SLEEP_WRITE, false);
    rig.help();
    assert!(rig.model.notices().is_empty());
    rig.settled();
    assert_eq!(rig.last(), (Kind::Done, "Sleep timer set to 10 min", Some(Help::Undo)));
    rig.end();
}

#[test]
fn a_mouse_that_falls_asleep_at_a_change_says_so() {
    let mut rig = Rig::ready();
    rig.mouse.sleep();
    rig.change(SLEEP, n(600));
    assert_eq!(
        rig.last(),
        (Kind::Failed, format!("Couldn't change the sleep timer. {STOPPED}").as_str(), Some(Help::TryAgain))
    );
    rig.until("it is lost", |m| m.connection() == Connection::Lost);
    assert!(rig.model.is_known() && !rig.model.is_usable(SLEEP));
    assert_eq!(rig.model.value(SLEEP), Some(&n(300)), "the last value read stays");
    rig.mouse.wake();
    rig.until("it is back", |m| m.connection() == Connection::Ready && m.is_usable(SLEEP));
    rig.help();
    rig.settled();
    assert_eq!(rig.says(), ["Sleep timer set to 10 min"]);
    rig.end();
}

#[test]
fn overview_keeps_the_last_failure_until_a_later_write_goes_well() {
    let mut rig = Rig::ready();
    rig.mouse.refuses(power::SLEEP_WRITE, true);
    rig.change(SLEEP, n(600));
    let id = rig.model.notices()[0].id;
    rig.model.close(id);
    let text = "Couldn't change the sleep timer. The mouse refused 10 min.";
    assert_eq!(
        rig.model.last_failure().map(|f| (f.text.as_str(), f.again)),
        Some((text, true)),
        "closing it is not enough"
    );
    rig.mouse.stop_at_write();
    rig.model.try_last_again(&rig.worker);
    assert!(rig.mouse.stopped());
    assert_eq!(rig.model.last_failure(), None, "it is being tried");
    rig.mouse.go();
    rig.settled();
    assert!(rig.model.last_failure().is_some());
    assert_eq!(rig.model.notices().len(), 1);
    rig.model.try_last_again(&rig.worker);
    assert!(rig.model.notices().is_empty(), "its message goes when it is tried again");
    rig.settled();
    rig.change(LOW_POWER, Value::Level(26));
    assert_eq!(rig.model.last_failure(), None);
    rig.end();
}

#[test]
fn a_change_that_fails_once_the_mouse_is_gone_is_still_told_when_it_is_back() {
    let mut rig = Rig::ready();
    rig.mouse.stop_at_write();
    rig.model.write(&rig.worker, SLEEP, n(600));
    assert!(rig.mouse.stopped());
    // A second one waits behind it, and finds no mouse any more.
    rig.model.write(&rig.worker, LOW_POWER, Value::Level(26));
    rig.mouse.unplug();
    rig.mouse.go();
    rig.settled();
    rig.until("it is gone", |m| m.connection() == Connection::NoMouse);
    rig.model.write(&rig.worker, SLEEP, n(900));
    rig.settled();
    assert_eq!(rig.model.last_failure(), None, "there is no mouse to try it on");
    rig.mouse.plug_in();
    rig.until("it is back", |m| m.connection() == Connection::Ready);
    let failed = rig.model.last_failure().expect("it is the same mouse");
    assert_eq!(failed.text, format!("Couldn't change the sleep timer. {STOPPED}"));
    rig.model.try_last_again(&rig.worker);
    rig.settled();
    assert_eq!((rig.model.value(SLEEP), rig.model.last_failure()), (Some(&n(900)), None));
    rig.end();
}

#[test]
fn what_was_changed_on_one_mouse_is_neither_undone_nor_tried_again_on_another() {
    let mut rig = Rig::ready();
    rig.change(LOW_POWER, Value::Level(26));
    rig.failed(SLEEP, n(600), Code::Refused, None);
    let helps = |rig: &Rig| rig.model.notices().iter().map(super::notices::Notice::help).collect::<Vec<_>>();
    assert_eq!(helps(&rig), [Some(Help::Undo), Some(Help::TryAgain)]);
    let answers = |rig: &mut Rig, serial: &str| {
        let (firmware, mode) = ("1.0".into(), "normal".into());
        let value = Value::Identity(Identity { firmware, serial: serial.into(), mode });
        rig.told(Event::Value(ValueRead { setting: identity::SETTING.into(), value }));
    };
    let first = rig.model.serial.clone().expect("it told who it is");
    answers(&mut rig, &first);
    assert_eq!(helps(&rig), [Some(Help::Undo), Some(Help::TryAgain)], "the same one");
    answers(&mut rig, "ANOTHER");
    assert_eq!((helps(&rig), rig.model.last_failure()), (vec![None, None], None));
    let id = rig.model.notices()[0].id;
    rig.model.help(&rig.worker, id);
    assert_eq!(rig.model.notices().len(), 2, "there is no button to press");
    answers(&mut rig, &first);
    assert!(rig.model.last_failure().is_some(), "the one it was meant for is back");
    rig.leave();
}

#[test]
fn an_undo_that_does_nothing_is_not_passed_over_in_silence() {
    let mut rig = Rig::ready();
    // A change this worker never made, as after fifty others.
    rig.wrote(SLEEP, n(600), confirmed(n(300), n(600)));
    rig.help();
    assert_eq!(rig.model.writing(SLEEP), Some(&n(300)));
    rig.settled();
    let text = "Couldn't put back the sleep timer. Myelin Mouse no longer remembers the value from before.";
    assert_eq!(rig.last(), (Kind::Failed, text, None));
    rig.end();
}

#[test]
fn what_bluetooth_made_the_mouse_lose_stands_in_a_row() {
    let mut rig = Rig::ready();
    let failed = |setting: &str| UndoFailure { setting: setting.into(), code: Code::Asleep, detail: String::new() };
    let restored = [SLEEP, "lighting.wheel.brightness", LIGHT, "buttons.wheel_up"].map(str::to_owned).to_vec();
    rig.told(Event::Repaired(RepairEvent { restored, failed: vec![failed(TOP)] }));
    let back =
        "The mouse lost its sleep timer, wheel light's brightness, wheel light and wheel up as it fell asleep on \
                Bluetooth; Myelin Mouse put them back.";
    let gone = "The mouse lost its top button as it fell asleep on Bluetooth, and Myelin Mouse couldn't put it back.";
    let rows: Vec<_> = rig.model.notices().iter().map(|n| (n.kind, n.text.as_str(), n.help())).collect();
    assert_eq!(rows, [(Kind::Row, back, None), (Kind::Failed, gone, None)]);
    rig.model.say("Copied".into());
    assert_eq!(rig.says(), [back, gone, "Copied"], "a confirmation leaves both");
    let stages = rig.model.words().lost(&[STAGES], true);
    assert!(stages.ends_with("put them back."), "one setting with a name of many: {stages}");
    let both = rig.model.words().lost(&[SLEEP, LIGHT], false);
    assert!(both.ends_with(" as it fell asleep on Bluetooth, and Myelin Mouse couldn't put them back."), "{both}");
    rig.leave();
}

#[test]
fn a_mouse_repaired_on_bluetooth_is_told_of_by_name() {
    let mouse = Recorded::new();
    mouse.unplug();
    mouse.answers_on(&[myelin_core::session::Over::Bluetooth]);
    let mut rig = Rig::start(mouse);
    rig.until("everything is read", |m| m.connection() == Connection::Ready);
    assert_eq!(rig.model.link(), "Bluetooth");
    assert!(rig.model.is_usable(SLEEP));
    assert!(!rig.model.reaches(report_rate::SETTING) && !rig.model.is_usable(report_rate::SETTING));
    rig.mouse.sleep();
    rig.worker.refresh();
    rig.until("it is lost", |m| m.connection() == Connection::Lost);
    rig.mouse.wake_having_lost(Lost::LowPower);
    rig.until("it is repaired", |m| !m.notices().is_empty());
    let (kind, text, help) = rig.last();
    assert_eq!((kind, help), (Kind::Row, None));
    assert!(text.starts_with("The mouse lost its ") && text.contains("low power mode threshold"), "{text}");
    rig.end();
}

// Undo all changes.

#[test]
fn undo_all_asks_with_every_change_and_says_that_it_is_done() {
    let mut rig = Rig::ready();
    assert_eq!(rig.model.undo_all_question(), None);
    assert_eq!(rig.model.undo_all_says(), "Myelin Mouse has not changed this mouse since it opened.");
    rig.change(SLEEP, n(600));
    let time = rig.model.undo_all_says();
    let time = time.strip_prefix("Puts every setting back to how it was at ").expect("the time");
    let (time, rest) = (time[..5].to_owned(), &time[5..]);
    assert_eq!(rest, ". 1 setting has changed since.");
    let question = rig.model.undo_all_question().expect("something to undo");
    assert_eq!((question.title.as_str(), question.button.as_str()), ("Undo all changes?", "Undo all changes"));
    assert_eq!(question.text, format!("Puts 1 setting back to how it was at {time}.\n\nSleep timer: 10 min → 5 min"));
    rig.model.choose_stage(&rig.worker, 1);
    rig.settled();
    let question = rig.model.undo_all_question().expect("something to undo");
    assert!(question.text.starts_with(&format!("Puts 2 settings back to how they were at {time}.\n\n")));
    assert!(question.text.contains("\nSensitivity stages: Stage 1, 400 DPI → Stage "), "{}", question.text);
    assert!(rig.model.undo_all_says().ends_with(". 2 settings have changed since."));
    rig.undo_all();
    let done = format!("Every setting is back as it was at {time}");
    assert_eq!(rig.last(), (Kind::Done, done.as_str(), None));
    assert_eq!(rig.model.undo_all_question(), None, "nothing differs");
    assert_eq!(rig.model.undo_all_says(), format!("Every setting is as it was at {time}."));
    rig.end();
}

#[test]
fn undo_all_names_a_dpi_that_other_software_set_as_the_sensitivity() {
    let mut rig = Rig::ready();
    rig.change(SLEEP, n(600));
    rig.change(SLEEP, n(300));
    assert_eq!(rig.model.undo_all_question(), None);
    rig.mouse.hold(Cell::DPI, &[0x05, 0xDC, 0x05, 0xDC]);
    rig.worker.refresh();
    rig.until("it is read", |m| m.off_stage().is_some());
    let question = rig.model.undo_all_question().expect("something to undo");
    assert!(question.text.ends_with("\n\nSensitivity stages: 1500 DPI → 1600 DPI"), "{}", question.text);
    rig.end();
}

#[test]
fn undo_all_is_gray_while_the_mouse_does_not_answer() {
    let mut rig = Rig::ready();
    rig.change(SLEEP, n(600));
    assert!(rig.model.undo_all_question().is_some());
    rig.mouse.sleep();
    rig.worker.refresh();
    rig.until("it is lost", |m| m.connection() == Connection::Lost);
    assert_eq!(rig.model.undo_all_question(), None);
    rig.model.answered(&rig.worker, Asks::UndoAll);
    assert!(rig.model.undo.running.is_none(), "the question stood while the mouse went");
    rig.end();
}

#[test]
fn undo_all_names_what_was_refused() {
    let mut rig = Rig::ready();
    rig.change(SLEEP, n(600));
    rig.change(LOW_POWER, Value::Level(26));
    rig.mouse.refuses(power::SLEEP_WRITE, true);
    rig.undo_all();
    let text = "Couldn't put back the sleep timer. The mouse refused 5 min.";
    assert_eq!(rig.last(), (Kind::Failed, text, None));
    rig.end();
}

#[test]
fn undo_all_over_bluetooth_says_what_it_does_not_reach() {
    let mut rig = Rig::ready();
    rig.change(report_rate::SETTING, n(500));
    rig.mouse.unplug();
    rig.mouse.answers_on(&[myelin_core::session::Over::Bluetooth]);
    rig.worker.look_now();
    rig.until("it is on Bluetooth", |m| m.connection() == Connection::Ready && m.link() == "Bluetooth");
    rig.undo_all();
    let text = "Couldn't put back the report rate. The mouse is on Bluetooth, which doesn't reach the report rate.";
    assert_eq!(rig.last(), (Kind::Failed, text, None));
    rig.end();
}

#[test]
fn undo_all_gives_each_reason_once_and_says_when_it_could_not_begin() {
    let mut rig = Rig::ready();
    let end = |rig: &mut Rig, failed: &[(&str, Code)]| {
        let changes = [
            (LIGHT, Value::Effect(Effect::Static { colour: green() })),
            (SLEEP, n(300)),
            (TOP, Value::Action(Action::Nothing)),
        ]
        .map(|(setting, then)| myelin_host::contract::Change { setting: setting.into(), now: None, then })
        .to_vec();
        rig.model.undo.ahead = Some(UndoPreview { taken_at: "2026-12-25T14:02:00Z".into(), changes });
        rig.model.undo_all(&rig.worker);
        let ticket = rig.model.undo.running.as_ref().expect("it runs").ticket;
        let of = |&(setting, code): &(&str, Code)| UndoFailure { setting: setting.into(), code, detail: String::new() };
        rig.told(Event::UndoAll(UndoAllEvent { ticket: ticket + 1, restored: Vec::new(), failed: Vec::new() }));
        assert!(rig.model.undo.running.is_some(), "another one ended");
        rig.told(Event::UndoAll(UndoAllEvent {
            ticket,
            restored: Vec::new(),
            failed: failed.iter().map(of).collect(),
        }));
        rig.last().1.to_owned()
    };
    rig.model.snapshot.mouse.as_mut().expect("a mouse").unreachable = vec![report_rate::SETTING.into()];
    assert_eq!(
        end(&mut rig, &[(report_rate::SETTING, Code::Forbidden), (LIGHT, Code::Refused)]),
        "Couldn't put back the report rate and the wheel light. The mouse is on Bluetooth, which doesn't reach the \
         report rate. The mouse refused Static, #44D62C."
    );
    assert_eq!(
        end(&mut rig, &[(LIGHT, Code::Asleep), (SLEEP, Code::Lost), (TOP, Code::Io)]),
        format!("Couldn't put back the wheel light, the sleep timer and the top button. {STOPPED}")
    );
    let both = [(STAGES, Code::Asleep), (sensitivity::CURRENT, Code::Asleep)];
    assert_eq!(end(&mut rig, &both), format!("Couldn't put back the sensitivity stages. {STOPPED}"));
    assert_eq!(end(&mut rig, &[("", Code::Lost)]), format!("Couldn't put back the settings. {STOPPED}"));
    assert_eq!(rig.model.notices().len(), 1, "each settles the one before");
    rig.failed(SLEEP, n(600), Code::Refused, None);
    assert!(rig.model.last_failure().is_some());
    assert_eq!(end(&mut rig, &[]), "Every setting is back as it was at 14:02");
    assert_eq!(rig.model.last_failure(), None, "this went well");
    rig.leave();
}

#[test]
fn undo_all_takes_away_the_failures_of_what_is_back() {
    let mut rig = Rig::ready();
    // Back is also what the mouse never took.
    rig.change(LOW_POWER, Value::Level(26));
    rig.mouse.refuses(power::SLEEP_WRITE, true);
    rig.change(SLEEP, n(600));
    rig.mouse.drops(sensitivity::DPI_WRITE, 4);
    rig.model.choose_stage(&rig.worker, 1);
    rig.settled();
    assert_eq!(rig.model.notices().iter().filter(|notice| notice.kind == Kind::Failed).count(), 2);
    rig.undo_all();
    let says = rig.says();
    assert!(says.len() == 1 && says[0].starts_with("Every setting is back as it was at "), "{says:?}");
    assert_eq!(rig.model.value(STAGES), Some(&stages(&[400, 800, 1600, 3200, 6400], 3)));
    assert_eq!((rig.model.off_stage(), rig.model.last_failure()), (None, None));
    rig.end();
}

#[test]
fn undo_all_leaves_the_failure_of_what_it_could_not_put_back() {
    let mut rig = Rig::ready();
    rig.change(SLEEP, n(600));
    rig.mouse.drops(sensitivity::DPI_WRITE, 4);
    rig.model.choose_stage(&rig.worker, 1);
    rig.settled();
    rig.mouse.refuses(power::SLEEP_WRITE, true);
    rig.change(SLEEP, n(900));
    let sleep = "Couldn't change the sleep timer. The mouse refused 15 min.";
    assert_eq!((rig.says().len(), rig.last().1), (2, sleep));
    rig.undo_all();
    assert_eq!(rig.says(), [sleep, "Couldn't put back the sleep timer. The mouse refused 5 min."]);
    assert_eq!(rig.model.last_failure().map(|failed| failed.text.as_str()), Some(sleep));
    rig.end();
}

#[test]
fn undo_all_that_could_not_begin_takes_nothing_away() {
    let mut rig = Rig::ready();
    rig.change(SLEEP, n(600));
    rig.failed(LIGHT, Value::Effect(Effect::Off), Code::Refused, None);
    let before = rig.last().1.to_owned();
    rig.model.undo_all(&rig.worker);
    let ticket = rig.model.undo.running.as_ref().expect("it runs").ticket;
    let whole = UndoFailure { setting: String::new(), code: Code::Lost, detail: String::new() };
    rig.told(Event::UndoAll(UndoAllEvent { ticket, restored: Vec::new(), failed: vec![whole] }));
    assert!(rig.says().contains(&before.as_str()) && rig.model.last_failure().is_some(), "{:?}", rig.says());
    rig.leave();
}

// The stages.

#[test]
fn a_change_the_mouse_took_only_part_of_says_so_and_is_written_again() {
    let text = "Couldn't change the sensitivity stages. The mouse was busy and took only part of the change.";
    for from_the_page in [false, true] {
        let mut rig = Rig::ready();
        rig.mouse.drops(sensitivity::DPI_WRITE, 4);
        rig.model.choose_stage(&rig.worker, 1);
        rig.settled();
        assert_eq!(rig.last(), (Kind::Failed, text, Some(Help::TryAgain)));
        assert_eq!(rig.model.value(STAGES), Some(&stages(&[400, 800, 1600, 3200, 6400], 1)), "it has the stages");
        let off = rig.model.off_stage().expect("and the DPI of before");
        assert_eq!(off.text, "The mouse is set to 1600 DPI, but stage 1 is active.");
        if from_the_page {
            rig.model.try_last_again(&rig.worker);
        } else {
            rig.help();
        }
        assert!(rig.model.writing(STAGES).is_some(), "also what the mouse holds");
        rig.settled();
        assert_eq!(rig.says(), ["Stage 1 is active, 400 DPI"]);
        assert_eq!(rig.mouse.holds(Cell::DPI)[..4], [0x01, 0x90, 0x01, 0x90]);
        rig.end();
    }
}

/// Only of what the mouse holds it is said that a part was taken, and only when it was busy.
#[test]
fn every_other_refusal_keeps_its_words() {
    let mut rig = Rig::ready();
    for (code, held) in [(Code::Busy, 300), (Code::Refused, 600), (Code::Refused, 300)] {
        rig.failed(SLEEP, n(600), code, Some(n(held)));
        let text = "Couldn't change the sleep timer. The mouse refused 10 min.";
        assert_eq!(rig.last(), (Kind::Failed, text, Some(Help::TryAgain)), "{code:?} {held}");
    }
    rig.leave();
}

/// It is not offered as a new one then: there would be two alike.
#[test]
fn the_dpi_of_another_stage_is_told_as_that() {
    let mut rig = Rig::ready();
    rig.change(STAGES, stages(&[400, 800], 2));
    rig.mouse.hold(Cell::DPI, &[0x01, 0x90, 0x01, 0x90]);
    rig.worker.refresh();
    rig.until("it is read", |m| m.off_stage().is_some());
    let off = rig.model.off_stage().expect("the DPI of stage 1");
    assert_eq!(off.text, "The mouse is set to 400 DPI, but stage 2 is active.");
    assert_eq!((off.stage, off.can_add), (2, false));
    rig.model.add_off_stage(&rig.worker);
    assert_eq!(rig.model.writing(STAGES), None);

    // Both values have to be those of the stage.
    rig.mouse.hold(Cell::DPI, &[0x01, 0x90, 0x03, 0x20]);
    rig.worker.refresh();
    rig.until("it is read", |m| m.off_stage().is_some_and(|off| off.text.contains('8')));
    let off = rig.model.off_stage().expect("a DPI of its own");
    assert!(off.text.ends_with(", which isn't one of its stages.") && off.can_add, "{}", off.text);
    rig.end();
}

#[test]
fn a_stage_is_made_active_and_a_dpi_that_is_none_is_told() {
    let mut rig = Rig::ready();
    rig.model.choose_stage(&rig.worker, 1);
    rig.settled();
    assert_eq!(rig.says(), ["Stage 1 is active, 400 DPI"]);
    rig.mouse.forget();
    rig.model.choose_stage(&rig.worker, 1);
    rig.model.choose_stage(&rig.worker, 6);
    rig.model.choose_stage(&rig.worker, 0);
    assert_eq!(rig.model.writing(STAGES), None);
    assert_eq!(rig.model.off_stage(), None);

    // Other software sets a DPI of its own.
    rig.mouse.hold(Cell::DPI, &[0x05, 0xDC, 0x05, 0xDC]);
    rig.worker.refresh();
    rig.until("it is read", |m| m.off_stage().is_some());
    let off = rig.model.off_stage().expect("a DPI of its own");
    assert_eq!(off.text, "The mouse is set to 1500 DPI, which isn't one of its stages.");
    assert_eq!((off.stage, off.can_add), (1, false), "five are the most");
    rig.model.add_off_stage(&rig.worker);
    assert_eq!(rig.model.writing(STAGES), None);
    rig.model.choose_stage(&rig.worker, off.stage);
    assert_eq!(rig.model.off_stage(), None, "it is being written");
    rig.settled();
    assert_eq!(rig.last(), (Kind::Done, "Stage 1 is active, 400 DPI", None), "there is nothing to undo");
    assert_eq!((rig.model.off_stage(), rig.mouse.holds(Cell::DPI)[..4].to_vec()), (None, vec![0x01, 0x90, 0x01, 0x90]));
    rig.end();
}

#[test]
fn a_dpi_that_is_no_stage_becomes_one_where_there_is_room() {
    let mut rig = Rig::ready();
    rig.change(STAGES, stages(&[400, 800], 2));
    rig.mouse.hold(Cell::DPI, &[0x05, 0xDC, 0x05, 0xDC]);
    rig.worker.refresh();
    rig.until("it is read", |m| m.off_stage().is_some());
    assert!(rig.model.off_stage().is_some_and(|off| off.can_add));
    rig.model.add_off_stage(&rig.worker);
    rig.settled();
    assert_eq!(rig.model.value(STAGES), Some(&stages(&[400, 800, 1500], 3)));
    assert_eq!(rig.model.off_stage(), None);
    rig.end();
}

// In the background.

fn told_of_the_battery(rig: &Rig) -> Vec<String> {
    let asked = rig.windows.asked();
    asked.iter().filter_map(|a| a.strip_prefix("notify Mouse battery low | ")).map(str::to_owned).collect()
}

#[test]
fn a_low_battery_is_told_once_at_its_level_and_once_at_five_percent() {
    let mut rig = Rig::ready();
    rig.battery(15);
    assert!(told_of_the_battery(&rig).is_empty(), "off at first");
    assert_eq!(rig.model.change(Change::Tray(true)), None);
    assert_eq!(rig.model.change(Change::LowBattery(true)), None);
    let low = |percent| format!("Basilisk V3 X HyperSpeed: {percent}% left. Replace or recharge its battery soon.");
    assert_eq!(told_of_the_battery(&rig), [low(15)], "it is low already");
    for percent in [16, 20, 15, 14, 6, 5, 4, 3, 8, 15, 30, 15] {
        rig.battery(percent);
    }
    let last = "Basilisk V3 X HyperSpeed: 5% left. It will switch off soon.";
    assert_eq!(told_of_the_battery(&rig), [low(15), low(15), last.into(), low(15)]);
    assert!(rig.model.battery_is_low());
    // Straight to the last, with nothing before it; then another mouse.
    rig.battery(60);
    rig.battery(3);
    assert_eq!(told_of_the_battery(&rig).len(), 5);
    rig.model.answers_as("ANOTHER");
    rig.battery(3);
    assert_eq!(told_of_the_battery(&rig).len(), 6);
    // A higher level can be reached by what was above the last one.
    rig.battery(25);
    assert_eq!(rig.model.change(Change::LowBatteryAt(30)), None);
    assert_eq!(told_of_the_battery(&rig).last(), Some(&low(25)));
    rig.leave();
}

/// Another mouse is found, of which nothing was read yet: the recorded one, had it none of these settings.
fn found_without(rig: &mut Rig, settings: &[&str]) {
    let mut mouse = rig.model.mouse().expect("a mouse").clone();
    mouse.settings.retain(|spec| !settings.contains(&spec.id.as_str()));
    rig.told(Event::Mouse(mouse));
}

#[test]
fn a_mouse_without_a_battery_is_told_of_none() {
    let mut rig = Rig::ready();
    rig.battery(41);
    assert_eq!(rig.model.change(Change::Tray(true)), None);
    assert_eq!(rig.model.change(Change::LowBattery(true)), None);
    found_without(&mut rig, &[power::BATTERY]);
    rig.told(Event::Value(ValueRead { setting: STAGES.into(), value: stages(&[400, 800], 2) }));
    // What was read of the mouse before is no reading of this one.
    assert_eq!((rig.model.has_battery(), rig.model.battery(), rig.model.battery_read(0)), (false, None, None));
    assert_eq!(rig.model.tooltip(), "Myelin Mouse · Stage 2, 800 DPI");
    assert_eq!(rig.model.change(Change::LowBatteryAt(50)), None);
    assert!(told_of_the_battery(&rig).is_empty() && !rig.model.battery_is_low());
    let chosen = Settings { tray: true, low_battery: true, low_battery_at: 50, ..Settings::default() };
    assert_eq!(rig.model.settings(), &chosen, "kept for a mouse that has one");

    // The one that has a battery comes back, and what was chosen counts again.
    rig.told(Event::Mouse(rig.worker.snapshot().mouse.expect("a mouse")));
    rig.battery(45);
    assert_eq!((rig.model.has_battery(), told_of_the_battery(&rig).len()), (true, 1));
    assert_eq!(rig.model.settings(), &chosen);
    rig.leave();
}

#[test]
fn whether_there_is_a_battery_stays_as_it_was_while_the_mouse_is_away() {
    const AWAY: [Connection; 3] = [Connection::Asleep, Connection::Lost, Connection::SynapseRunning];
    let mut rig = Rig::ready();
    for has in [true, false] {
        if !has {
            found_without(&mut rig, &[power::BATTERY]);
        }
        for away in AWAY {
            rig.told(Event::Connection(away));
            assert_eq!(rig.model.has_battery(), has, "{away:?}");
        }
        rig.told(Event::Connection(Connection::Ready));
    }
    // Then none is known any more, and the next one may have a battery.
    for unknown in [Connection::NoMouse, Connection::Looking, Connection::Asleep, Connection::SynapseRunning] {
        rig.told(Event::Connection(unknown));
        assert!(rig.model.has_battery(), "{unknown:?}");
    }
    rig.leave();
}

#[test]
fn a_mouse_is_read_once_what_it_has_is() {
    let mut rig = Rig::ready();
    let value = || Event::Value(ValueRead { setting: STAGES.into(), value: stages(&[400, 800], 2) });
    rig.told(Event::Connection(Connection::NoMouse));
    assert!(!rig.model.has_first_values(), "no mouse");
    rig.told(Event::Connection(Connection::Ready));
    rig.told(Event::Mouse(rig.worker.snapshot().mouse.expect("a mouse")));
    rig.told(value());
    assert!(!rig.model.has_first_values(), "it has a battery, which was not read");
    rig.battery(41);
    assert!(rig.model.has_first_values());

    found_without(&mut rig, &[power::BATTERY]);
    assert!(!rig.model.has_first_values(), "its stages were not read");
    rig.told(value());
    assert!(rig.model.has_first_values(), "it has no battery to wait for");
    found_without(&mut rig, &[power::BATTERY, STAGES]);
    assert!(rig.model.has_first_values(), "nor stages");
    rig.leave();
}

#[test]
fn what_needs_the_tray_asks_for_it_and_goes_with_it() {
    let mut rig = Rig::ready();
    let question = rig.model.change(Change::LowBattery(true)).expect("the tray is off");
    assert_eq!(question.title, "Keep Myelin Mouse in the tray?");
    assert_eq!(
        question.text,
        "Low battery notification needs Myelin Mouse to stay in the tray after you close the window."
    );
    assert_eq!(question.button, "Keep in tray");
    assert_eq!(rig.model.settings(), &Settings::default(), "nothing before the answer");
    rig.model.answered(&rig.worker, question.asks);
    assert!(rig.model.settings().tray && rig.model.settings().low_battery);

    let question = rig.model.change(Change::Tray(false)).expect("something needs it");
    assert_eq!(
        (question.title.as_str(), question.button.as_str()),
        ("Switch off what needs the tray?", "Switch them off")
    );
    assert_eq!(question.text, "Low battery notification needs Myelin Mouse in the tray, so it switches off with it.");
    assert_eq!(rig.model.change(Change::StartWithWindows(true)), None, "the tray is on");
    let both = rig.model.change(Change::Tray(false)).expect("something needs it");
    assert_eq!(
        both.text,
        "Low battery notification and Start with Windows need Myelin Mouse in the tray, so they switch off with it."
    );
    rig.model.answered(&rig.worker, both.asks);
    assert_eq!(rig.model.settings(), &Settings::default());
    let question = rig.model.change(Change::StartWithWindows(true)).expect("the tray is off");
    assert!(question.text.starts_with("Start with Windows needs"));
    assert_eq!(rig.model.change(Change::LowBattery(false)), None);
    assert!(rig.model.notices().is_empty(), "the switch is the answer");
    rig.leave();
}

#[test]
fn a_setting_of_the_program_that_is_not_saved_is_told() {
    let mut rig = Rig::ready();
    rig.windows.refuses(Refusal::RunEntry, true);
    let asks = rig.model.change(Change::StartWithWindows(true)).expect("the tray is off").asks;
    rig.model.answered(&rig.worker, asks);
    let text = "Couldn't change this setting of Myelin Mouse. Windows didn't let Myelin Mouse save it, so nothing was \
                changed.";
    assert_eq!(rig.last(), (Kind::Failed, text, None));
    assert_eq!(rig.model.settings(), &Settings::default(), "nor is the tray left on");
    assert_eq!(rig.model.change(Change::LowBatteryAt(9)), None);
    assert_eq!(
        (rig.model.settings().low_battery_at, rig.says()),
        (15, vec![words::LEVELS]),
        "in the place of the last"
    );
    assert_eq!(rig.model.change(Change::LowBatteryAt(20)), None);
    assert!(rig.model.notices().is_empty(), "the next one went well");
    // The file cannot be written.
    std::fs::remove_file(rig.folder.0.join("settings.ini")).expect("saved before");
    std::fs::create_dir(rig.folder.0.join("settings.ini")).expect("in the way");
    assert_eq!(rig.model.change(Change::LowBatteryAt(30)), None);
    assert_eq!((rig.model.settings().low_battery_at, rig.says()), (20, vec![text]));
    rig.leave();
}

#[test]
fn pointer_precision_is_shown_as_windows_has_it() {
    let mut rig = Rig::ready();
    rig.windows.precision(true);
    assert!(!rig.model.pointer_precision(), "read again when the window comes to the front");
    rig.model.look_at_windows();
    assert!(rig.model.pointer_precision() && !rig.model.pointer_is_faster(), "only over Bluetooth");
    rig.model.snapshot.mouse.as_mut().expect("a mouse").connection = "bluetooth".into();
    assert!(rig.model.pointer_is_faster());
    rig.model.set_pointer_precision(false);
    assert_eq!(rig.last(), (Kind::Done, "Enhance pointer precision is off in Windows", None));
    assert!(!rig.model.pointer_precision() && !rig.model.pointer_is_faster());
    rig.windows.refuses(Refusal::Precision, true);
    rig.model.set_pointer_precision(true);
    let text =
        "Couldn't change Enhance pointer precision. Windows didn't take the change. You can change it in Windows' \
                mouse settings, under Pointer Options.";
    assert_eq!(rig.last(), (Kind::Failed, text, None));
    assert!(!rig.model.pointer_precision());
    rig.windows.refuses(Refusal::Precision, false);
    rig.model.set_pointer_precision(true);
    assert_eq!(rig.says(), ["Enhance pointer precision is on in Windows"]);
    rig.leave();
}

#[test]
fn a_program_that_begins_late_knows_what_there_is() {
    let mut rig = Rig::ready();
    rig.until("all of it is told", |m| m.battery().is_some() && !m.snapshot().lighting.is_empty());
    let store = Store::open(rig.folder.0.join("settings.ini"));
    rig.model = Model::new(rig.worker.snapshot(), store, Arc::clone(&rig.windows) as _);
    assert_eq!(rig.model.serial.as_deref(), Some("RECORDED0001"));
    assert_eq!((rig.model.words().name(TOP), rig.model.is_usable(SLEEP)), ("Top button".into(), true));
    rig.change(SLEEP, n(600));
    assert_eq!(rig.last(), (Kind::Done, "Sleep timer set to 10 min", Some(Help::Undo)));
    rig.end();
}

#[test]
fn a_mouse_that_goes_leaves_nothing_behind_but_its_names() {
    let mut rig = Rig::ready();
    rig.until("the light is remembered", |m| !m.snapshot().lighting.is_empty());
    rig.mouse.unplug();
    rig.worker.look_now();
    rig.until("it is gone", |m| m.connection() == Connection::NoMouse);
    assert!(rig.model.snapshot().lighting.is_empty());
    assert!(rig.model.mouse().is_none() && rig.model.battery().is_none() && rig.model.value(SLEEP).is_none());
    rig.change(TOP, Value::Action(Action::Nothing));
    assert_eq!(rig.says(), [format!("Couldn't change the top button. {STOPPED}")]);
    rig.mouse.plug_in();
    rig.worker.look_now();
    rig.until("it is back", |m| m.connection() == Connection::Ready);
    rig.end();
}
