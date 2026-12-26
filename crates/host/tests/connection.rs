//! Finding the mouse, losing it and finding it again, with the recorded mouse on its receiver.

mod common;

use std::time::Duration;

use common::{quick, rig, Scratch};
use myelin_core::features::power;
use myelin_core::transport::Answer;
use myelin_core::value::{Effect, Rgb};
use myelin_core::{Code, Value};
use myelin_host::contract::WritePhase;
use myelin_host::recorded::{Cell, Recorded};
use myelin_host::{Beats, Connection, Event};

const EFFECT: &str = "lighting.wheel.effect";

#[test]
fn a_mouse_asleep_at_the_start_is_asleep_and_read_when_it_wakes() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    mouse.sleep();
    let rig = rig(folder.path(), &mouse, quick());
    rig.until(Connection::Asleep);
    mouse.wake();
    rig.until(Connection::Ready);
    assert_eq!(rig.value(power::SLEEP), Some(Value::Number(300)));
    rig.end();
}

#[test]
fn a_mouse_that_stops_answering_is_lost_keeps_its_values_and_is_read_anew() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    let rig = rig(folder.path(), &mouse, quick());
    rig.until(Connection::Ready);
    mouse.sleep();
    let ticket = rig.worker.set(power::SLEEP, Value::Number(600));
    assert!(matches!(rig.ended(ticket), WritePhase::Failed { code: Code::Asleep, value_now: None, .. }));
    let looks = mouse.looks();
    while mouse.looks() < looks + 3 {
        std::thread::sleep(Duration::from_millis(5));
    }
    let snapshot = rig.worker.snapshot();
    assert_eq!(snapshot.connection, Connection::Lost, "still lost after some looks, not asleep");
    assert_eq!(snapshot.values[power::SLEEP], Value::Number(300));
    mouse.hold(Cell::SLEEP, &[0x01, 0xE0]);
    mouse.wake();
    let mut told = Vec::new();
    rig.wait("Ready", |event| match event {
        Event::Connection(now) => {
            told.push(*now);
            (*now == Connection::Ready).then_some(())
        }
        _ => None,
    });
    assert_eq!(told, [Connection::Lost, Connection::Ready], "each told once");
    assert_eq!(rig.value(power::SLEEP), Some(Value::Number(480)), "without anybody asking");
    rig.end();
}

#[test]
fn a_mouse_that_is_not_there_is_not_looked_for_until_windows_tells_of_one() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    mouse.unplug();
    let rig = rig(folder.path(), &mouse, quick());
    rig.until(Connection::NoMouse);
    mouse.plug_in();
    std::thread::sleep(quick().look_again * 15);
    assert_eq!(mouse.looks(), 1, "nothing polls");
    rig.worker.look_now();
    rig.until(Connection::Ready);
    // Taken out again: the news makes the worker read, and it notices.
    mouse.unplug();
    rig.worker.look_now();
    rig.until(Connection::Lost);
    rig.until(Connection::NoMouse);
    assert!(rig.worker.snapshot().values.is_empty(), "nothing is shown of a mouse that is not there");
    rig.end();
}

#[test]
fn a_mouse_windows_does_not_open_yet_is_looked_for_again_by_itself() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    mouse.unopenable(true);
    let rig = rig(folder.path(), &mouse, quick());
    while mouse.looks() < 4 {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(rig.worker.snapshot().connection, Connection::Looking);
    mouse.unopenable(false);
    rig.until(Connection::Ready);
    rig.end();
}

#[test]
fn nothing_is_sent_while_synapse_runs() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    let rig = rig(folder.path(), &mouse, quick());
    rig.until(Connection::Ready);
    mouse.forget();
    rig.system.synapse(true);
    let ticket = rig.worker.set(power::SLEEP, Value::Number(600));
    assert!(matches!(rig.ended(ticket), WritePhase::Failed { code: Code::Synapse, .. }));
    let ticket = rig.worker.set(power::SLEEP, Value::Number(630));
    assert!(matches!(rig.ended(ticket), WritePhase::Failed { code: Code::Synapse, .. }), "and again, connection gone");
    let looks = rig.system.synapse_looks();
    while rig.system.synapse_looks() < looks + 3 {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(rig.worker.snapshot().connection, Connection::SynapseRunning);
    assert!(mouse.seen().is_empty(), "{:?}", mouse.seen());
    rig.system.synapse(false);
    rig.until(Connection::Ready);
    assert_eq!(rig.value(power::SLEEP), Some(Value::Number(300)));
    rig.end();
}

#[test]
fn a_refresh_looks_for_synapse_before_it_reads() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    let rig = rig(folder.path(), &mouse, quick());
    rig.until(Connection::Ready);
    rig.change(power::SLEEP, Value::Number(600)); // everything asked for at the start is over
    mouse.forget();
    rig.system.synapse(true);
    rig.worker.refresh();
    rig.until(Connection::SynapseRunning);
    assert!(mouse.seen().is_empty(), "{:?}", mouse.seen());
    rig.end();
}

