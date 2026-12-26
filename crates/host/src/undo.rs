//! What can be put back: the values that confirmed changes replaced, and each mouse as it was before Myelin Mouse's
//! first write.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use myelin_core::backup::Backup;
use myelin_core::Value;

/// Confirmed changes kept for Undo; a notification's Undo is offered only for a few seconds.
const KEPT: usize = 50;

/// The last confirmed changes of one mouse, each with the value it replaced.
#[derive(Debug, Default)]
pub struct Changes {
    /// By ticket: the setting, and what it held before.
    replaced: HashMap<u32, (String, Value)>,
    order: VecDeque<u32>,
    /// The serial of the mouse they were made to.
    mouse: Option<String>,
}

impl Changes {
    /// These are the changes of the mouse with this serial from now on: one made to another mouse is not undone on it.
    pub fn of_mouse(&mut self, serial: Option<&str>) {
        if self.mouse.as_deref() != serial {
            self.replaced.clear();
            self.order.clear();
            self.mouse = serial.map(str::to_owned);
        }
    }

    pub fn remember(&mut self, ticket: u32, setting: &str, before: Value) {
        self.replaced.insert(ticket, (setting.to_owned(), before));
        self.order.push_back(ticket);
        while self.order.len() > KEPT {
            if let Some(old) = self.order.pop_front() {
                self.replaced.remove(&old);
            }
        }
    }

    /// What the change `ticket` replaced.
    pub fn replaced_by(&self, ticket: u32) -> Option<&(String, Value)> {
        self.replaced.get(&ticket)
    }

    /// Whether one of these changes replaced this value of the setting: the mouse held it before.
    pub fn held_before(&self, setting: &str, value: &Value) -> bool {
        self.replaced.values().any(|(changed, before)| changed == setting && before == value)
    }
}

/// What "Undo all changes" puts back: the backup taken before the first write since the app started.
#[derive(Debug, Clone)]
pub struct UndoPoint {
    pub backup: Backup,
    /// The settings that hold something else since, by Myelin Mouse's writes: what a connection that does not reach
    /// them leaves undone.
    pub changed: BTreeSet<String>,
}

/// An Undo point for each mouse, by its serial.
pub type UndoPoints = BTreeMap<String, UndoPoint>;

impl UndoPoint {
    pub const fn new(backup: Backup) -> Self {
        Self { backup, changed: BTreeSet::new() }
    }

    /// Takes the settings this point lacks from the backup of a later session, taken before that session's first
    /// write: over Bluetooth a backup leaves out what only the receiver reaches, which nothing has written since.
    pub fn complete(&mut self, later: &Backup) {
        for (setting, value) in &later.settings {
            if !self.backup.settings.iter().any(|(id, _)| id == setting) {
                self.backup.settings.push((setting.clone(), value.clone()));
            }
        }
    }

    /// Notes what a setting holds after a write.
    pub fn wrote(&mut self, setting: &str, after: &Value) {
        if self.backup.settings.iter().any(|(id, then)| id == setting && then != after) {
            self.changed.insert(setting.to_owned());
        } else {
            self.changed.remove(setting);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backup(settings: &[(&str, u32)]) -> Backup {
        Backup {
            format: 1,
            mouse: "Test".into(),
            vendor_id: 1,
            product_id: 2,
            serial: "S1".into(),
            firmware: "1.0".into(),
            taken_at: "2026-12-05T01:01:01Z".into(),
            settings: settings.iter().map(|(id, n)| ((*id).to_owned(), Value::Number(*n))).collect(),
        }
    }

    #[test]
    fn an_undo_point_from_bluetooth_takes_what_only_the_receiver_reaches_from_a_later_backup() {
        let mut point = UndoPoint::new(backup(&[("power.sleep", 300)]));
        point.complete(&backup(&[("power.sleep", 600), ("report_rate", 1000)]));
        assert_eq!(point.backup, backup(&[("power.sleep", 300), ("report_rate", 1000)]), "the first value stays");
    }

    #[test]
    fn an_undo_point_knows_which_settings_hold_something_else_since() {
        let mut point = UndoPoint::new(backup(&[("power.sleep", 300), ("report_rate", 1000)]));
        point.wrote("report_rate", &Value::Number(500));
        point.wrote("power.sleep", &Value::Number(600));
        point.wrote("power.sleep", &Value::Number(300));
        assert_eq!(point.changed.iter().collect::<Vec<_>>(), ["report_rate"], "the sleep timer went back by itself");
    }

    #[test]
    fn the_last_fifty_changes_are_kept() {
        let mut changes = Changes::default();
        changes.of_mouse(Some("S1"));
        for ticket in 1..=51 {
            changes.remember(ticket, "power.sleep", Value::Number(ticket));
        }
        assert_eq!(changes.replaced_by(1), None);
        assert_eq!(changes.replaced_by(2), Some(&("power.sleep".to_owned(), Value::Number(2))));
        assert!(changes.held_before("power.sleep", &Value::Number(51)));
        changes.of_mouse(Some("S1"));
        assert!(changes.replaced_by(51).is_some(), "the same mouse again");
        changes.of_mouse(Some("S2"));
        assert!(changes.replaced_by(51).is_none(), "another mouse");
    }
}
