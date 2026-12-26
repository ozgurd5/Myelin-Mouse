//! The worker with the recorded mouse over Bluetooth: every setting, what only the receiver reaches, and the settings a
//! mouse loses by falling asleep.

mod common;

use std::time::Duration;

use common::{quick, rig, Rig, Scratch};
use myelin_core::features::{power, report_rate, sensitivity};
use myelin_core::session::Over;
use myelin_core::value::{Action, Dpi, Effect, Rgb, Stages};
use myelin_core::{Code, Value};
use myelin_host::contract::{RepairEvent, WritePhase};
use myelin_host::recorded::{Cell, Lost, Recorded};
use myelin_host::{Connection, Event};

const TOP: &str = "buttons.top";
const EFFECT: &str = "lighting.wheel.effect";
const BRIGHTNESS: &str = "lighting.wheel.brightness";
const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

/// A mouse on Bluetooth alone, its receiver not plugged in.
fn on_bluetooth() -> Recorded {
    let mouse = Recorded::new();
    mouse.unplug();
    mouse.answers_on(&[Over::Bluetooth]);
    mouse
}

fn ready(folder: &Scratch, mouse: &Recorded) -> Rig {
    let rig = rig(folder.path(), mouse, quick());
    rig.until(Connection::Ready);
    rig
}

fn repaired(rig: &Rig) -> RepairEvent {
    rig.wait("a repair", |event| match event {
        Event::Repaired(event) => Some(event.clone()),
        _ => None,
    })
}

/// Lets some looks for the mouse pass.
fn some_looks(mouse: &Recorded) {
    let looks = mouse.looks();
    while mouse.looks() < looks + 3 {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The mouse falls asleep, and the app notices.
fn lose(rig: &Rig) {
    rig.mouse.sleep();
    rig.worker.refresh();
    rig.until(Connection::Lost);
}

/// Another value than `now` that the app may write.
fn another(setting: &str, now: &Value) -> Value {
    match now {
        Value::Stages(stages) => {
            let mut stages: Stages = stages.clone();
            stages.stages.truncate(4);
            stages.stages[0] = Dpi { x: 450, y: 900 };
            stages.active = 2;
            Value::Stages(stages)
        }
        Value::Number(_) => Value::Number(600),
        Value::Level(_) => Value::Level(0x21),
        Value::Action(_) if setting == TOP => Value::Action(Action::Key { modifiers: 1, key: 0x68 }),
        Value::Action(_) => Value::Action(Action::Media { usage: 0x018A }),
        Value::Effect(_) => Value::Effect(Effect::Reactive { colour: RED, speed: 2 }),
        other => panic!("{setting} holds {other:?}"),
    }
}

#[test]
fn the_same_values_are_read_as_through_the_receiver_but_for_the_report_rate() {
    let (one, two) = (Scratch::new(), Scratch::new());
    let receiver = ready(&one, &Recorded::new());
    let mut wanted = receiver.worker.snapshot();
    wanted.values.remove(report_rate::SETTING);
    let bluetooth = ready(&two, &on_bluetooth());
    let found = bluetooth.worker.snapshot();
    assert_eq!(found.values, wanted.values);
    let mouse = found.mouse.expect("found");
    assert_eq!((mouse.connection.as_str(), mouse.vendor_id, mouse.product_id), ("bluetooth", 0x068E, 0x00BA));
    assert_eq!(mouse.unreachable, [report_rate::SETTING]);
    assert_eq!(found.battery.map(|b| b.percent), Some(41));
    receiver.end();
    bluetooth.end();
}

#[test]
fn every_setting_is_changed_and_undone() {
    let folder = Scratch::new();
    let rig = ready(&folder, &on_bluetooth());
    let start = rig.worker.snapshot();
    let mouse = start.mouse.expect("found");
    let settings: Vec<&str> = mouse
        .settings
        .iter()
        .filter(|s| s.writable && !mouse.unreachable.contains(&s.id))
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(settings.len(), 13, "eight buttons, the light's two, sleep, low power and the stages: {settings:?}");
    for setting in settings {
        let ticket = rig.change(setting, another(setting, &start.values[setting]));
        let undo = rig.worker.undo(ticket);
        assert!(matches!(rig.ended(undo), WritePhase::Confirmed { after, .. } if after == start.values[setting]));
    }
    assert_eq!(rig.worker.snapshot().values, start.values);
    rig.end();
}

#[test]
fn the_report_rate_is_refused_with_nothing_sent() {
    let folder = Scratch::new();
    let rig = ready(&folder, &on_bluetooth());
    let ticket = rig.worker.set(report_rate::SETTING, Value::Number(500));
    assert!(matches!(rig.ended(ticket), WritePhase::Failed { code: Code::Forbidden, .. }));
    assert!(rig.mouse.writes().is_empty());
    rig.end();
}

#[test]
fn the_receiver_is_looked_for_first() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    mouse.answers_on(&[Over::Bluetooth, Over::Receiver]);
    let rig = ready(&folder, &mouse);
    assert_eq!(rig.worker.snapshot().mouse.expect("found").connection, "receiver");
    rig.end();
}

#[test]
fn a_mouse_on_bluetooth_is_found_while_its_receiver_is_still_plugged_in() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    mouse.answers_on(&[Over::Bluetooth]);
    let rig = ready(&folder, &mouse);
    assert_eq!(rig.worker.snapshot().mouse.expect("found").connection, "bluetooth");
    rig.end();
}

