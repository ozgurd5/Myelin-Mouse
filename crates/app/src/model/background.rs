//! What the program does while its window is closed, and its own settings: the tray, the low battery notification,
//! and starting with Windows. None of it needs a window.

use myelin_host::settings::{Change, NotChanged};
use myelin_host::Worker;

use super::notices::{Kind, Topic};
use super::{words, Asks, Model, Question};

/// Where the second notification comes, whatever level was chosen for the first.
const LAST: u8 = 5;

/// How far down the battery was already told: the notification comes once at each, and again only after the battery was
/// above the chosen level.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Told {
    #[default]
    Nothing,
    Low,
    Last,
}

impl Model {
    /// Changes a setting of the program. What needs the tray while it is off, and switching the tray off while
    /// something needs it, is only done once the question given back is [`answered`](Self::answered).
    pub fn change(&mut self, change: Change) -> Option<Question> {
        let now = self.store.settings();
        let feature = match change {
            Change::Tray(false) => {
                if let Some(question) = words::tray_goes(now) {
                    return Some(question);
                }
                None
            }
            Change::LowBattery(true) => Some(words::LOW_BATTERY),
            Change::StartWithWindows(true) => Some(words::START_WITH_WINDOWS),
            _ => None,
        };
        if let Some(feature) = feature.filter(|_| !now.tray) {
            return Some(words::tray_needed(Asks::TrayNeeded(change), feature));
        }
        self.changed(change);
        None
    }

    /// The first button of a question was pressed.
    pub fn answered(&mut self, worker: &Worker, asks: Asks) {
        match asks {
            Asks::UndoAll => self.undo_all(worker),
            Asks::TrayGoes => {
                self.changed(Change::Tray(false));
            }
            Asks::TrayNeeded(change) => {
                // Both or neither: the message says that nothing was changed.
                if self.changed(Change::Tray(true)) && !self.changed(change) {
                    let _ = self.store.change(Change::Tray(false), &*self.system);
                }
            }
        }
    }

    fn changed(&mut self, change: Change) -> bool {
        match self.store.change(change, &*self.system) {
            Ok(()) => {
                self.notices.settle(&Topic::Program);
                self.low_battery();
                true
            }
            // The box goes back to the level that holds.
            Err(NotChanged::OutOfRange) => {
                self.notices.add(Kind::Failed, Topic::Program, words::LEVELS.into(), None);
                false
            }
            Err(NotChanged::NeedsTray | NotChanged::Windows(_) | NotChanged::Disk(_)) => {
                self.notices.add(Kind::Failed, Topic::Program, words::NOT_SAVED.into(), None);
                false
            }
        }
    }

    /// Tells that the battery is low, if it is and that was not told yet.
    pub(super) fn low_battery(&mut self) {
        let (Some(percent), Some(mouse)) = (self.battery(), &self.snapshot.mouse) else { return };
        let settings = self.store.settings();
        let now = match percent {
            ..=LAST => Told::Last,
            _ if percent <= settings.low_battery_at => Told::Low,
            _ => Told::Nothing,
        };
        if now == Told::Nothing {
            self.told = Told::Nothing;
        } else if settings.low_battery && now > self.told {
            self.told = now;
            let body = words::battery_low(words::short_name(mouse), percent, now == Told::Last);
            self.system.notify(words::BATTERY_LOW, &body);
        }
    }

    /// Whether Windows speeds the pointer up now.
    pub fn pointer_precision(&self) -> bool {
        self.precision
    }

    /// Reads again what Windows' own dialogs may have changed. For when the window comes to the front.
    pub fn look_at_windows(&mut self) {
        self.precision = self.system.pointer_precision();
    }

    /// Switches it, for every mouse on this computer. Windows tells every window of it before this returns, the
    /// program's own too.
    pub fn set_pointer_precision(&mut self, on: bool) {
        // What came of it is read, whatever Windows answers.
        let _ = self.system.set_pointer_precision(on);
        self.look_at_windows();
        let (kind, text) = if self.precision == on {
            (Kind::Done, words::precision_is(on))
        } else {
            (Kind::Failed, words::PRECISION_NOT_CHANGED.into())
        };
        self.notices.add(kind, Topic::Precision, text, None);
    }

    /// Whether the pointer is faster now than through the receiver, by that setting alone.
    pub fn pointer_is_faster(&self) -> bool {
        self.precision && self.mouse().is_some_and(|mouse| mouse.connection == "bluetooth")
    }
}
