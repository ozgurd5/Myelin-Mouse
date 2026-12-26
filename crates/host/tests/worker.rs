//! The worker against the recorded mouse on its receiver: reading, writing, Undo, Undo all, leaving.

mod common;

use std::time::Duration;

use common::{backups, quick, rig, Rig, Scratch};
use myelin_core::features::{power, report_rate, sensitivity};
use myelin_core::value::{Action, Dpi, Effect, Stages};
use myelin_core::{Code, Value};
use myelin_host::contract::{WriteEvent, WritePhase};
use myelin_host::recorded::{Cell, Recorded};
use myelin_host::{Connection, Event};

const SLEEP: &str = power::SLEEP;

fn seconds(n: u32) -> Value {
    Value::Number(n)
}

fn stages(active: u8) -> Value {
    let stages = [400, 800, 1600, 3200, 6400].map(|v| Dpi { x: v, y: v }).to_vec();
    Value::Stages(Stages { stages, active })
}

/// A worker that has read everything from an ordinary mouse.
fn ready(folder: &Scratch) -> Rig {
    ready_with(folder, &Recorded::new())
}

fn ready_with(folder: &Scratch, mouse: &Recorded) -> Rig {
    let rig = rig(folder.path(), mouse, quick());
    rig.until(Connection::Ready);
    rig
}

fn sleep_writes(mouse: &Recorded) -> Vec<Vec<u8>> {
    mouse.writes().into_iter().filter(|w| w.command.same_as(power::SLEEP_WRITE)).map(|w| w.args).collect()
}

#[test]
fn everything_is_read_at_the_start_and_told_once() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    let snapshot = rig.worker.snapshot();
    let mouse = snapshot.mouse.as_ref().expect("found");
    assert_eq!((mouse.name.as_str(), mouse.connection.as_str()), ("Razer Basilisk V3 X HyperSpeed", "receiver"));
    let readable = mouse.settings.iter().filter(|s| s.readable).count();
    assert_eq!(snapshot.values.len(), readable, "every setting the mouse can tell");
    assert_eq!(snapshot.values[SLEEP], seconds(300));
    assert_eq!(snapshot.values[power::LOW_POWER], Value::Level(0x0D));
    assert_eq!(snapshot.values[report_rate::SETTING], Value::Number(1000));
    assert_eq!(snapshot.values[sensitivity::STAGES], stages(3));
    assert_eq!(snapshot.values[sensitivity::CURRENT], Value::Dpi(Dpi { x: 1600, y: 1600 }));
    assert_eq!(snapshot.values["buttons.wheel_up"], Value::Action(Action::Scroll));
    assert_eq!(snapshot.values["buttons.top"], Value::Action(Action::Media { usage: 0x00CD }));
    assert_eq!(snapshot.values["lighting.wheel.effect"], Value::Effect(Effect::Spectrum));
    assert_eq!(snapshot.values["lighting.wheel.brightness"], Value::Level(0xFF));
    assert_eq!(snapshot.battery.map(|b| b.percent), Some(41));
    assert!(rig.mouse.writes().is_empty(), "reading writes nothing");
    assert!(backups(folder.path()).is_empty(), "and needs no backup");
    rig.end();
}

#[test]
fn the_window_is_woken_once_for_each_event() {
    let folder = Scratch::new();
    let rig = rig(folder.path(), &Recorded::new(), quick());
    let mut count = 0;
    rig.wait("Ready", |event| {
        count += 1;
        matches!(event, Event::Connection(Connection::Ready)).then_some(())
    });
    let woken = std::sync::Arc::clone(&rig.woken);
    count += rig.end().len();
    assert_eq!(woken.load(std::sync::atomic::Ordering::SeqCst), count);
}

