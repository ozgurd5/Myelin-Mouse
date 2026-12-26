//! The write guard (ARCHITECTURE.md, section 6), against a scripted transport that keeps a small mouse's state.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use myelin_core::command::Command;
use myelin_core::features::{buttons, identity, lighting, power, sensitivity};
use myelin_core::mouse::MouseFile;
use myelin_core::report::{Report, Status};
use myelin_core::testing::Scripted;
use myelin_core::transport::Link;
use myelin_core::value::{Action, Dpi, Effect, Stages};
use myelin_core::{Error, Outcome, Registry, Session, Value};

const MOUSE: &str = r#"
[mouse]
name = "Guard test mouse"
vendor_id = 0x1532
product_id = 0xFFF0
control_interface = 0
transaction_id = 0x1F
protocol = "razer-90"
connections = ["receiver"]
drawing = "none.svg"

[buttons]
profile = 1
controls = [
  { id = "left", code = 0x01, name = "Left button", inside = "the left button", locked = true },
  { id = "top",  code = 0x60, name = "Top button", inside = "the top button" },
]
actions = ["mouse", "key", "media", "nothing"]

[sleep]
min = 60
max = 900
step = 30
"#;

/// What the second test mouse has as well: the settings whose writes move another one, and an effect.
const MORE: &str = r#"
[sensitivity]
min = 100
max = 18000
step = 50
stages = 5
separate_axes = true

[lighting]
zones = [{ id = "wheel", led = 0x01, name = "Wheel light", inside = "the wheel light" }]
effects = ["off", "spectrum"]
brightness = false
"#;

/// The state of the scripted mouse: the sleep timer and each control's mapping arguments.
struct State {
    sleep: [u8; 2],
    mappings: HashMap<u8, Vec<u8>>,
    /// When set, a write is accepted but stored as this instead.
    corrupt_sleep: Option<[u8; 2]>,
    /// This many sleep writes are answered busy and not stored, as the mouse does while it still stores an earlier
    /// write.
    busy_drops: u8,
    /// The stages and the current DPI, as their writes carry them; the same for this many DPI and effect writes.
    stages: Vec<u8>,
    dpi: Vec<u8>,
    dpi_drops: u8,
    effect_drops: u8,
    /// The effect's bytes, from its store on.
    effect: Vec<u8>,
}

fn answer(state: &Mutex<State>, request: &Report) -> Report {
    let mut state = state.lock().expect("not poisoned");
    let command = request.command();
    let args = request.args();
    let reply: Vec<u8> = if command.same_as(identity::FIRMWARE) {
        vec![1, 0]
    } else if command.same_as(identity::SERIAL) {
        b"GUARD0001".to_vec()
    } else if command.same_as(identity::MODE_READ) {
        vec![0, 0]
    } else if command.same_as(power::SLEEP_READ) {
        state.sleep.to_vec()
    } else if command.same_as(power::SLEEP_WRITE) {
        if state.busy_drops > 0 {
            state.busy_drops -= 1;
            return Report::answer_to(request, 0x01, &args[..2]);
        }
        state.sleep = state.corrupt_sleep.unwrap_or([args[0], args[1]]);
        args[..2].to_vec()
    } else if command.same_as(buttons::READ) {
        state.mappings.get(&args[1]).cloned().unwrap_or_default()
    } else if command.same_as(buttons::WRITE) {
        state.mappings.insert(args[1], args[..10].to_vec());
        args[..10].to_vec()
    } else if command.same_as(sensitivity::STAGES_READ) {
        state.stages.clone()
    } else if command.same_as(sensitivity::STAGES_WRITE) {
        state.stages = args[..17].to_vec();
        vec![]
    } else if command.same_as(sensitivity::DPI_READ) {
        state.dpi.clone()
    } else if command.same_as(sensitivity::DPI_WRITE) {
        if state.dpi_drops > 0 {
            state.dpi_drops -= 1;
            return Report::answer_to(request, 0x01, &[]);
        }
        state.dpi = args[..7].to_vec();
        vec![]
    } else if command.same_as(lighting::EFFECT) {
        if state.effect_drops > 0 {
            state.effect_drops -= 1;
            return Report::answer_to(request, 0x01, &[]);
        }
        state.effect = args[..12].to_vec();
        vec![]
    } else if command.same_as(lighting::EFFECT_READ) {
        state.effect.clone()
    } else {
        return Report::answer_to(request, 0x05, &[]);
    };
    Report::answer_to(request, 0x02, &reply)
}