#[test]
fn synapse_is_looked_for_right_before_the_battery_is_read() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    let beats = Beats { battery: Duration::from_millis(50), ..quick() };
    let rig = rig(folder.path(), &mouse, beats);
    rig.until(Connection::Ready);
    // From here on every reading of the battery finds Synapse first.
    rig.system.synapse(true);
    rig.until(Connection::SynapseRunning);
    let seen = mouse.seen().len();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(mouse.seen().len(), seen);
    rig.end();
}

#[test]
fn a_battery_read_full_right_after_the_connection_is_not_told() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    mouse.battery(&[255, 105]);
    let rig = rig(folder.path(), &mouse, quick());
    let first = rig.wait("a battery level", |event| match event {
        Event::Battery(battery) => Some(battery.percent),
        _ => None,
    });
    assert_eq!(first, 41);
    rig.end();
}

#[test]
fn a_full_battery_is_told_once_the_mouse_has_had_time_to_measure_it() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    mouse.battery(&[255]);
    let rig = rig(folder.path(), &mouse, Beats { battery_settles: Duration::from_millis(100), ..quick() });
    let first = rig.wait("a battery level", |event| match event {
        Event::Battery(battery) => Some(battery.percent),
        _ => None,
    });
    assert_eq!(first, 100);
    rig.end();
}

#[test]
fn the_stage_chosen_on_the_mouse_itself_is_noticed() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    let rig = rig(folder.path(), &mouse, Beats { battery: Duration::from_millis(20), ..quick() });
    rig.until(Connection::Ready);
    let mut stages = mouse.holds(Cell::STAGES);
    stages[0] = 1;
    mouse.hold(Cell::STAGES, &stages);
    rig.wait("the stage", |event| match event {
        Event::Value(read) => matches!(&read.value, Value::Stages(s) if s.active == 1).then_some(()),
        _ => None,
    });
    rig.end();
}

#[test]
fn the_last_two_hundred_exchanges_are_kept_across_a_reconnection() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    let rig = rig(folder.path(), &mouse, quick());
    rig.until(Connection::Ready);
    mouse.unplug();
    rig.worker.look_now();
    rig.until(Connection::NoMouse);
    mouse.plug_in();
    rig.worker.look_now();
    rig.until(Connection::Ready);
    // The effect is read once each time everything is, so a change after a refresh says that it is over.
    while mouse.seen().len() < 230 {
        rig.worker.refresh();
        let level = if rig.value(power::LOW_POWER) == Some(Value::Level(20)) { 21 } else { 20 };
        rig.change(power::LOW_POWER, Value::Level(level));
    }
    rig.worker.watch_diagnostics(true);
    rig.worker.refresh();
    let fresh = rig.wait("exchanges", |event| match event {
        Event::Diagnostics(entries) => Some(entries.len()),
        _ => None,
    });
    assert!(fresh > 0);
    let log = rig.worker.diagnostics();
    assert_eq!(log.len(), 200);
    assert!(log.windows(2).all(|two| two[0].at_ms <= two[1].at_ms), "oldest first");
    assert!(log.iter().all(|e| matches!(e.answer, Answer::Received { .. })), "the lost one is long gone");
    rig.worker.clear_diagnostics();
    assert!(rig.worker.diagnostics().is_empty());
    rig.end();
}

#[test]
fn the_lighting_is_remembered_for_each_mouse_after_a_restart() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    let red = Rgb { r: 255, g: 0, b: 0 };
    let rig1 = rig(folder.path(), &mouse, quick());
    rig1.until(Connection::Ready);
    rig1.change(EFFECT, Value::Effect(Effect::Reactive { colour: red, speed: 2 }));
    rig1.change(EFFECT, Value::Effect(Effect::Off));
    rig1.end();

    let rig2 = rig(folder.path(), &mouse, quick());
    rig2.until(Connection::Ready);
    let ticket = rig2.worker.set(power::SLEEP, Value::Number(600));
    rig2.ended(ticket); // the reading and what is recalled after it are over
    let kept = rig2.worker.snapshot().lighting[EFFECT].clone();
    assert_eq!(kept.lit, Some(Effect::Reactive { colour: red, speed: 2 }));
    assert_eq!((kept.colours.get("reactive"), kept.speed), (Some(&red), Some(2)));
    rig2.end();

    let mut other = b"RECORDED0002".to_vec();
    other.resize(22, 0);
    mouse.hold(Cell::SERIAL, &other);
    let rig3 = rig(folder.path(), &mouse, quick());
    rig3.until(Connection::Ready);
    let ticket = rig3.worker.set(power::SLEEP, Value::Number(300));
    rig3.ended(ticket);
    assert!(rig3.worker.snapshot().lighting.is_empty(), "another mouse, whose light is off");
    rig3.end();
}
