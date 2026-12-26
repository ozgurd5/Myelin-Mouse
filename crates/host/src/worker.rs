//! The mouse worker (ARCHITECTURE.md, section 8): one thread, the only owner of the connection. It looks for the mouse,
//! reads everything when it answers, and then reads the battery and the sensitivity, which the mouse's own button can
//! change, and watches for Synapse; [`crate::beats`] says when. Requests arrive on a channel and are handled one at a
//! time; writes go through the core's write guard, and writes to the same setting that wait together are merged, so
//! only the last is sent. What happens is told on another channel, with a call of `wake` after each event.

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{fence, AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use myelin_core::backup::Backup;
use myelin_core::features::{identity, power, sensitivity};
use myelin_core::session::Over;
use myelin_core::transport::{LogEntry, LOG_CAPACITY};
use myelin_core::value::{percent_of, Effect};
use myelin_core::{mouse, Code, Error, Outcome, Registry, Session, Value};

use crate::beats::{Beats, Due, Missing, Schedule};
use crate::connect::Connect;
use crate::contract::{
    Battery, Change, Connection, Event, MouseInfo, RepairEvent, Snapshot, SupportedMouse, UndoAllEvent, UndoFailure,
    UndoPreview, ValueRead, WriteEvent, WritePhase,
};
use crate::memory::{Lighting, Memory};
use crate::paths::Paths;
use crate::requests::{merge, up_to_each_undo_all, Request, Write};
use crate::system::System;
use crate::undo::{Changes, UndoPoint, UndoPoints};

/// How long leaving waits for the thread when no change is under way: only until the exchange in hand is over, so that
/// the connection is closed by the thread that owns it and not cut off by the end of the process.
const LETTING_GO: Duration = Duration::from_millis(500);

/// The exchanges with the mouse kept for Diagnostics: the last 200, across reconnections.
#[derive(Default)]
struct Diagnostics {
    log: Mutex<VecDeque<LogEntry>>,
    open: AtomicBool,
}

/// What the worker's handle and its thread both see.
struct Shared {
    snapshot: Mutex<Snapshot>,
    window_open: AtomicBool,
    undo: Mutex<UndoPoints>,
    diagnostics: Diagnostics,
    /// Changes of the mouse asked for or begun, and not ended yet.
    owed: AtomicU32,
    /// Set once the app leaves: until when changes may still be made.
    leave_by: OnceLock<Instant>,
}

impl Shared {
    fn leaving(&self) -> bool {
        self.leave_by.get().is_some()
    }

    /// Whether the app has stopped waiting: a write begun now could be cut off in the middle.
    fn too_late(&self) -> bool {
        self.leave_by.get().is_some_and(|by| Instant::now() >= *by)
    }
}

/// The handle on the worker. None of its functions waits for the mouse, but [`finish`](Self::finish).
pub struct Worker {
    requests: Sender<Request>,
    shared: Arc<Shared>,
    tickets: AtomicU32,
    /// Nothing is ever sent here; it closes when the thread ends.
    ended: Receiver<()>,
}

impl Worker {
    /// Writes a setting through the write guard; `Write` events with the ticket returned tell how it goes. One that
    /// waits is replaced by a later one for the same setting, and nothing more is told of its ticket.
    pub fn set(&self, setting: &str, value: Value) -> u32 {
        let ticket = self.ticket();
        self.request(Request::Set { ticket, setting: setting.to_owned(), value });
        ticket
    }

    /// Writes back the value the confirmed change `of` replaced, told as [`set`](Self::set) is, or with
    /// `UndoForgotten` when that change is no longer remembered.
    pub fn undo(&self, of: u32) -> u32 {
        let ticket = self.ticket();
        self.request(Request::Undo { ticket, of });
        ticket
    }

    /// Puts back every setting as it was before the first write since the app started; an `UndoAll` event with the
    /// ticket returned tells what came of it.
    pub fn undo_all(&self) -> u32 {
        let ticket = self.ticket();
        self.request(Request::UndoAll { ticket });
        ticket
    }

    /// Reads every setting again, or looks for the mouse when there is none.
    pub fn refresh(&self) {
        self.request(Request::Refresh);
    }

    /// Windows told that some device came or went.
    pub fn look_now(&self) {
        self.request(Request::LookNow);
    }

    /// Whether the window is open, which sets how often the battery is read and Synapse is looked for. The worker may
    /// be waiting on the tray's slower pace, so a window that opens wakes it.
    pub fn window_open(&self, open: bool) {
        self.shared.window_open.store(open, Ordering::Relaxed);
        if open {
            self.request(Request::Wake);
        }
    }

    /// Everything known now: the connection, the mouse, every value read so far.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        lock(&self.shared.snapshot).clone()
    }

    /// Development builds only: the next write fails inside the write guard, before anything is sent.
    #[cfg(feature = "dev-faults")]
    pub fn fail_next_write(&self, fault: myelin_core::session::Fault) {
        self.request(Request::FailNextWrite(fault));
    }

    fn request(&self, request: Request) {
        if request.is_change() {
            self.shared.owed.fetch_add(1, Ordering::SeqCst);
        }
        // The worker ends only with the app; a request sent after that has nowhere to go and needs nothing.
        let _ = self.requests.send(request);
    }

    /// A new ticket for a write; its events carry it.
    fn ticket(&self) -> u32 {
        self.tickets.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Ends the worker, for at most `within`: the write under way is finished and read back, then the changes that wait
    /// are made; only reading is dropped. Returns whether every change was made or answered. When it was not, the
    /// thread may still be in the middle of one.
    #[must_use]
    pub fn finish(self, within: Duration) -> bool {
        let _ = self.shared.leave_by.set(Instant::now() + within);
        // Either this sees what the thread owes, or the thread sees that the app leaves (`look`).
        fence(Ordering::SeqCst);
        self.request(Request::Wake);
        let nothing_owed = || self.shared.owed.load(Ordering::SeqCst) == 0;
        // Once nothing is owed nothing can be again: the thread begins no repair while leaving.
        let within = if nothing_owed() { within.min(LETTING_GO) } else { within };
        let _ = self.ended.recv_timeout(within);
        nothing_owed()
    }

    /// What "Undo all changes" would change now, if Myelin Mouse has written to this mouse since it started.
    #[must_use]
    pub fn undo_preview(&self) -> Option<UndoPreview> {
        let snapshot = self.snapshot();
        let point = lock(&self.shared.undo).get(&serial_of(&snapshot.values)?).cloned()?;
        let changes = point
            .backup
            .settings
            .iter()
            .filter_map(|(setting, then)| {
                let now = snapshot.values.get(setting);
                // One this connection does not reach is known only by what Myelin Mouse wrote to it.
                let changed = now.map_or_else(|| point.changed.contains(setting), |now| now != then);
                changed.then(|| Change { setting: setting.clone(), now: now.cloned(), then: then.clone() })
            })
            .collect();
        Some(UndoPreview { taken_at: point.backup.taken_at, changes })
    }

    /// The exchanges kept for Diagnostics, oldest first.
    #[must_use]
    pub fn diagnostics(&self) -> Vec<LogEntry> {
        lock(&self.shared.diagnostics.log).iter().cloned().collect()
    }

    /// Whether Diagnostics is open: new exchanges are told only then.
    pub fn watch_diagnostics(&self, open: bool) {
        self.shared.diagnostics.open.store(open, Ordering::Relaxed);
    }

    pub fn clear_diagnostics(&self) {
        lock(&self.shared.diagnostics.log).clear();
        self.request(Request::ClearLog);
    }
}

/// The serial of the mouse whose values these are, once its identity is read.
fn serial_of(values: &BTreeMap<String, Value>) -> Option<String> {
    match values.get(identity::SETTING) {
        Some(Value::Identity(identity)) => Some(identity.serial.clone()),
        _ => None,
    }
}

/// A panic while holding a lock leaves what it guards still whole, as each change to it is one step; it is used on.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Starts the worker. `wake` is called on its thread after each event is in the channel, and must not wait for the
/// thread that reads it.
pub fn start(
    paths: &Paths,
    connect: Box<dyn Connect>,
    system: Arc<dyn System>,
    beats: Beats,
    wake: Box<dyn Fn() + Send>,
) -> (Worker, Receiver<Event>) {
    let supported = mouse::embedded()
        .map(|files| {
            files
                .into_iter()
                .map(|f| SupportedMouse {
                    name: f.header.name,
                    vendor_id: f.header.vendor_id,
                    product_id: f.header.product_id,
                })
                .collect()
        })
        .unwrap_or_default();
    let shared = Arc::new(Shared {
        snapshot: Mutex::new(Snapshot::looking(supported)),
        window_open: AtomicBool::new(true),
        undo: Mutex::default(),
        diagnostics: Diagnostics::default(),
        owed: AtomicU32::new(0),
        leave_by: OnceLock::new(),
    });
    let (requests, inbox) = channel();
    let (events, told) = channel();
    let (ends, ended) = channel::<()>();
    let mut state = State {
        shared: Arc::clone(&shared),
        events,
        wake,
        connect,
        system,
        schedule: Schedule::new(beats, Instant::now()),
        battery_settles: beats.battery_settles,
        backups: paths.backups.clone(),
        session: None,
        registry: Registry::standard(),
        changes: Changes::default(),
        owed: None,
        memory: Memory::open(paths.state.clone()),
        serial: None,
        connected_at: None,
    };
    thread::Builder::new()
        .name("mouse worker".into())
        .spawn(move || {
            state.run(&inbox);
            // The connection is closed before anybody is told that the thread ended.
            drop(state);
            drop(ends);
        })
        .expect("the operating system can start one thread");
    #[cfg(feature = "dev-faults")]
    crate::steer::also("fail", {
        // Holding on to the channel keeps a worker that was dropped without `finish`; only a test build has this.
        let requests = requests.clone();
        move |how| {
            let fault = match how {
                "unreachable" => myelin_core::session::Fault::Unreachable,
                "refused" => myelin_core::session::Fault::Refused,
                other => return format!("error: not understood: fail {other}"),
            };
            requests.send(Request::FailNextWrite(fault)).map_or("error: the worker ended", |()| "ok").into()
        }
    });
    (Worker { requests, shared, tickets: AtomicU32::new(0), ended }, told)
}

struct State {
    shared: Arc<Shared>,
    events: Sender<Event>,
    wake: Box<dyn Fn() + Send>,
    connect: Box<dyn Connect>,
    system: Arc<dyn System>,
    schedule: Schedule,
    /// How long after a connection a full battery is not believed (`Beats`).
    battery_settles: Duration,
    backups: PathBuf,
    session: Option<Session>,
    registry: Registry,
    /// For Undo: what the last confirmed changes replaced.
    changes: Changes,
    /// What a repair could not put back because the mouse stopped answering again (`repair`), for the next one.
    owed: Option<BTreeMap<String, Value>>,
    /// What the app remembers between runs of the lighting (`state.json`).
    memory: Memory,
    /// The serial of the mouse connected, which the memory is kept by.
    serial: Option<String>,
    /// When the session was opened, for `battery_settles`.
    connected_at: Option<Instant>,
}

impl State {
    fn tell(&self, event: Event) {
        // Nobody listens any more once the app leaves.
        let _ = self.events.send(event);
        (self.wake)();
    }

    fn window_open(&self) -> bool {
        self.shared.window_open.load(Ordering::Relaxed)
    }

    fn run(&mut self, inbox: &Receiver<Request>) {
        loop {
            self.collect_log();
            if self.shared.leaving() {
                // What was asked for before is still done; `handle` drops the reading.
                while let Ok(request) = inbox.try_recv() {
                    self.handle(request, inbox);
                }
                return;
            }
            match self.schedule.due(Instant::now(), self.window_open()) {
                Due::Look => self.look(),
                Due::Synapse => {
                    self.synapse_took_over();
                }
                Due::Moves => self.read_what_moves(),
                Due::Wait(wait) => {
                    let request = match wait {
                        Some(wait) => inbox.recv_timeout(wait),
                        None => inbox.recv().map_err(RecvTimeoutError::from),
                    };
                    match request {
                        Ok(request) => self.handle(request, inbox),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            }
        }
    }

    /// Handles a request with every other one already waiting: writes to the same setting are merged into the last.
    fn handle(&mut self, first: Request, inbox: &Receiver<Request>) {
        let requests: Vec<Request> = std::iter::once(first).chain(inbox.try_iter()).collect();
        let changes = requests.iter().filter(|r| r.is_change()).count();
        #[cfg(feature = "dev-faults")]
        for request in &requests {
            if let (Request::FailNextWrite(fault), Some(session)) = (request, self.session.as_mut()) {
                session.fail_next_write(*fault);
            }
        }
        if requests.iter().any(|r| matches!(r, Request::ClearLog)) {
            if let Some(session) = self.session.as_mut() {
                session.clear_log();
            }
        }
        if requests.iter().any(|r| matches!(r, Request::LookNow)) {
            self.schedule.news(Instant::now());
        }
        // A question or a change while there is no mouse is a reason to look for it.
        let asks = changes > 0 || requests.iter().any(|r| matches!(r, Request::Refresh | Request::Wake));
        let mut refresh = false;
        for (requests, undo_all) in up_to_each_undo_all(requests) {
            let merged = merge(requests, &self.changes);
            refresh |= merged.refresh;
            for ticket in merged.forgotten {
                self.tell(Event::UndoForgotten(ticket));
            }
            for write in merged.writes {
                if self.shared.too_late() {
                    return;
                }
                self.write(write);
            }
            if let Some(ticket) = undo_all {
                if self.shared.too_late() {
                    return;
                }
                self.undo_all(ticket);
            }
        }
        // After the last of them: until then something is owed.
        self.shared.owed.fetch_sub(u32::try_from(changes).unwrap_or(u32::MAX), Ordering::SeqCst);
        if self.session.is_none() {
            if asks {
                self.schedule.look_at_once(Instant::now());
            }
        } else if refresh && !self.synapse_took_over() {
            self.read_everything();
        }
    }

    /// Moves the session's new exchanges into the Diagnostics log, and tells them if Diagnostics is open.
    fn collect_log(&mut self) {
        let Some(session) = self.session.as_mut() else { return };
        let fresh: Vec<LogEntry> = session.log().cloned().collect();
        if fresh.is_empty() {
            return;
        }
        session.clear_log();
        {
            let mut log = lock(&self.shared.diagnostics.log);
            for entry in &fresh {
                if log.len() == LOG_CAPACITY {
                    log.pop_front();
                }
                log.push_back(entry.clone());
            }
        }
        if self.shared.diagnostics.open.load(Ordering::Relaxed) {
            self.tell(Event::Diagnostics(fresh));
        }
    }

    /// Puts back every setting as it was before the first write since the app started, reads everything again and
    /// reports the whole as one event.
    fn undo_all(&mut self, ticket: u32) {
        let mut event = UndoAllEvent { ticket, restored: Vec::new(), failed: Vec::new() };
        let whole = |code: Code, detail: String| UndoFailure { setting: String::new(), code, detail };
        let serial = serial_of(&lock(&self.shared.snapshot).values).unwrap_or_default();
        let Some(mut point) = lock(&self.shared.undo).get(&serial).cloned() else {
            event.failed.push(whole(Code::Forbidden, "nothing to undo for this mouse".into()));
            self.tell(Event::UndoAll(event));
            return;
        };
        if self.session.is_some() && self.synapse_took_over() {
            event.failed.push(whole(Code::Synapse, String::new()));
            self.tell(Event::UndoAll(event));
            return;
        }
        let Some(session) = self.session.as_mut() else {
            event.failed.push(whole(Code::Lost, String::new()));
            self.tell(Event::UndoAll(event));
            return;
        };
        // What this connection does not reach stays as it is; it is a failure only when Myelin Mouse changed it.
        let unreachable = session.unreachable();
        point.backup.settings.retain(|(setting, _)| !unreachable.contains(setting));
        for setting in unreachable.into_iter().filter(|setting| point.changed.contains(setting)) {
            let detail = format!("{setting} is reached only through the receiver");
            event.failed.push(UndoFailure { setting, code: Code::Forbidden, detail });
        }
        match session.restore(&point.backup, true) {
            Ok(results) => {
                for (setting, result) in results {
                    if result.is_ok() {
                        if let Some(point) = lock(&self.shared.undo).get_mut(&serial) {
                            point.changed.remove(&setting);
                        }
                    }
                    match result {
                        Ok(Some(_)) => event.restored.push(setting),
                        Ok(None) => {}
                        Err(error) => {
                            event.failed.push(UndoFailure { setting, code: error.code(), detail: error.to_string() });
                        }
                    }
                }
            }
            Err(error) => event.failed.push(whole(error.code(), error.to_string())),
        }
        self.read_everything();
        self.tell(Event::UndoAll(event));
    }

    /// One write through the core's write guard, reported as events.
    fn write(&mut self, write: Write) {
        if self.session.is_some() && self.synapse_took_over() {
            self.emit_write(&write, WritePhase::Failed { code: Code::Synapse, detail: String::new(), value_now: None });
            return;
        }
        if self.session.is_none() {
            let code = if lock(&self.shared.snapshot).connection == Connection::SynapseRunning {
                Code::Synapse
            } else {
                Code::Lost
            };
            self.emit_write(&write, WritePhase::Failed { code, detail: String::new(), value_now: None });
            return;
        }
        self.emit_write(&write, WritePhase::Writing);
        // A value the mouse held before one of Myelin Mouse's changes is put back, whether or not the interface offers
        // it: an Undo, or a failed Undo tried again.
        let held_before = write.undo || self.changes.held_before(&write.setting, &write.value);
        let Some(session) = self.session.as_mut() else { return };
        let outcome = if held_before {
            session.put_back(&write.setting, &write.value)
        } else {
            session.write(&write.setting, &write.value)
        };
        if let Some(backup) = session.session_backup().cloned() {
            self.keep_undo_point(backup);
        }
        match outcome {
            Ok(Outcome::Confirmed { before, after }) => {
                let serial = serial_of(&lock(&self.shared.snapshot).values).unwrap_or_default();
                if let Some(point) = lock(&self.shared.undo).get_mut(&serial) {
                    point.wrote(&write.setting, &after);
                }
                self.remember(write.ticket, &write.setting, before.as_ref());
                self.publish_value(write.setting.clone(), after.clone());
                self.read_followers(&write.setting);
                self.emit_write(&write, WritePhase::Confirmed { before, after });
            }
            Ok(Outcome::Sent { before }) => {
                self.remember(write.ticket, &write.setting, before.as_ref());
                self.read_followers(&write.setting);
                self.emit_write(&write, WritePhase::Sent { before });
            }
            Err(error) => self.write_failed(&write, &error),
        }
    }

    /// Keeps the session's backup, taken before its first write, as this mouse's Undo point; one kept since an earlier
    /// session only takes from it the settings it lacks.
    fn keep_undo_point(&self, backup: Backup) {
        let mut points = lock(&self.shared.undo);
        match points.get_mut(&backup.serial) {
            Some(point) => point.complete(&backup),
            None => {
                points.insert(backup.serial.clone(), UndoPoint::new(backup));
            }
        }
    }

    /// After a failed write: what the mouse holds now, read again if it still answers, and the failure.
    fn write_failed(&mut self, write: &Write, error: &Error) {
        let code = error.code();
        let lost = stopped_answering(code);
        let value_now = if lost { None } else { self.session.as_mut().and_then(|s| s.read(&write.setting).ok()) };
        if let Some(value) = &value_now {
            self.publish_value(write.setting.clone(), value.clone());
        }
        self.emit_write(write, WritePhase::Failed { code, detail: error.to_string(), value_now });
        if lost {
            self.after_reading(true);
        }
    }

    /// After a write, reads again the settings of the same feature that the app never writes itself, as a
    /// write may have moved them: the current DPI follows the stages. Read before the write is reported, so the
    /// screen sees both values together.
    fn read_followers(&mut self, written: &str) {
        let feature = feature_of(written);
        let followers: Vec<String> = lock(&self.shared.snapshot)
            .mouse
            .as_ref()
            .map(|mouse| {
                mouse
                    .settings
                    .iter()
                    .filter(|s| s.readable && !s.writable && s.id != written && feature_of(&s.id) == feature)
                    .map(|s| s.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        for setting in followers {
            let Some(session) = self.session.as_mut() else { return };
            if let Ok(value) = session.read(&setting) {
                self.publish_value(setting, value);
            }
        }
    }

    /// Remembers an effect the mouse holds, in the snapshot and in `state.json`, and tells the window when it is news.
    fn saw_effect(&mut self, setting: &str, effect: &Effect) {
        let Some(serial) = self.serial.clone() else { return };
        let (lighting, changed) = self.memory.saw_effect(&serial, setting, effect);
        if changed {
            self.publish_lighting(lighting);
        }
    }

    /// After the mouse is read: what is remembered of its lighting, found by its serial, and the effect it holds now.
    fn recall(&mut self) {
        let serial = match lock(&self.shared.snapshot).values.get(identity::SETTING) {
            Some(Value::Identity(id)) if !id.serial.is_empty() => Some(id.serial.clone()),
            _ => None,
        };
        let serial = serial.or_else(|| {
            let snapshot = lock(&self.shared.snapshot);
            snapshot.mouse.as_ref().map(|m| format!("{:04x}:{:04x}", m.vendor_id, m.product_id))
        });
        let lighting = serial.as_deref().map(|s| self.memory.lighting(s)).unwrap_or_default();
        self.changes.of_mouse(serial.as_deref());
        self.serial = serial;
        self.publish_lighting(lighting);
        let effects: Vec<(String, Effect)> = lock(&self.shared.snapshot)
            .values
            .iter()
            .filter_map(|(setting, value)| match value {
                Value::Effect(effect) => Some((setting.clone(), effect.clone())),
                _ => None,
            })
            .collect();
        for (setting, effect) in effects {
            self.saw_effect(&setting, &effect);
        }
    }

    fn publish_lighting(&self, lighting: Lighting) {
        lock(&self.shared.snapshot).lighting = lighting.clone();
        self.tell(Event::Lighting(lighting));
    }

    fn remember(&mut self, ticket: u32, setting: &str, before: Option<&Value>) {
        if let Some(before) = before {
            self.changes.remember(ticket, setting, before.clone());
        }
    }

    fn emit_write(&self, write: &Write, phase: WritePhase) {
        let event = WriteEvent {
            ticket: write.ticket,
            setting: write.setting.clone(),
            value: write.value.clone(),
            undo: write.undo,
            phase,
        };
        self.tell(Event::Write(event));
    }

    /// Whether Synapse runs now; if it does, the connection is let go and nothing more is sent.
    fn synapse_took_over(&mut self) -> bool {
        if !self.system.synapse_runs() {
            return false;
        }
        self.let_go();
        self.set_connection(Connection::SynapseRunning);
        true
    }

    /// Looks for Synapse, then for the mouse; reads everything when the mouse answers.
    fn look(&mut self) {
        if self.system.synapse_runs() {
            self.set_connection(Connection::SynapseRunning);
            self.schedule.missed(Instant::now(), Missing::Unreachable, self.window_open());
            return;
        }
        match self.connect.connect(&self.registry) {
            Ok(mut session) => {
                session.set_backup_dir(&self.backups);
                let header = session.header();
                // The ids the mouse shows on its connection: over Bluetooth, its Bluetooth ones.
                let (vendor_id, product_id) = match (session.over(), &header.bluetooth) {
                    (Over::Bluetooth, Some(bluetooth)) => (bluetooth.vendor_id, bluetooth.product_id),
                    _ => (header.vendor_id, header.product_id),
                };
                let info = MouseInfo {
                    name: header.name.clone(),
                    vendor_id,
                    product_id,
                    connection: session.connection().to_owned(),
                    drawing: mouse::drawing(&header.drawing).map(str::to_owned),
                    settings: session.settings(),
                    unreachable: session.unreachable(),
                };
                let over = session.over();
                let held_before = {
                    let mut snapshot = lock(&self.shared.snapshot);
                    // The values a mouse held before it stopped answering, to compare once it answers again. Only then:
                    // one that was not there, or that Synapse had, may have been given other values on purpose, on
                    // another computer or by Synapse, and nobody wants those taken back.
                    let held = (snapshot.connection == Connection::Lost).then(|| snapshot.values.clone());
                    snapshot.mouse = Some(info.clone());
                    snapshot.values.clear();
                    held
                };
                self.tell(Event::Mouse(info));
                self.session = Some(session);
                let now = Instant::now();
                self.connected_at = Some(now);
                self.schedule.connected(now, self.window_open());
                // Whose lighting this is, is known once the mouse is read (`recall`).
                self.serial = None;
                let owed = self.owed.take();
                let unfinished = owed.is_some();
                // A repair is a change like any other: leaving waits for it, the reading it needs included, but none is
                // begun once the app leaves.
                self.shared.owed.fetch_add(1, Ordering::SeqCst);
                fence(Ordering::SeqCst);
                let held = held_before.filter(|_| (over == Over::Bluetooth || unfinished) && !self.shared.leaving());
                if let Some(mut held) = held {
                    held.extend(owed.into_iter().flatten());
                    self.read(false);
                    if self.session.is_some() {
                        self.repair(&held, unfinished);
                    } else {
                        // Gone again before it was known what it lacks: what it held before is still the measure.
                        self.owed = Some(held);
                    }
                    self.shared.owed.fetch_sub(1, Ordering::SeqCst);
                } else {
                    self.shared.owed.fetch_sub(1, Ordering::SeqCst);
                    self.read_everything();
                }
                // After the repair: an effect the mouse fell back to as it slept is not the last one somebody chose.
                // A mouse gone again before it said who it is, is no other mouse: what is known of the last one stays.
                if self.session.is_some() {
                    self.recall();
                }
            }
            Err(error) => {
                let was = lock(&self.shared.snapshot).connection;
                let next = match error.code() {
                    // A mouse that answered before and now sleeps keeps its last values on screen.
                    Code::Asleep if was == Connection::Lost => Connection::Lost,
                    Code::Asleep => Connection::Asleep,
                    // Found, but Windows will not open its Bluetooth service yet (a program let it go moments ago, for
                    // about 10 seconds): still looking, or still lost with the last values on screen.
                    Code::OpenFailed if matches!(was, Connection::Looking | Connection::Lost) => was,
                    // An exchange that did not complete: the mouse is there, on its way back.
                    Code::Io if was == Connection::Lost => was,
                    // Not found, or found but not openable: the window says no mouse (open_failed has no state of its
                    // own yet).
                    _ => Connection::NoMouse,
                };
                if next == Connection::NoMouse {
                    let mut snapshot = lock(&self.shared.snapshot);
                    snapshot.mouse = None;
                    snapshot.values.clear();
                    snapshot.battery = None;
                    snapshot.lighting.clear();
                    drop(snapshot);
                    self.serial = None;
                }
                self.set_connection(next);
                let missing = if error.code() == Code::NoMouse { Missing::Absent } else { Missing::Unreachable };
                self.schedule.missed(Instant::now(), missing, self.window_open());
            }
        }
    }

    /// Reads every readable setting this connection reaches. A mouse that stops answering on the way is `Lost`, and is
    /// asked nothing more. Leaving the app does not wait for it.
    fn read_everything(&mut self) {
        self.read(true);
    }

    fn read(&mut self, may_be_dropped: bool) {
        let Some(session) = self.session.as_ref() else { return };
        let settings: Vec<String> = session
            .settings()
            .into_iter()
            .filter(|spec| spec.readable && session.reaches(&spec.id))
            .map(|spec| spec.id)
            .collect();
        let mut lost = false;
        for setting in settings {
            if may_be_dropped && self.shared.leaving() {
                return;
            }
            let Some(session) = self.session.as_mut() else { return };
            match session.read(&setting) {
                Ok(value) => self.publish_value(setting, value),
                Err(error) if stopped_answering(error.code()) => {
                    lost = true;
                    break;
                }
                // A setting the mouse refuses stays unknown; the others are still shown. Diagnostics has the detail.
                Err(_) => {}
            }
        }
        self.after_reading(lost);
    }

    /// Over Bluetooth a mouse that falls asleep while it is still storing a write loses a group of its settings to the
    /// factory's (PROTOCOL.md; through the receiver it does not). Once it answers again, every setting it held before
    /// and holds no more is written back; nothing can have changed them while it slept but the mouse itself. Left out:
    /// the battery, and which stage is active and the DPI it gives, which the mouse's own DPI button changes, perhaps
    /// to wake it. When the mouse stops answering on the way, what is left is owed to the next repair, which is then
    /// `unfinished` business.
    fn repair(&mut self, held: &BTreeMap<String, Value>, unfinished: bool) {
        let now = lock(&self.shared.snapshot).values.clone();
        if serial_of(held).is_none() || serial_of(held) != serial_of(&now) {
            return;
        }
        let Some(session) = self.session.as_ref() else { return };
        let mut specs = session.settings();
        specs.sort_by_key(|spec| spec.restore_order);
        let mut lost: Vec<(String, Value)> = Vec::new();
        for spec in specs.iter().filter(|spec| spec.restorable && spec.writable) {
            let (Some(before), Some(after)) = (held.get(&spec.id), now.get(&spec.id)) else { continue };
            match (spec.id.as_str(), before, after) {
                (sensitivity::CURRENT, ..) => {}
                (sensitivity::STAGES, Value::Stages(before), Value::Stages(after)) => {
                    if before.stages != after.stages {
                        let mut stages = before.clone();
                        stages.active = after.active.min(stages.stages.len() as u8).max(1);
                        lost.push((spec.id.clone(), Value::Stages(stages)));
                    }
                }
                _ if before != after => lost.push((spec.id.clone(), before.clone())),
                _ => {}
            }
        }
        if lost.is_empty() && !unfinished {
            return;
        }
        let in_mouse = lost.clone();
        let mut event = RepairEvent { restored: Vec::new(), failed: Vec::new() };
        let mut owed: Option<BTreeMap<String, Value>> = None;
        for (setting, value) in lost {
            let Some(session) = self.session.as_mut() else { break };
            if let Some(owed) = &mut owed {
                owed.insert(setting, value);
                continue;
            }
            match session.put_back(&setting, &value) {
                Ok(outcome) => {
                    if let Outcome::Confirmed { after, .. } = outcome {
                        self.publish_value(setting.clone(), after);
                        self.read_followers(&setting);
                    }
                    event.restored.push(setting);
                }
                Err(error) => {
                    if stopped_answering(error.code()) {
                        owed = Some(BTreeMap::from([(setting.clone(), value)]));
                    }
                    event.failed.push(UndoFailure { setting, code: error.code(), detail: error.to_string() });
                }
            }
        }
        // This session's backup was taken while the settings were lost: with what they were before, it is how the mouse
        // was before Myelin Mouse's next change, for Undo all.
        if let Some(mut backup) = self.session.as_ref().and_then(|s| s.session_backup().cloned()) {
            for (setting, value) in &mut backup.settings {
                if let Some((_, before)) = in_mouse.iter().find(|(id, _)| id == setting) {
                    value.clone_from(before);
                }
            }
            self.keep_undo_point(backup);
        }
        // A mouse gone again is `Lost`, which the window shows; what it still lacks is not a failure yet, as the next
        // repair puts it back.
        let gone = owed.is_some();
        if let Some(owed) = owed {
            event.failed.retain(|failure| !owed.contains_key(&failure.setting));
            self.owed = Some(owed);
        }
        if !(event.restored.is_empty() && event.failed.is_empty()) {
            self.tell(Event::Repaired(event));
        }
        if gone {
            self.after_reading(true);
        }
    }

    /// Reads what changes without Myelin Mouse: the battery, and the sensitivity, which the mouse's own DPI button
    /// moves.
    fn read_what_moves(&mut self) {
        if self.session.is_some() && self.synapse_took_over() {
            return;
        }
        let mut lost = false;
        for setting in [power::BATTERY, sensitivity::STAGES, sensitivity::CURRENT] {
            if self.shared.leaving() {
                return;
            }
            let Some(session) = self.session.as_mut() else { return };
            // A mouse without the setting answers an error of its own, before anything is sent.
            match session.read(setting) {
                Ok(value) => {
                    let known = lock(&self.shared.snapshot).values.get(setting) == Some(&value);
                    // The battery is told every time, with the time it was read.
                    if setting == power::BATTERY || !known {
                        self.publish_value(setting.to_owned(), value);
                    }
                }
                Err(error) => lost |= stopped_answering(error.code()),
            }
            if lost {
                break;
            }
        }
        self.after_reading(lost);
    }

    fn after_reading(&mut self, lost: bool) {
        if lost {
            self.let_go();
            self.set_connection(Connection::Lost);
        } else {
            self.set_connection(Connection::Ready);
        }
    }

    /// Closes the connection; the mouse is looked for again at once.
    fn let_go(&mut self) {
        self.collect_log();
        self.session = None;
        self.schedule.disconnected(Instant::now());
    }

    fn publish_value(&mut self, setting: String, value: Value) {
        if setting == power::BATTERY {
            if let Value::Level(level) = value {
                if level == u8::MAX && self.connected_at.is_some_and(|at| at.elapsed() < self.battery_settles) {
                    // Not measured yet: the last level known stays, and the battery is read again in a second.
                    self.schedule.read_again(Instant::now());
                    return;
                }
                let battery = Battery { percent: percent_of(level), at_ms: now_ms() };
                #[cfg(feature = "recorded")]
                let battery = Battery { at_ms: battery.at_ms.saturating_sub(self.connect.read_earlier()), ..battery };
                lock(&self.shared.snapshot).battery = Some(battery.clone());
                self.tell(Event::Battery(battery));
            }
        }
        if let Value::Effect(effect) = &value {
            self.saw_effect(&setting, effect);
        }
        lock(&self.shared.snapshot).values.insert(setting.clone(), value.clone());
        self.tell(Event::Value(ValueRead { setting, value }));
    }

    fn set_connection(&self, connection: Connection) {
        let changed = {
            let mut snapshot = lock(&self.shared.snapshot);
            let changed = snapshot.connection != connection;
            snapshot.connection = connection;
            changed
        };
        if changed {
            self.tell(Event::Connection(connection));
        }
    }
}

/// The feature a setting belongs to: the part of its id before the first dot ("sensitivity.stages").
fn feature_of(setting: &str) -> &str {
    setting.split('.').next().unwrap_or(setting)
}

fn stopped_answering(code: Code) -> bool {
    matches!(code, Code::Asleep | Code::Lost | Code::Io | Code::NoMouse)
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}