#[test]
fn a_change_is_backed_up_written_and_read_back() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    rig.mouse.stop_at_write();
    let ticket = rig.worker.set(SLEEP, seconds(600));
    assert!(rig.mouse.stopped());
    let saved = backups(folder.path());
    assert_eq!(saved.len(), 1, "the backup is on the disk before the write is answered");
    let backup = myelin_core::backup::load(&saved[0]).expect("whole");
    assert!(backup.settings.contains(&(SLEEP.to_owned(), seconds(300))), "with the value from before");
    assert_eq!(rig.mouse.holds(Cell::SLEEP), [0x01, 0x2C], "and nothing is stored yet");
    rig.mouse.go();
    let confirmed = WritePhase::Confirmed { before: Some(seconds(300)), after: seconds(600) };
    assert_eq!(rig.ended(ticket), confirmed);
    assert_eq!(rig.mouse.holds(Cell::SLEEP), [0x02, 0x58]);
    assert_eq!(rig.value(SLEEP), Some(seconds(600)));
    rig.end();
}

#[test]
fn without_a_backup_nothing_is_written() {
    let folder = Scratch::new();
    // A file stands where the folder of the backups should be.
    std::fs::write(folder.path().join("backups"), "in the way").expect("written");
    let rig = ready(&folder);
    let ticket = rig.worker.set(SLEEP, seconds(600));
    let WritePhase::Failed { code, value_now, .. } = rig.ended(ticket) else { panic!("it was written") };
    assert_eq!((code, value_now), (Code::BackupFailed, Some(seconds(300))));
    assert!(rig.mouse.writes().is_empty());
    rig.end();
}

#[test]
fn a_mouse_that_falls_asleep_during_the_first_backup_has_stopped_answering() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    rig.mouse.sleep_after(6);
    let ticket = rig.worker.set(SLEEP, seconds(600));
    let WritePhase::Failed { code, value_now, .. } = rig.ended(ticket) else { panic!("it was written") };
    assert_eq!((code, value_now), (Code::Asleep, None));
    rig.until(Connection::Lost);
    assert!(rig.mouse.writes().is_empty() && backups(folder.path()).is_empty());
    rig.mouse.wake();
    rig.until(Connection::Ready);
    rig.change(SLEEP, seconds(600));
    assert_eq!(backups(folder.path()).len(), 1, "the next change takes it");
    rig.end();
}

#[test]
fn the_newest_twenty_backups_are_kept() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    for run in 0..21 {
        let rig = ready_with(&folder, &mouse);
        rig.change(SLEEP, seconds(if run % 2 == 0 { 600 } else { 300 }));
        rig.end();
    }
    assert_eq!(backups(folder.path()).len(), 20);
}

#[test]
fn undo_puts_back_what_the_mouse_held_just_before_the_change() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    // Changed behind the app's back: the app still shows 300.
    rig.mouse.hold(Cell::SLEEP, &[0x01, 0xA4]);
    let ticket = rig.change(SLEEP, seconds(600));
    let undo = rig.worker.undo(ticket);
    let back = WritePhase::Confirmed { before: Some(seconds(600)), after: seconds(420) };
    assert_eq!(rig.ended(undo), back);
    assert_eq!(rig.mouse.holds(Cell::SLEEP), [0x01, 0xA4]);
    rig.end();
}

#[test]
fn a_value_that_reads_back_differently_is_a_failure_with_what_the_mouse_holds() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    rig.mouse.stores_instead(Cell::SLEEP, &[0x01, 0xE0]);
    let ticket = rig.worker.set(SLEEP, seconds(600));
    let WritePhase::Failed { code, value_now, .. } = rig.ended(ticket) else { panic!("taken as done") };
    assert_eq!((code, value_now), (Code::ReadbackDiffers, Some(seconds(480))));
    assert_eq!(rig.value(SLEEP), Some(seconds(480)), "and that is what the app shows");
    rig.end();
}

#[test]
fn a_refused_change_tells_what_the_mouse_still_holds() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    rig.mouse.hold(Cell::SLEEP, &[0x01, 0xE0]);
    rig.mouse.refuses(power::SLEEP_WRITE, true);
    let ticket = rig.worker.set(SLEEP, seconds(600));
    let WritePhase::Failed { code, value_now, .. } = rig.ended(ticket) else { panic!("taken as done") };
    assert_eq!((code, value_now), (Code::Refused, Some(seconds(480))));
    rig.end();
}

