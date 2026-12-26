//! The modularity proof (ARCHITECTURE.md, section 4): a mouse nobody has, with a feature only it
//! has, added from outside the core. Nothing in `crates/core/src` knows either of them. Its file and its feature
//! plug in, read and write through the same write guard as the shipped ones, and no other mouse changes.
//!
//! The commands of the invented feature are invented too: this test never talks to a real mouse.

use std::sync::{Arc, Mutex};

use myelin_core::command::Command;
use myelin_core::feature::{args_of, config, Feature, FeatureFactory, Name, SettingKind, Unit, WritePlan};
use myelin_core::features::{identity, power};
use myelin_core::mouse::{embedded, Header, MouseFile};
use myelin_core::report::Report;
use myelin_core::testing::Scripted;
use myelin_core::transport::{Exchange, Link};
use myelin_core::{Error, Outcome, Registry, Result, Session, SettingSpec, Value};

/// The invented mouse: a standard feature (the sleep timer) and one only it has.
const IMAGINARY_MOUSE: &str = include_str!("devices/imaginary-mouse.toml");
const IMAGINARY_DRAWING: &str = include_str!("devices/imaginary-mouse.svg");

const TILT: &str = "tilt_wheel_speed";
const TILT_READ: Command = Command::new(0x02, 0x9A, 0x01);
const TILT_WRITE: Command = Command::new(0x02, 0x1A, 0x01);

/// The factory a contributor would write: the table's limits come from the mouse file.
struct TiltWheelSpeed;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TiltConfig {
    min: u8,
    max: u8,
}

impl FeatureFactory for TiltWheelSpeed {
    fn key(&self) -> &'static str {
        TILT
    }

    fn build(&self, table: &toml::Value, _mouse: &Header) -> Result<Box<dyn Feature>> {
        let TiltConfig { min, max } = config(table)?;
        Ok(Box::new(Tilt { min, max }))
    }
}

struct Tilt {
    min: u8,
    max: u8,
}

impl Feature for Tilt {
    fn name(&self) -> &'static str {
        TILT
    }

    fn settings(&self) -> Vec<SettingSpec> {
        vec![SettingSpec {
            id: TILT.into(),
            name: Name::new("Tilt wheel speed", "the tilt wheel speed"),
            kind: SettingKind::Range { min: self.min.into(), max: self.max.into(), step: 1, unit: Unit::None },
            readable: true,
            writable: true,
            restorable: true,
            restore_order: 30,
        }]
    }

    fn read(&self, link: &mut dyn Exchange, _setting: &str) -> Result<Value> {
        let answer = link.exchange(TILT_READ, &[])?;
        Ok(Value::Number(args_of(&answer, 1)?[0].into()))
    }

    fn plan_write(&self, setting: &str, _before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        match value {
            Value::Number(n) if (u32::from(self.min)..=u32::from(self.max)).contains(n) => {
                Ok(WritePlan::one(TILT_WRITE, vec![u8::try_from(*n).unwrap_or(self.max)]))
            }
            Value::Number(n) => Err(Error::out_of_range(setting, format!("{n} is outside {}–{}", self.min, self.max))),
            other => Err(myelin_core::feature::wrong_value(setting, other)),
        }
    }

    fn writes(&self) -> Vec<Command> {
        vec![TILT_WRITE]
    }
}

/// The invented mouse: its identity, its sleep timer and its tilt wheel speed.
struct Imaginary {
    sleep: [u8; 2],
    tilt: u8,
}

fn answer(state: &Mutex<Imaginary>, request: &Report) -> Report {
    let mut state = state.lock().expect("not poisoned");
    let command = request.command();
    let args = request.args();
    let reply: Vec<u8> = if command.same_as(identity::FIRMWARE) {
        vec![2, 1]
    } else if command.same_as(identity::SERIAL) {
        b"IMAGINARY01".to_vec()
    } else if command.same_as(identity::MODE_READ) {
        vec![0, 0]
    } else if command.same_as(power::SLEEP_READ) {
        state.sleep.to_vec()
    } else if command.same_as(power::SLEEP_WRITE) {
        state.sleep = [args[0], args[1]];
        args[..2].to_vec()
    } else if command.same_as(TILT_READ) {
        vec![state.tilt]
    } else if command.same_as(TILT_WRITE) {
        state.tilt = args[0];
        vec![args[0]]
    } else {
        return Report::answer_to(request, 0x05, &[]);
    };
    Report::answer_to(request, 0x02, &reply)
}

/// A session on the invented mouse, its state and every report sent to it.
type Built = (Session, Arc<Mutex<Imaginary>>, Arc<Mutex<Vec<Report>>>);