#[test]
fn a_paired_mouse_that_does_not_answer_is_asleep_and_not_absent() {
    let folder = Scratch::new();
    let mouse = on_bluetooth();
    mouse.sleep();
    let rig = rig(folder.path(), &mouse, quick());
    rig.until(Connection::Asleep);
    some_looks(&mouse); // by itself, as Windows tells nothing when it wakes
    mouse.wake();
    rig.until(Connection::Ready);
    // One that Windows does not know is absent, and waited for.
    mouse.unpair();
    lose(&rig);
    rig.until(Connection::NoMouse);
    std::thread::sleep(quick().look_after_news + quick().look_again * 3);
    let looks = mouse.looks();
    std::thread::sleep(quick().look_again * 10);
    assert_eq!(mouse.looks(), looks);
    rig.end();
}

#[test]
fn undo_all_names_the_report_rate_only_when_it_was_changed() {
    for changed in [true, false] {
        let folder = Scratch::new();
        let mouse = Recorded::new();
        let rig = ready(&folder, &mouse);
        rig.change(power::SLEEP, Value::Number(600));
        if changed {
            rig.change(report_rate::SETTING, Value::Number(500));
        }
        mouse.unplug();
        mouse.answers_on(&[Over::Bluetooth]);
        rig.worker.look_now();
        rig.until(Connection::Ready);
        let expected: Vec<&str> = if changed { vec![power::SLEEP, report_rate::SETTING] } else { vec![power::SLEEP] };
        let mut preview: Vec<String> =
            rig.worker.undo_preview().expect("a point").changes.into_iter().map(|c| c.setting).collect();
        preview.sort();
        assert_eq!(preview, expected);
        let done = rig.undone_all(rig.worker.undo_all());
        assert_eq!(done.restored, [power::SLEEP]);
        let failed: Vec<(&str, Code)> = done.failed.iter().map(|f| (f.setting.as_str(), f.code)).collect();
        assert_eq!(failed, if changed { vec![(report_rate::SETTING, Code::Forbidden)] } else { vec![] });
        rig.end();
    }
}

// ---- settings lost by falling asleep

/// Settings unlike the factory's in every group.
fn own_settings(rig: &Rig) {
    rig.change(TOP, Value::Action(Action::Media { usage: 0x018A }));
    rig.change("buttons.thumb_back", Value::Action(Action::Nothing));
    rig.change(BRIGHTNESS, Value::Level(200));
    rig.change(EFFECT, Value::Effect(Effect::Static { colour: RED }));
    rig.change(power::LOW_POWER, Value::Level(20));
}

#[test]
fn settings_lost_in_its_sleep_are_put_back_when_it_answers() {
    let groups: [(Lost, &[&str]); 2] =
        [(Lost::Buttons, &["buttons.thumb_back", TOP, BRIGHTNESS, EFFECT]), (Lost::LowPower, &[power::LOW_POWER])];
    for (lost, settings) in groups {
        let folder = Scratch::new();
        let rig = ready(&folder, &on_bluetooth());
        own_settings(&rig);
        let mut held = rig.worker.snapshot().values;
        lose(&rig);
        // Woken with its own DPI button, which also makes another stage active.
        let mut stages = rig.mouse.holds(Cell::STAGES);
        stages[0] = 1;
        rig.mouse.hold(Cell::STAGES, &stages);
        rig.mouse.hold(Cell::DPI, &[0x01, 0x90, 0x01, 0x90]);
        rig.mouse.wake_having_lost(lost);
        let mut event = repaired(&rig);
        event.restored.sort();
        assert_eq!(event.restored, settings);
        assert!(event.failed.is_empty(), "{:?}", event.failed);
        if let Some(Value::Stages(stages)) = held.get_mut(sensitivity::STAGES) {
            stages.active = 1;
        }
        held.insert(sensitivity::CURRENT.into(), Value::Dpi(Dpi { x: 400, y: 400 }));
        assert_eq!(rig.worker.snapshot().values, held, "all as before, but for the stage chosen on the mouse");
        let kept = rig.worker.snapshot().lighting[EFFECT].clone();
        assert_eq!(kept.lit, Some(Effect::Static { colour: RED }), "the factory's effect was nobody's choice");
        rig.end();
    }
}