#[test]
fn a_write_answered_busy_and_dropped_is_sent_again() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    rig.mouse.busy_writes(2, false);
    rig.change(SLEEP, seconds(600));
    assert_eq!(sleep_writes(&rig.mouse).len(), 3);
    rig.mouse.busy_writes(1, true);
    rig.mouse.busy_reads(3);
    rig.change(SLEEP, seconds(300));
    assert_eq!(sleep_writes(&rig.mouse).len(), 4, "one kept is not sent again");
    rig.end();
}

#[test]
fn waiting_changes_of_one_setting_become_the_last() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    rig.mouse.stop_at_write();
    rig.worker.set(SLEEP, seconds(330));
    assert!(rig.mouse.stopped());
    let last = [360, 390, 420, 450, 480].map(|n| rig.worker.set(SLEEP, seconds(n)))[4];
    rig.mouse.go();
    let confirmed = WritePhase::Confirmed { before: Some(seconds(330)), after: seconds(480) };
    assert_eq!(rig.ended(last), confirmed);
    assert_eq!(sleep_writes(&rig.mouse), [[0x01, 0x4A], [0x01, 0xE0]], "the first and the last");
    rig.end();
}

#[test]
fn a_value_out_of_range_is_refused_but_one_the_mouse_held_goes_back() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    let ticket = rig.worker.set(SLEEP, seconds(1200));
    assert!(matches!(rig.ended(ticket), WritePhase::Failed { code: Code::OutOfRange, .. }));
    assert!(rig.mouse.writes().is_empty());
    rig.mouse.hold(Cell::SLEEP, &[0x04, 0xB0]); // 1200 s, set by other software
    let ticket = rig.change(SLEEP, seconds(600));
    let undo = rig.worker.undo(ticket);
    assert!(matches!(rig.ended(undo), WritePhase::Confirmed { after, .. } if after == seconds(1200)));
    rig.end();
}

/// Asks for an Undo, and says whether it wrote. One that does not must say so.
fn undoes(rig: &Rig, of: u32) -> bool {
    rig.mouse.forget();
    let undo = rig.worker.undo(of);
    let done = rig.wait("the end of an Undo", |event| match event {
        Event::UndoForgotten(ticket) if *ticket == undo => Some(false),
        Event::Write(WriteEvent { ticket, phase: WritePhase::Confirmed { .. }, .. }) if *ticket == undo => Some(true),
        _ => None,
    });
    assert_eq!(!sleep_writes(&rig.mouse).is_empty(), done, "what is told is what happened");
    done
}

#[test]
fn the_last_fifty_changes_can_be_undone() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    let tickets: Vec<u32> = (0..51).map(|n| rig.change(SLEEP, seconds(if n % 2 == 0 { 600 } else { 300 }))).collect();
    assert!(!undoes(&rig, tickets[0]), "the first of 51 is forgotten");
    assert!(undoes(&rig, tickets[3]), "a later one is not");
    rig.end();
}

#[test]
fn a_change_is_never_undone_on_another_mouse() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    let ticket = rig.change(SLEEP, seconds(600));
    rig.mouse.unplug();
    rig.worker.look_now();
    rig.until(Connection::NoMouse);
    let mut other = b"RECORDED0002".to_vec();
    other.resize(22, 0);
    rig.mouse.hold(Cell::SERIAL, &other);
    rig.mouse.plug_in();
    rig.worker.look_now();
    rig.until(Connection::Ready);
    assert!(!undoes(&rig, ticket));
    rig.change(power::LOW_POWER, Value::Level(20));
    assert_eq!(rig.worker.undo_preview().map(|p| p.changes.len()), Some(1), "only its own change");
    rig.end();
}