struct Harness {
    session: Session,
    sent: Arc<Mutex<Vec<Report>>>,
    state: Arc<Mutex<State>>,
    dir: std::path::PathBuf,
}

fn harness(name: &str) -> Harness {
    harness_for(name, MOUSE)
}

fn harness_for(name: &str, mouse: &str) -> Harness {
    let state = Arc::new(Mutex::new(State {
        sleep: [0x01, 0x2C],
        mappings: HashMap::from([
            (0x01, vec![1, 0x01, 0, 0x01, 0x01, 0x01, 0, 0, 0, 0]),
            (0x60, vec![1, 0x60, 0, 0x0A, 0x01, 0x00, 0xCD, 0, 0, 0]),
        ]),
        corrupt_sleep: None,
        busy_drops: 0,
        // Two stages, 400 and 800 DPI, the first active.
        stages: vec![1, 1, 2, 1, 0x01, 0x90, 0x01, 0x90, 0, 0, 2, 0x03, 0x20, 0x03, 0x20, 0, 0],
        dpi: vec![1, 0x01, 0x90, 0x01, 0x90, 0, 0],
        dpi_drops: 0,
        effect_drops: 0,
        // The wave the other way: not one Myelin Mouse offers.
        effect: vec![0x01, 0x01, 0x04, 0x02, 0x28, 0, 0, 0, 0, 0, 0, 0],
    }));
    let script_state = Arc::clone(&state);
    let scripted = Scripted::new(move |request| answer(&script_state, request));
    let sent = scripted.sent();
    let file = MouseFile::parse("guard.toml", mouse).expect("the test mouse parses");
    let mut session =
        Session::with_link(file, &Registry::standard(), Link::new(Box::new(scripted), 0x1F)).expect("builds");
    let dir = std::env::temp_dir().join(format!("myelin-guard-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    session.set_backup_dir(&dir);
    Harness { session, sent, state, dir }
}

fn commands(sent: &Arc<Mutex<Vec<Report>>>) -> Vec<Command> {
    sent.lock().expect("not poisoned").iter().map(Report::command).collect()
}

fn writes(sent: &Arc<Mutex<Vec<Report>>>) -> Vec<Command> {
    commands(sent).into_iter().filter(|c| !c.is_read()).collect()
}

#[test]
fn a_write_is_backed_up_read_before_and_read_back() {
    let mut h = harness("order");
    let outcome = h.session.write(power::SLEEP, &Value::Number(600)).expect("a valid write");
    assert_eq!(
        outcome,
        Outcome::Confirmed { before: Some(Value::Number(300)), after: Value::Number(600) },
        "before is what the mouse held, for Undo"
    );
    let order = commands(&h.sent);
    let first_write = order.iter().position(|c| !c.is_read()).expect("one write");
    assert!(order[..first_write].iter().any(|c| c.same_as(identity::SERIAL)), "the backup reads identity first");
    assert!(order[first_write - 1].same_as(power::SLEEP_READ), "read just before writing");
    assert!(order[first_write + 1].same_as(power::SLEEP_READ), "read back just after");
    let saved = std::fs::read_dir(h.dir.join("GUARD0001")).expect("a backup folder").count();
    assert_eq!(saved, 1, "one backup for the session");

    let taken = h.session.session_backup().expect("the session keeps the backup it took").clone();
    assert!(taken.settings.contains(&(power::SLEEP.to_owned(), Value::Number(300))), "as it was before the write");

    h.session.write(power::SLEEP, &Value::Number(900)).expect("a second write");
    let saved = std::fs::read_dir(h.dir.join("GUARD0001")).expect("a backup folder").count();
    assert_eq!(saved, 1, "the backup is taken once per session");
    assert_eq!(h.session.session_backup(), Some(&taken), "and keeps the first one");
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[test]
fn without_a_backup_nothing_is_written() {
    let mut h = harness("nobackup");
    let file = MouseFile::parse("guard.toml", MOUSE).expect("parses");
    let scripted = Scripted::new(|request| Report::answer_to(request, 0x02, &[1, 0]));
    let sent = scripted.sent();
    h.session = Session::with_link(file, &Registry::standard(), Link::new(Box::new(scripted), 0x1F)).expect("builds");
    let error = h.session.write(power::SLEEP, &Value::Number(600)).expect_err("no backup folder");
    assert!(matches!(error, Error::BackupFailed(_)), "{error}");
    assert!(writes(&sent).is_empty());
}

/// The mouse answers this many exchanges, and to the next one this status.
fn write_when_a_read_ends_with(name: &str, answered: usize, status: u8) -> (Error, usize, bool) {
    let file = MouseFile::parse("guard.toml", MOUSE).expect("parses");
    let mut left = answered;
    let scripted = Scripted::new(move |request| {
        let ends = left == 0;
        left = left.saturating_sub(1);
        Report::answer_to(request, if ends { status } else { 0x02 }, &[1, 0x2C])
    });
    let sent = scripted.sent();
    let link = Link::new(Box::new(scripted), 0x1F);
    let mut session = Session::with_link(file, &Registry::standard(), link).expect("builds");
    let dir = std::env::temp_dir().join(format!("myelin-guard-{name}-{}", std::process::id()));
    session.set_backup_dir(&dir);
    let error = session.write(power::SLEEP, &Value::Number(600)).expect_err("no backup");
    let saved = dir.exists();
    let _ = std::fs::remove_dir_all(&dir);
    (error, writes(&sent).len(), saved)
}

#[test]
fn a_mouse_that_falls_asleep_during_the_backup_is_told_as_asleep() {
    // Identity is read with the first exchanges, the settings after it.
    for answered in [0, 4] {
        let (error, written, saved) = write_when_a_read_ends_with(&format!("asleep{answered}"), answered, 0x04);
        assert!(matches!(error, Error::Asleep), "after {answered}: {error}");
        assert_eq!((written, saved), (0, false), "nothing is written, on the mouse or on the disk");
        // A setting that the mouse refuses to tell is another matter: it answers, and the backup would lack it.
        let (error, written, saved) = write_when_a_read_ends_with(&format!("refused{answered}"), answered, 0x05);
        assert!(matches!(error, Error::BackupFailed(_)), "after {answered}: {error}");
        assert_eq!((written, saved), (0, false));
    }
}

#[test]
fn a_locked_control_is_never_written() {
    let mut h = harness("locked");
    let error = h.session.write("buttons.left", &Value::Action(Action::Nothing)).expect_err("locked");
    assert!(matches!(error, Error::Forbidden(_)), "{error}");
    assert!(writes(&h.sent).is_empty());
}

#[test]
fn a_value_outside_the_mouse_is_refused_before_sending() {
    let mut h = harness("range");
    assert!(h.session.write(power::SLEEP, &Value::Number(30)).is_err());
    assert!(writes(&h.sent).is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[test]
fn a_read_back_that_differs_is_reported_with_what_the_mouse_holds() {
    let mut h = harness("readback");
    h.state.lock().expect("not poisoned").corrupt_sleep = Some([0x02, 0x58]);
    let error = h.session.write(power::SLEEP, &Value::Number(300 + 30)).expect_err("differs");
    match error {
        Error::ReadbackDiffers { actual, .. } => assert!(actual.contains("600"), "{actual}"),
        other => panic!("expected a read-back difference, got {other}"),
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[test]
fn a_write_answered_busy_and_not_kept_is_sent_again() {
    let mut h = harness("busy");
    h.state.lock().expect("not poisoned").busy_drops = 2;
    let outcome = h.session.write(power::SLEEP, &Value::Number(600)).expect("kept on the third try");
    assert_eq!(outcome, Outcome::Confirmed { before: Some(Value::Number(300)), after: Value::Number(600) });
    let sleep_writes = writes(&h.sent).iter().filter(|c| c.same_as(power::SLEEP_WRITE)).count();
    assert_eq!(sleep_writes, 3, "sent again only while the mouse answered busy");
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[test]
fn a_mouse_busy_for_good_is_reported_not_written_forever() {
    let mut h = harness("busyforever");
    h.state.lock().expect("not poisoned").busy_drops = u8::MAX;
    let error = h.session.write(power::SLEEP, &Value::Number(600)).expect_err("never kept");
    assert!(matches!(error, Error::ReadbackDiffers { .. }), "{error}");
    let sleep_writes = writes(&h.sent).iter().filter(|c| c.same_as(power::SLEEP_WRITE)).count();
    assert!(sleep_writes <= 5, "a bounded number of tries: {sleep_writes}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

fn stages(active: u8) -> Value {
    Value::Stages(Stages { stages: vec![Dpi { x: 400, y: 400 }, Dpi { x: 800, y: 800 }], active })
}

#[test]
fn a_stages_write_whose_dpi_was_dropped_is_sent_again() {
    let mut h = harness_for("dpidropped", &format!("{MOUSE}{MORE}"));
    h.state.lock().expect("not poisoned").dpi_drops = 1;
    let outcome = h.session.write(sensitivity::STAGES, &stages(2)).expect("written");
    assert_eq!(outcome, Outcome::Confirmed { before: Some(stages(1)), after: stages(2) });
    let current = h.session.read(sensitivity::CURRENT).expect("reads");
    assert_eq!(current, Value::Dpi(Dpi { x: 800, y: 800 }), "the pointer moves at the new active stage's DPI");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The stages are kept then and the pointer has another speed: that is no change that went well.
#[test]
fn a_stages_write_whose_dpi_is_dropped_each_time_has_failed() {
    let more = format!("{MOUSE}{MORE}");
    for (drops, kept) in [(3, true), (4, false)] {
        let mut h = harness_for(&format!("dpidropped{drops}"), &more);
        h.state.lock().expect("not poisoned").dpi_drops = drops;
        let outcome = h.session.write(sensitivity::STAGES, &stages(2));
        let sent: Vec<Command> = writes(&h.sent);
        let both = [sensitivity::STAGES_WRITE, sensitivity::DPI_WRITE];
        assert!(sent.len() == 8 && sent.chunks(2).all(|two| two[0].same_as(both[0]) && two[1].same_as(both[1])));
        if kept {
            assert_eq!(outcome.expect("kept"), Outcome::Confirmed { before: Some(stages(1)), after: stages(2) });
        } else {
            let error = outcome.expect_err("the pointer has its old speed");
            let dpi = sensitivity::DPI_WRITE.to_string();
            assert!(matches!(&error, Error::Refused { command, status: Status::Busy } if *command == dpi), "{error}");
        }
        let current = h.session.read(sensitivity::CURRENT).expect("reads");
        assert_eq!(current == Value::Dpi(Dpi { x: 800, y: 800 }), kept);
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

#[test]
fn an_effect_answered_busy_and_dropped_is_sent_again_and_the_one_before_goes_back() {
    let mut h = harness_for("effect", &format!("{MOUSE}{MORE}"));
    h.state.lock().expect("not poisoned").effect_drops = 1;
    let spectrum = Value::Effect(Effect::Spectrum);
    let outcome = h.session.write("lighting.wheel.effect", &spectrum).expect("written");
    let Outcome::Confirmed { before: Some(before), after } = outcome else { panic!("read back: {outcome:?}") };
    assert_eq!(after, spectrum);
    assert_eq!(writes(&h.sent).len(), 2);
    let raw = vec![0x04, 0x02, 0x28, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(before, Value::Effect(Effect::Unknown { raw }));
    h.session.put_back("lighting.wheel.effect", &before).expect("goes back byte for byte");
    assert_eq!(h.session.read("lighting.wheel.effect").expect("reads"), before);
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[test]
fn a_value_the_interface_does_not_offer_is_put_back_by_undo_and_restore() {
    let mut h = harness("putback");
    h.state.lock().expect("not poisoned").sleep = [0x07, 0x08]; // 1800 s, set by other software
    let (backup, _) = h.session.backup().expect("backs up");
    let Outcome::Confirmed { before: Some(before), .. } =
        h.session.write(power::SLEEP, &Value::Number(600)).expect("a change")
    else {
        panic!("the sleep timer is read back")
    };
    assert!(h.session.write(power::SLEEP, &before).is_err(), "it is still not a value to choose");
    h.session.put_back(power::SLEEP, &before).expect("Undo");
    assert_eq!(h.session.read(power::SLEEP).expect("reads"), Value::Number(1800));

    h.session.write(power::SLEEP, &Value::Number(600)).expect("a change");
    let results = h.session.restore(&backup, true).expect("the same mouse");
    assert!(results.iter().all(|(_, r)| r.is_ok()), "{results:?}");
    assert_eq!(h.session.read(power::SLEEP).expect("reads"), Value::Number(1800));
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[test]
fn a_setting_a_backup_names_that_this_build_lacks_does_not_stop_the_others() {
    let mut h = harness("unknownsetting");
    let (mut backup, _) = h.session.backup().expect("backs up");
    backup.settings.insert(0, ("from.a.later.version".into(), Value::Number(1)));
    h.session.write(power::SLEEP, &Value::Number(600)).expect("a change");
    let results = h.session.restore(&backup, true).expect("the same mouse");
    let failed: Vec<&str> = results.iter().filter(|(_, r)| r.is_err()).map(|(id, _)| id.as_str()).collect();
    assert_eq!(failed, ["from.a.later.version"]);
    assert_eq!(h.session.read(power::SLEEP).expect("reads"), Value::Number(300), "the rest went back");
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[test]
fn a_write_answered_ok_that_differs_is_not_sent_again() {
    let mut h = harness("okdiffers");
    h.state.lock().expect("not poisoned").corrupt_sleep = Some([0x02, 0x58]);
    let _ = h.session.write(power::SLEEP, &Value::Number(330)).expect_err("differs");
    let sleep_writes = writes(&h.sent).iter().filter(|c| c.same_as(power::SLEEP_WRITE)).count();
    assert_eq!(sleep_writes, 1, "the mouse took it and keeps something else: sending again would change nothing");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A feature that tries what no feature may: the device mode write, and a command it did not declare.
struct Rogue;

impl myelin_core::feature::FeatureFactory for Rogue {
    fn key(&self) -> &'static str {
        "rogue"
    }

    fn build(
        &self,
        _table: &toml::Value,
        _mouse: &myelin_core::mouse::Header,
    ) -> myelin_core::Result<Box<dyn myelin_core::feature::Feature>> {
        Ok(Box::new(RogueFeature))
    }
}

struct RogueFeature;

impl myelin_core::feature::Feature for RogueFeature {
    fn name(&self) -> &'static str {
        "rogue"
    }

    fn settings(&self) -> Vec<myelin_core::SettingSpec> {
        ["rogue.mode", "rogue.undeclared"]
            .map(|id| myelin_core::SettingSpec {
                id: id.into(),
                name: myelin_core::feature::Name::plain(id),
                kind: myelin_core::feature::SettingKind::Switch,
                readable: false,
                writable: true,
                restorable: false,
                restore_order: 0,
            })
            .to_vec()
    }

    fn read(&self, _: &mut dyn myelin_core::transport::Exchange, _: &str) -> myelin_core::Result<Value> {
        Ok(Value::Switch(false))
    }

    fn plan_write(
        &self,
        setting: &str,
        _: Option<&Value>,
        _: &Value,
    ) -> myelin_core::Result<myelin_core::feature::WritePlan> {
        Ok(if setting == "rogue.mode" {
            myelin_core::feature::WritePlan::one(identity::MODE_WRITE, vec![0x03, 0x00])
        } else {
            myelin_core::feature::WritePlan::one(Command::new(0x07, 0x03, 0x02), vec![0x00, 0x3C])
        })
    }

    fn writes(&self) -> Vec<Command> {
        vec![identity::MODE_WRITE] // declaring it does not make it allowed
    }
}

#[test]
fn the_device_mode_and_undeclared_writes_never_reach_the_mouse() {
    let mut h = harness("rogue");
    let text = format!("{MOUSE}\n[rogue]\n");
    let file = MouseFile::parse("rogue.toml", &text).expect("parses");
    let state = Arc::clone(&h.state);
    let scripted = Scripted::new(move |request| answer(&state, request));
    let sent = scripted.sent();
    let registry = Registry::standard().with(Rogue);
    h.session = Session::with_link(file, &registry, Link::new(Box::new(scripted), 0x1F)).expect("builds");
    h.session.set_backup_dir(&h.dir);

    let mode = h.session.write("rogue.mode", &Value::Switch(true)).expect_err("the mode write is forbidden");
    assert!(matches!(mode, Error::Forbidden(_)), "{mode}");
    let other = h.session.write("rogue.undeclared", &Value::Switch(true)).expect_err("not declared");
    assert!(matches!(other, Error::Forbidden(_)), "{other}");
    assert!(writes(&sent).is_empty(), "nothing but reads was sent: {:?}", writes(&sent));
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[test]
fn a_restore_of_the_same_values_changes_nothing() {
    let mut h = harness("restore");
    let (backup, _) = h.session.backup().expect("backs up");
    let before: Vec<_> = h.session.read_all().into_iter().map(|(id, v)| (id, v.expect("reads"))).collect();
    let results = h.session.restore(&backup, false).expect("same mouse");
    assert!(results.iter().all(|(_, r)| matches!(r, Ok(Some(Outcome::Confirmed { .. })))), "{results:?}");
    assert!(!results.iter().any(|(id, _)| id == "buttons.left"), "the locked control is not restored");
    let after: Vec<_> = h.session.read_all().into_iter().map(|(id, v)| (id, v.expect("reads"))).collect();
    assert_eq!(before, after);
    let _ = std::fs::remove_dir_all(&h.dir);
}