fn imaginary_session(registry: &Registry) -> Result<Built> {
    let state = Arc::new(Mutex::new(Imaginary { sleep: [0x01, 0x2C], tilt: 5 }));
    let script_state = Arc::clone(&state);
    let scripted = Scripted::new(move |request| answer(&script_state, request));
    let sent = scripted.sent();
    let file = MouseFile::parse("imaginary-mouse.toml", IMAGINARY_MOUSE)?;
    let session = Session::with_link(file, registry, Link::new(Box::new(scripted), 0x1F))?;
    Ok((session, state, sent))
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("myelin-modularity-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_feature_the_build_does_not_know_is_refused_naming_the_file() {
    let error = imaginary_session(&Registry::standard()).err().expect("the standard build has no tilt wheel speed");
    let text = error.to_string();
    assert!(text.contains("imaginary-mouse.toml") && text.contains("[tilt_wheel_speed]"), "{text}");
}

#[test]
fn an_added_feature_sits_beside_the_standard_ones() {
    let (session, _, _) = imaginary_session(&Registry::standard().with(TiltWheelSpeed)).expect("builds");
    let ids: Vec<String> = session.settings().into_iter().map(|s| s.id).collect();
    assert!(ids.contains(&TILT.to_owned()), "{ids:?}");
    assert!(ids.contains(&power::SLEEP.to_owned()), "the standard feature is still there: {ids:?}");
    assert!(ids.contains(&"identity".to_owned()), "identity is always added: {ids:?}");
}

#[test]
fn an_added_feature_reads_and_writes_through_the_write_guard() {
    let (mut session, state, sent) = imaginary_session(&Registry::standard().with(TiltWheelSpeed)).expect("builds");
    let dir = temp_dir("guard");
    session.set_backup_dir(&dir);

    assert_eq!(session.read(TILT).expect("reads"), Value::Number(5));
    let outcome = session.write(TILT, &Value::Number(8)).expect("writes");
    assert_eq!(outcome, Outcome::Confirmed { before: Some(Value::Number(5)), after: Value::Number(8) });
    assert_eq!(state.lock().expect("not poisoned").tilt, 8);

    let order: Vec<Command> = sent.lock().expect("not poisoned").iter().map(Report::command).collect();
    let at = order.iter().position(|c| c.same_as(TILT_WRITE)).expect("the write was sent");
    assert!(order[..at].iter().any(|c| c.same_as(identity::SERIAL)), "backed up first");
    assert!(order[at - 1].same_as(TILT_READ) && order[at + 1].same_as(TILT_READ), "read before and read back");

    let backups = std::fs::read_dir(dir.join("IMAGINARY01")).expect("a backup folder").count();
    assert_eq!(backups, 1);
    let error = session.write(TILT, &Value::Number(11)).expect_err("outside the file's limits");
    assert!(matches!(error, Error::OutOfRange { .. }), "{error}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_added_feature_is_backed_up_and_restored() {
    let (mut session, state, _) = imaginary_session(&Registry::standard().with(TiltWheelSpeed)).expect("builds");
    let dir = temp_dir("restore");
    session.set_backup_dir(&dir);
    let (backup, _) = session.backup().expect("backs up");
    assert!(backup.settings.iter().any(|(id, v)| id == TILT && *v == Value::Number(5)), "{:?}", backup.settings);

    session.write(TILT, &Value::Number(2)).expect("writes");
    let results = session.restore(&backup, true).expect("the same mouse");
    let tilt = results.iter().find(|(id, _)| id == TILT).expect("restored");
    assert!(matches!(tilt.1, Ok(Some(Outcome::Confirmed { .. }))), "{tilt:?}");
    assert_eq!(state.lock().expect("not poisoned").tilt, 5);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn adding_a_feature_changes_no_shipped_mouse() {
    let extended = Registry::standard().with(TiltWheelSpeed);
    for file in embedded().expect("the shipped files parse") {
        let name = file.file.clone();
        let quiet = || Link::new(Box::new(Scripted::new(|r| Report::answer_to(r, 0x05, &[]))), 0x1F);
        let standard = Session::with_link(file.clone(), &Registry::standard(), quiet()).expect("builds");
        let with_tilt = Session::with_link(file, &extended, quiet()).expect("builds");
        assert_eq!(standard.settings(), with_tilt.settings(), "{name}");
        assert!(!standard.settings().iter().any(|s| s.id == TILT), "{name}");
    }
}

#[test]
fn every_setting_a_mouse_lists_for_bluetooth_is_one_it_has() {
    for file in embedded().expect("the shipped files parse") {
        let Some(bluetooth) = file.header.bluetooth.clone() else { continue };
        let name = file.file.clone();
        let quiet = Link::new(Box::new(Scripted::new(|r| Report::answer_to(r, 0x05, &[]))), 0x1F);
        let session = Session::with_link(file, &Registry::standard(), quiet).expect("builds");
        let ids: Vec<String> = session.settings().into_iter().map(|s| s.id).collect();
        for listed in &bluetooth.settings {
            assert!(ids.contains(listed), "{name}: [mouse.bluetooth] lists {listed}, which this mouse does not have");
        }
    }
}

#[test]
fn the_invented_mouse_brings_its_own_drawing() {
    let file = MouseFile::parse("imaginary-mouse.toml", IMAGINARY_MOUSE).expect("parses");
    assert_eq!(file.header.drawing, "imaginary-mouse.svg");
    assert!(IMAGINARY_DRAWING.starts_with("<svg") && IMAGINARY_DRAWING.contains("id=\"body\""));
    assert!(myelin_core::mouse::drawing(&file.header.drawing).is_none(), "it is not shipped with the app");
}