#[test]
fn a_mouse_gone_again_before_it_said_who_it_is_keeps_its_undo() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    let ticket = rig.change(SLEEP, seconds(600));
    rig.mouse.sleep();
    rig.worker.refresh();
    rig.until(Connection::Lost);
    // It answers the first question of the connection, and sleeps again.
    rig.mouse.sleep_after(1);
    rig.mouse.wake();
    rig.wait("the mouse found", |event| matches!(event, Event::Mouse(_)).then_some(()));
    let looks = rig.mouse.looks();
    while rig.mouse.looks() < looks + 2 {
        std::thread::sleep(Duration::from_millis(5)); // until it sleeps again
    }
    rig.mouse.wake();
    rig.wait("everything read", |event| matches!(event, Event::Connection(Connection::Ready)).then_some(()));
    assert!(undoes(&rig, ticket));
    rig.end();
}

#[test]
fn undo_all_goes_back_to_the_start_across_a_reconnection() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    let start = rig.worker.snapshot().values;
    assert_eq!(rig.worker.undo_preview(), None, "nothing was changed yet");
    rig.change(SLEEP, seconds(600));
    rig.change("lighting.wheel.effect", Value::Effect(Effect::Wave));
    rig.mouse.unplug();
    rig.worker.look_now();
    rig.until(Connection::NoMouse);
    rig.mouse.plug_in();
    rig.worker.look_now();
    rig.until(Connection::Ready);
    rig.change(SLEEP, seconds(900));
    rig.change(sensitivity::STAGES, stages(1));
    let preview = rig.worker.undo_preview().expect("something to undo");
    let changed: Vec<&str> = preview.changes.iter().map(|c| c.setting.as_str()).collect();
    assert_eq!(changed.len(), 4, "the sleep timer, the effect, the stages and the current DPI: {changed:?}");
    assert!(preview.changes.iter().any(|c| c.setting == SLEEP && c.then == seconds(300)));

    rig.mouse.forget();
    let ticket = rig.worker.undo_all();
    let done = rig.undone_all(ticket);
    assert!(done.failed.is_empty(), "{:?}", done.failed);
    assert_eq!(done.restored.len(), 3, "the DPI went back with its stages: {:?}", done.restored);
    assert_eq!(rig.worker.snapshot().values, start);
    assert_eq!(sleep_writes(&rig.mouse), [[0x01, 0x2C]], "only what differs is written");
    assert_eq!(rig.worker.undo_preview().map(|p| p.changes), Some(vec![]));
    rig.end();
}

#[test]
fn undo_all_says_what_the_mouse_refused_and_puts_back_the_rest() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    rig.change(SLEEP, seconds(600));
    rig.change(power::LOW_POWER, Value::Level(20));
    rig.mouse.refuses(power::SLEEP_WRITE, true);
    let done = rig.undone_all(rig.worker.undo_all());
    assert_eq!(done.restored, [power::LOW_POWER]);
    assert_eq!(done.failed.iter().map(|f| (f.setting.as_str(), f.code)).collect::<Vec<_>>(), [(SLEEP, Code::Refused)]);
    rig.end();
}

#[test]
fn a_change_asked_for_after_undo_all_is_made_after_it() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    rig.change(SLEEP, seconds(600));
    rig.mouse.stop_at_write();
    rig.worker.set(power::LOW_POWER, Value::Level(20));
    assert!(rig.mouse.stopped());
    // All three wait together.
    rig.worker.set(SLEEP, seconds(660));
    rig.worker.undo_all();
    let last = rig.worker.set(SLEEP, seconds(720));
    rig.mouse.go();
    let confirmed = WritePhase::Confirmed { before: Some(seconds(300)), after: seconds(720) };
    assert_eq!(rig.ended(last), confirmed, "it found what Undo all had put back");
    rig.end();
}

