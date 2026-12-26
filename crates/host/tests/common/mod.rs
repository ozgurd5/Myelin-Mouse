//! The worker with a recorded mouse and a pretended Windows, in a folder of its own.
#![allow(dead_code)] // each test file uses its part

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use myelin_core::Value;
use myelin_host::contract::{UndoAllEvent, WriteEvent, WritePhase};
use myelin_host::recorded::Recorded;
use myelin_host::system::pretended::Pretended;
use myelin_host::{start, Beats, Connection, Event, Paths, Worker};

/// Longer than anything here takes, on a busy computer too.
const PATIENCE: Duration = Duration::from_secs(20);

/// A folder that goes with the test, and says so when it cannot.
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("myelin-host-{}-{n}", std::process::id()));
        std::fs::create_dir(&folder).expect("a new folder");
        Self(folder)
    }

    pub fn path(&self) -> &Path {
        &self.0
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

/// Looks again at once, and does nothing else by itself.
pub fn quick() -> Beats {
    let never = Duration::from_secs(3600);
    Beats {
        look_again: Duration::from_millis(10),
        look_again_tray: Duration::from_millis(10),
        look_after_news: Duration::from_millis(50),
        synapse: never,
        synapse_tray: never,
        battery: never,
        battery_tray: never,
        battery_again: Duration::from_millis(10),
        news_apart: Duration::from_millis(10),
        ..Beats::usual()
    }
}

pub struct Rig {
    pub worker: Worker,
    pub events: Receiver<Event>,
    pub mouse: Recorded,
    pub system: Arc<Pretended>,
    /// How often the worker called `wake`.
    pub woken: Arc<AtomicUsize>,
}

/// Starts a worker on `mouse`, with its files in `folder`.
pub fn rig(folder: &Path, mouse: &Recorded, beats: Beats) -> Rig {
    let system = Arc::new(Pretended::default());
    let woken = Arc::new(AtomicUsize::new(0));
    let wake = Arc::clone(&woken);
    let (worker, events) = start(
        &Paths::in_folder(folder),
        mouse.connect(),
        Arc::clone(&system) as _,
        beats,
        Box::new(move || {
            wake.fetch_add(1, Ordering::SeqCst);
        }),
    );
    Rig { worker, events, mouse: mouse.clone(), system, woken }
}

impl Rig {
    /// Takes events until `found` answers something, and returns that. What came before it is dropped.
    pub fn wait<T>(&self, what: &str, mut found: impl FnMut(&Event) -> Option<T>) -> T {
        let end = Instant::now() + PATIENCE;
        loop {
            match self.events.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(event) => {
                    if let Some(answer) = found(&event) {
                        return answer;
                    }
                }
                Err(RecvTimeoutError::Timeout) => panic!("waited in vain for {what}"),
                Err(RecvTimeoutError::Disconnected) => panic!("the worker ended before {what}"),
            }
        }
    }

    pub fn until(&self, connection: Connection) {
        self.wait(&format!("{connection:?}"), |event| {
            matches!(event, Event::Connection(now) if *now == connection).then_some(())
        });
    }

    /// How the write with this ticket ended.
    pub fn ended(&self, ticket: u32) -> WritePhase {
        self.wait(&format!("the end of write {ticket}"), |event| match event {
            Event::Write(WriteEvent { ticket: of, phase, .. }) if *of == ticket && *phase != WritePhase::Writing => {
                Some(phase.clone())
            }
            _ => None,
        })
    }

    /// Writes a setting and returns its ticket, once it is confirmed.
    pub fn change(&self, setting: &str, value: Value) -> u32 {
        let ticket = self.worker.set(setting, value.clone());
        match self.ended(ticket) {
            WritePhase::Confirmed { after, .. } => assert_eq!(after, value),
            other => panic!("{setting} was not changed: {other:?}"),
        }
        ticket
    }

    pub fn undone_all(&self, ticket: u32) -> UndoAllEvent {
        self.wait("the end of Undo all", |event| match event {
            Event::UndoAll(event) if event.ticket == ticket => Some(event.clone()),
            _ => None,
        })
    }

    /// Every value the app knows now.
    pub fn value(&self, setting: &str) -> Option<Value> {
        self.worker.snapshot().values.get(setting).cloned()
    }

    /// Ends the worker and returns every event that was left.
    pub fn end(self) -> Vec<Event> {
        assert!(self.worker.finish(PATIENCE), "nothing is left");
        self.events.iter().collect()
    }
}

/// The backups in the folder of a test, the oldest name first.
pub fn backups(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder.join("backups").join("RECORDED0001"))
        .map(|entries| entries.map(|e| e.expect("listed").path()).collect())
        .unwrap_or_default();
    found.sort();
    found
}
