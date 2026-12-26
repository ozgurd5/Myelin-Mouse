//! What the program knows and does, for the window and the tray alike: the mouse as the worker tells of it, the
//! program's own settings, the writes under way, and the messages about them. It knows nothing of windows, controls or
//! pixels, and it never waits. It belongs to the window's thread.
//!
//! What stands in it comes from the mouse or from Windows, never from what was asked of them: a value being written is
//! kept apart until the mouse is read again.

pub mod background;
pub mod buttons;
pub mod keys;
pub mod lighting;
pub mod more;
pub mod notices;
pub mod numbers;
pub mod stages;
#[cfg(all(test, feature = "recorded"))]
mod tests;
pub mod undo;
pub mod words;

use std::sync::Arc;
use std::time::Duration;

use myelin_core::feature::SettingKind;
use myelin_core::features::{identity, power, sensitivity};
use myelin_core::value::{Dpi, Stages};
use myelin_core::{SettingSpec, Value};
use myelin_host::contract::{Battery, MouseInfo};
use myelin_host::settings::Change;
use myelin_host::{Connection, Event, Settings, Snapshot, Store, System, Worker};

use background::Told;
use notices::{Failure, Notices, Writes};
use undo::UndoAll;
use words::Words;

/// A question before something is done. Its first button does it, the other one, Cancel, nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// Given to [`Model::answered`] when the first button was pressed.
    pub asks: Asks,
    pub title: String,
    pub text: String,
    pub button: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asks {
    /// This change, and the tray it needs.
    TrayNeeded(Change),
    /// The tray off, and what needs it.
    TrayGoes,
    UndoAll,
}

/// A DPI that is not the active stage's: other software set it, or the mouse took a change only in part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OffStage {
    pub text: String,
    /// The stage that can be made active again.
    pub stage: u8,
    /// Whether it can be added as a stage: it is none yet, and there is room.
    pub can_add: bool,
    current: Dpi,
}

pub struct Model {
    snapshot: Snapshot,
    /// What the mouse last found says of its settings: they still have names once it is gone.
    specs: Vec<SettingSpec>,
    /// The serial number of the mouse that last told one.
    serial: Option<String>,
    store: Store,
    system: Arc<dyn System>,
    writes: Writes,
    notices: Notices,
    last_failure: Option<Failure>,
    undo: UndoAll,
    told: Told,
    precision: bool,
}

impl Model {
    pub fn new(snapshot: Snapshot, store: Store, system: Arc<dyn System>) -> Self {
        let precision = system.pointer_precision();
        let serial = match snapshot.values.get(identity::SETTING) {
            Some(Value::Identity(identity)) => Some(identity.serial.clone()),
            _ => None,
        };
        Self {
            specs: snapshot.mouse.as_ref().map(|mouse| mouse.settings.clone()).unwrap_or_default(),
            snapshot,
            serial,
            store,
            system,
            writes: Writes::default(),
            notices: Notices::default(),
            last_failure: None,
            undo: UndoAll::new(),
            told: Told::default(),
            precision,
        }
    }

    /// Takes one piece of news from the worker.
    pub fn apply(&mut self, event: &Event) {
        let snapshot = &mut self.snapshot;
        self.undo.stale |= !matches!(event, Event::Battery(_) | Event::Lighting(_) | Event::Diagnostics(_));
        match event {
            Event::Connection(connection) => {
                snapshot.connection = *connection;
                // As the worker does: only then is nothing known of it any more.
                if *connection == Connection::NoMouse {
                    snapshot.mouse = None;
                    snapshot.values.clear();
                    snapshot.battery = None;
                    snapshot.lighting.clear();
                }
            }
            Event::Mouse(mouse) => {
                self.specs.clone_from(&mouse.settings);
                snapshot.mouse = Some(mouse.clone());
                snapshot.values.clear();
            }
            Event::Value(read) => {
                snapshot.values.insert(read.setting.clone(), read.value.clone());
                if let (identity::SETTING, Value::Identity(identity)) = (read.setting.as_str(), &read.value) {
                    self.answers_as(&identity.serial);
                }
            }
            Event::Battery(battery) => {
                snapshot.battery = Some(battery.clone());
                self.low_battery();
            }
            Event::Lighting(lighting) => snapshot.lighting.clone_from(lighting),
            Event::Write(event) => self.written(event),
            Event::UndoForgotten(ticket) => self.undo_forgotten(*ticket),
            Event::UndoAll(event) => self.undone_all(event),
            Event::Repaired(event) => self.repaired(event),
            Event::Diagnostics(_) => {}
        }
    }

    fn answers_as(&mut self, serial: &str) {
        if self.serial.as_deref() != Some(serial) {
            if self.serial.is_some() {
                self.notices.another_mouse();
                self.told = Told::Nothing;
            }
            self.serial = Some(serial.to_owned());
        }
    }

    // What is so.

    pub fn connection(&self) -> Connection {
        self.snapshot.connection
    }

    /// Everything the worker told of the mouse.
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn mouse(&self) -> Option<&MouseInfo> {
        self.snapshot.mouse.as_ref()
    }

    /// Whether there are screens to show: the mouse answers, or did until just now.
    pub fn is_known(&self) -> bool {
        matches!(self.connection(), Connection::Ready | Connection::Lost)
    }

    /// The mouse, while it is known.
    fn known_mouse(&self) -> Option<&MouseInfo> {
        self.mouse().filter(|_| self.is_known())
    }

    /// The window's title.
    pub fn title(&self) -> String {
        words::title(self.known_mouse())
    }

    /// The mouse's name in the bar.
    pub fn name(&self) -> Option<&str> {
        self.known_mouse().map(words::short_name)
    }