#[test]
fn stages_that_were_lost_go_back_with_the_stage_chosen_on_the_mouse_since() {
    let folder = Scratch::new();
    let rig = ready(&folder, &on_bluetooth());
    lose(&rig);
    // Other values in the first stage, and that one active.
    let mut stages = rig.mouse.holds(Cell::STAGES);
    stages[0] = 1;
    stages[3..7].copy_from_slice(&[0x03, 0x20, 0x03, 0x20]);
    rig.mouse.hold(Cell::STAGES, &stages);
    rig.mouse.wake();
    assert_eq!(repaired(&rig).restored, [sensitivity::STAGES]);
    let Some(Value::Stages(now)) = rig.value(sensitivity::STAGES) else { panic!("no stages") };
    assert_eq!((now.stages[0], now.active), (Dpi { x: 400, y: 400 }, 1));
    rig.end();
}

#[test]
fn a_repair_the_mouse_interrupts_is_finished_the_next_time() {
    let folder = Scratch::new();
    let rig = ready(&folder, &on_bluetooth());
    own_settings(&rig);
    let held = rig.worker.snapshot().values;
    lose(&rig);
    rig.mouse.stop_at_write();
    rig.mouse.wake_having_lost(Lost::Buttons);
    // The first write of the repair is made; the mouse falls asleep in the second.
    assert!(rig.mouse.stopped());
    rig.mouse.stop_at_write();
    rig.mouse.go();
    assert!(rig.mouse.stopped());
    rig.mouse.sleep();
    rig.mouse.go();
    let first = repaired(&rig);
    assert_eq!((first.restored.len(), first.failed.len()), (1, 0), "what is still owed is no failure: {first:?}");
    rig.until(Connection::Lost);
    rig.mouse.wake();
    let second = repaired(&rig);
    assert_eq!((second.restored.len(), second.failed.len()), (3, 0), "{second:?}");
    assert_eq!(rig.worker.snapshot().values, held);
    rig.end();
}

#[test]
fn settings_lost_are_put_back_also_when_it_slept_again_while_it_was_read() {
    let folder = Scratch::new();
    let rig = ready(&folder, &on_bluetooth());
    own_settings(&rig);
    let held = rig.worker.snapshot().values;
    lose(&rig);
    // It answers long enough to tell who it is and some of its buttons, which are the factory's now.
    rig.mouse.sleep_after(12);
    rig.mouse.wake_having_lost(Lost::Buttons);
    rig.wait("a button of the factory's", |event| match event {
        Event::Value(read) => (read.setting == "buttons.thumb_back" && read.value != held[&read.setting]).then_some(()),
        _ => None,
    });
    some_looks(&rig.mouse); // it was lost all the while, and sleeps again
    rig.mouse.wake();
    assert_eq!(repaired(&rig).restored.len(), 4);
    assert_eq!(rig.worker.snapshot().values, held);
    rig.end();
}

#[test]
fn after_a_repair_undo_all_goes_back_to_the_start_and_not_to_the_factory() {
    let folder = Scratch::new();
    let mouse = on_bluetooth();
    mouse.hold(Cell::LOW_POWER, &[20]);
    let rig = ready(&folder, &mouse);
    lose(&rig);
    mouse.wake_having_lost(Lost::LowPower);
    repaired(&rig);
    rig.change(power::LOW_POWER, Value::Level(30));
    let done = rig.undone_all(rig.worker.undo_all());
    assert_eq!(done.restored, [power::LOW_POWER]);
    assert_eq!(mouse.holds(Cell::LOW_POWER), [20]);
    rig.end();
}

/// Values that somebody gave the mouse while the app could not see it stay.
fn stays(rig: &Rig) {
    rig.mouse.forget();
    rig.mouse.hold(Cell::LOW_POWER, &[77]);
}

fn nothing_was_put_back(rig: &Rig) {
    rig.until(Connection::Ready);
    assert_eq!(rig.value(power::LOW_POWER), Some(Value::Level(77)));
    rig.change(power::SLEEP, Value::Number(600)); // whatever followed the reading is over
    assert_eq!(rig.mouse.writes().len(), 1, "only the change just made: {:?}", rig.mouse.writes());
}

#[test]
fn a_mouse_that_was_not_there_is_not_repaired() {
    let folder = Scratch::new();
    let rig = ready(&folder, &on_bluetooth());
    own_settings(&rig);
    rig.mouse.unpair();
    lose(&rig);
    rig.until(Connection::NoMouse);
    stays(&rig);
    rig.mouse.answers_on(&[Over::Bluetooth]);
    rig.mouse.wake();
    rig.worker.look_now();
    nothing_was_put_back(&rig);
    rig.end();
}

#[test]
fn a_mouse_that_synapse_had_is_not_repaired() {
    let folder = Scratch::new();
    let rig = ready(&folder, &on_bluetooth());
    own_settings(&rig);
    rig.system.synapse(true);
    rig.worker.refresh();
    rig.until(Connection::SynapseRunning);
    stays(&rig);
    rig.system.synapse(false);
    nothing_was_put_back(&rig);
    rig.end();
}

#[test]
fn through_the_receiver_nothing_is_put_back() {
    let folder = Scratch::new();
    let rig = ready(&folder, &Recorded::new());
    own_settings(&rig);
    lose(&rig);
    stays(&rig);
    rig.mouse.wake();
    nothing_was_put_back(&rig);
    rig.end();
}