#[test]
fn the_current_dpi_is_told_with_the_stage_that_moved_it() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    let ticket = rig.worker.set(sensitivity::STAGES, stages(2));
    let mut told = Vec::new();
    rig.wait("the write", |event| match event {
        Event::Value(read) => {
            told.push(read.setting.clone());
            None
        }
        Event::Write(write) if write.ticket == ticket && write.phase != WritePhase::Writing => Some(()),
        _ => None,
    });
    assert_eq!(told, [sensitivity::STAGES, sensitivity::CURRENT], "both before the write is told");
    assert_eq!(rig.value(sensitivity::CURRENT), Some(Value::Dpi(Dpi { x: 800, y: 800 })));
    assert_eq!(rig.mouse.holds(Cell::DPI), [0x03, 0x20, 0x03, 0x20]);
    rig.end();
}

#[test]
fn a_setting_the_mouse_does_not_tell_stays_unknown_alone() {
    let folder = Scratch::new();
    let mouse = Recorded::new();
    mouse.refuses(report_rate::READ, true);
    let rig = ready_with(&folder, &mouse);
    assert_eq!(rig.value(report_rate::SETTING), None);
    assert_eq!(rig.value(SLEEP), Some(seconds(300)));

    // A backup would leave it out, so nothing is written until it can be read.
    let ticket = rig.worker.set(SLEEP, seconds(600));
    assert!(matches!(rig.ended(ticket), WritePhase::Failed { code: Code::BackupFailed, .. }));
    assert!(rig.mouse.writes().is_empty() && backups(folder.path()).is_empty());
    rig.mouse.refuses(report_rate::READ, false);
    let ticket = rig.worker.set(SLEEP, seconds(600));
    assert!(matches!(rig.ended(ticket), WritePhase::Confirmed { .. }));
    assert_eq!(backups(folder.path()).len(), 1);
    rig.end();
}

// ---- leaving

#[test]
fn leaving_ends_the_write_under_way_and_makes_the_one_that_waits() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    rig.mouse.stop_at_write();
    rig.worker.set(SLEEP, seconds(600));
    assert!(rig.mouse.stopped());
    rig.worker.set(power::LOW_POWER, Value::Level(20));
    rig.worker.refresh();
    rig.mouse.forget();
    let (mouse, events) = (rig.mouse.clone(), rig.events);
    let leaving = std::thread::spawn(move || rig.worker.finish(Duration::from_secs(20)));
    // Longer than it waits for a thread that owes nothing.
    std::thread::sleep(Duration::from_millis(700));
    assert!(!leaving.is_finished(), "it waits for the write");
    mouse.go();
    assert!(leaving.join().expect("no panic"), "everything was made");
    assert_eq!((mouse.holds(Cell::SLEEP), mouse.holds(Cell::LOW_POWER)), (vec![0x02, 0x58], vec![20]));
    let confirmed =
        events.iter().filter(|e| matches!(e, Event::Write(w) if matches!(w.phase, WritePhase::Confirmed { .. })));
    assert_eq!(confirmed.count(), 2, "each read back; the channel closes, as the thread has ended");
    assert_eq!(mouse.seen().len(), 5, "the reading asked for is dropped: {:?}", mouse.seen());
}

#[test]
fn leaving_says_when_a_change_was_left_and_begins_none_after_its_time() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    rig.mouse.stop_at_write();
    rig.worker.set(SLEEP, seconds(600));
    assert!(rig.mouse.stopped());
    rig.worker.set(power::LOW_POWER, Value::Level(20));
    let (mouse, events) = (rig.mouse.clone(), rig.events);
    assert!(!rig.worker.finish(Duration::from_millis(50)), "a write is still under way");
    mouse.go();
    let _: Vec<Event> = events.iter().collect(); // until the thread has ended
    assert_eq!(mouse.holds(Cell::SLEEP), [0x02, 0x58], "the one under way is whole");
    assert_eq!(mouse.holds(Cell::LOW_POWER), [0x0D], "the one that waited was not begun");
}

#[test]
fn leaving_with_nothing_to_do_ends_the_thread_at_once() {
    let folder = Scratch::new();
    let rig = ready(&folder);
    let mouse = rig.mouse.clone();
    mouse.forget();
    let started = std::time::Instant::now();
    rig.end();
    assert!(started.elapsed() < Duration::from_secs(1));
    assert!(mouse.seen().is_empty());
}