    /// What stands beside the name in the bar, or in its place: how the mouse is connected, or why it is not there.
    pub fn link(&self) -> &str {
        words::away(self.connection()).or_else(|| self.mouse().map(words::link)).unwrap_or_default()
    }

    /// Whether there is a battery to speak of. Only a mouse that has none says no: while none is known, the next one may
    /// have one, and a mouse that sleeps or was lost is known still.
    pub fn has_battery(&self) -> bool {
        self.mouse().is_none_or(|mouse| mouse.settings.iter().any(|spec| spec.id == power::BATTERY))
    }

    /// The battery as last read. A reading can be left from the mouse before this one.
    fn battery_told(&self) -> Option<&Battery> {
        self.snapshot.battery.as_ref().filter(|_| self.has_battery())
    }

    pub fn battery(&self) -> Option<u8> {
        self.battery_told().map(|battery| battery.percent)
    }

    /// Whether the battery and the stages were read, of these what the mouse has and this connection reaches: the bar
    /// and the first page begin with them.
    pub fn has_first_values(&self) -> bool {
        let settled = |setting, read| read || self.kind(setting).is_none() || !self.reaches(setting);
        self.mouse().is_some()
            && settled(power::BATTERY, self.battery().is_some())
            && settled(sensitivity::STAGES, self.stages().is_some())
    }

    /// When the battery was read, in words, and how long they stay true: they grow old without an event.
    pub fn battery_read(&self, now_ms: u64) -> Option<(String, Option<Duration>)> {
        self.battery_told().map(|battery| self.words().read_when(battery.at_ms, now_ms))
    }

    /// Whether the battery is at the level where it is called low, or below.
    pub fn battery_is_low(&self) -> bool {
        self.battery().is_some_and(|percent| percent <= self.settings().low_battery_at)
    }

    pub fn tooltip(&self) -> String {
        words::tooltip(self.connection(), self.battery(), self.stages())
    }

    /// What the mouse holds, as last read.
    pub fn value(&self, setting: &str) -> Option<&Value> {
        self.snapshot.values.get(setting)
    }

    /// What a control shows: the value being written, else what the mouse holds.
    pub fn shown(&self, setting: &str) -> Option<&Value> {
        self.writing(setting).or_else(|| self.value(setting))
    }

    /// What the mouse's file says of a setting: its limits, its steps, its unit.
    pub fn kind(&self, setting: &str) -> Option<&SettingKind> {
        self.specs.iter().find(|spec| spec.id == setting).map(|spec| &spec.kind)
    }

    /// Whether this connection reaches the setting.
    pub fn reaches(&self, setting: &str) -> bool {
        self.mouse().is_some_and(|mouse| !mouse.unreachable.iter().any(|far| far == setting))
    }

    /// Whether the setting can be changed now.
    pub fn is_usable(&self, setting: &str) -> bool {
        self.connection() == Connection::Ready && self.reaches(setting) && self.value(setting).is_some()
    }

    pub fn words(&self) -> Words<'_> {
        Words { specs: &self.specs, system: &*self.system }
    }

    pub fn system(&self) -> &dyn System {
        &*self.system
    }

    /// The program's own settings. They are changed with [`change`](Self::change).
    pub fn settings(&self) -> &Settings {
        self.store.settings()
    }

    /// For the window's place, which is no setting a person changes.
    pub fn store(&mut self) -> &mut Store {
        &mut self.store
    }

    // The sensitivity stages.

    /// The stages as a control shows them.
    pub fn stages(&self) -> Option<&Stages> {
        match self.shown(sensitivity::STAGES) {
            Some(Value::Stages(stages)) => Some(stages),
            _ => None,
        }
    }

    /// Makes a stage active, if there is one with this number and it is not active already. While the mouse is at a
    /// DPI of its own, choosing even the active one brings it back to that stage.
    pub fn choose_stage(&mut self, worker: &Worker, stage: u8) {
        let Some(stages) = self.stages().filter(|stages| stages::dpi_of(stages, stage).is_some()) else { return };
        if stage != stages.active || self.off_stage().is_some() {
            let chosen = Stages { active: stage, ..stages.clone() };
            self.ask(worker, sensitivity::STAGES, Value::Stages(chosen));
        }
    }

    /// Whether the mouse is set to a DPI that is not its active stage's. Not told while the stages are being written.
    pub fn off_stage(&self) -> Option<OffStage> {
        let (Some(Value::Stages(stages)), Some(Value::Dpi(current))) =
            (self.value(sensitivity::STAGES), self.value(sensitivity::CURRENT))
        else {
            return None;
        };
        let other = stages.active_dpi()? != *current && self.writing(sensitivity::STAGES).is_none();
        let of_another = stages.stages.contains(current);
        other.then(|| OffStage {
            text: if of_another {
                words::not_the_active_stage(*current, stages.active)
            } else {
                words::not_a_stage(*current)
            },
            stage: stages.active,
            can_add: !of_another && stages.stages.len() < self.most_stages(),
            current: *current,
        })
    }

    /// How many stages the mouse can hold.
    pub fn most_stages(&self) -> usize {
        match self.kind(sensitivity::STAGES) {
            Some(SettingKind::Stages { max_stages, .. }) => usize::from(*max_stages),
            _ => 0,
        }
    }

    /// Adds the DPI the mouse is set to as a stage, and makes that the active one.
    pub fn add_off_stage(&mut self, worker: &Worker) {
        let Some(off) = self.off_stage().filter(|off| off.can_add) else { return };
        let Some(mut stages) = self.stages().cloned() else { return };
        stages.stages.push(off.current);
        stages.active = stages.stages.len() as u8;
        self.ask(worker, sensitivity::STAGES, Value::Stages(stages));
    }
}
