//! What the worker is asked to do, and how requests that wait together become fewer.

use myelin_core::Value;

use crate::undo::Changes;

pub enum Request {
    /// Read every setting again.
    Refresh,
    /// Write a setting through the write guard.
    Set { ticket: u32, setting: String, value: Value },
    /// Write back the value a confirmed change replaced.
    Undo { ticket: u32, of: u32 },
    /// Put back every setting as it was before the first write since the app started.
    UndoAll { ticket: u32 },
    /// Forget the exchanges kept for Diagnostics.
    ClearLog,
    /// Windows told that some device came or went.
    LookNow,
    /// Nothing but to wake the worker, which then sees what else has changed.
    Wake,
    /// Development builds only: make the next write fail inside the write guard (ARCHITECTURE.md, section 7).
    #[cfg(feature = "dev-faults")]
    FailNextWrite(myelin_core::session::Fault),
}

impl Request {
    /// Whether it asks for a change of the mouse, which leaving the app waits for.
    pub const fn is_change(&self) -> bool {
        matches!(self, Self::Set { .. } | Self::Undo { .. } | Self::UndoAll { .. })
    }
}

/// One write, after merging: the ticket its caller holds, the setting, the value, and whether it is an Undo.
pub struct Write {
    pub ticket: u32,
    pub setting: String,
    pub value: Value,
    pub undo: bool,
}

/// A batch of requests cut after each "Undo all changes", with its ticket: a change asked for after it is made after
/// it.
pub fn up_to_each_undo_all(requests: Vec<Request>) -> Vec<(Vec<Request>, Option<u32>)> {
    let mut parts = Vec::new();
    let mut part = Vec::new();
    for request in requests {
        if let Request::UndoAll { ticket } = request {
            parts.push((std::mem::take(&mut part), Some(ticket)));
        } else {
            part.push(request);
        }
    }
    parts.push((part, None));
    parts
}

/// What a batch of requests comes to.
#[derive(Default)]
pub struct Merged {
    /// Whether everything is to be read again.
    pub refresh: bool,
    /// The writes in order, with only the last one for each setting (PRODUCT.md: "Changes to the same control while a
    /// write is in flight are merged into one").
    pub writes: Vec<Write>,
    /// The tickets of the Undos that ask for nothing, as their change is no longer remembered.
    pub forgotten: Vec<u32>,
}

pub fn merge(requests: impl IntoIterator<Item = Request>, changes: &Changes) -> Merged {
    let mut merged = Merged::default();
    for request in requests {
        let write = match request {
            Request::Refresh => {
                merged.refresh = true;
                continue;
            }
            Request::Set { ticket, setting, value } => Write { ticket, setting, value, undo: false },
            Request::Undo { ticket, of } => match changes.replaced_by(of) {
                Some((setting, before)) => {
                    Write { ticket, setting: setting.clone(), value: before.clone(), undo: true }
                }
                None => {
                    merged.forgotten.push(ticket);
                    continue;
                }
            },
            #[cfg(feature = "dev-faults")]
            Request::FailNextWrite(_) => continue,
            Request::UndoAll { .. } | Request::ClearLog | Request::LookNow | Request::Wake => continue,
        };
        merged.writes.retain(|w| w.setting != write.setting);
        merged.writes.push(write);
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(ticket: u32, setting: &str, seconds: u32) -> Request {
        Request::Set { ticket, setting: setting.into(), value: Value::Number(seconds) }
    }

    #[test]
    fn waiting_writes_to_one_setting_are_merged_into_the_last() {
        let requests = vec![set(1, "power.sleep", 360), set(2, "power.low_power", 13), set(3, "power.sleep", 420)];
        let Merged { refresh, writes, .. } = merge(requests, &Changes::default());
        assert!(!refresh);
        let order: Vec<(u32, &str)> = writes.iter().map(|w| (w.ticket, w.setting.as_str())).collect();
        assert_eq!(order, [(2, "power.low_power"), (3, "power.sleep")]);
        assert_eq!(writes[1].value, Value::Number(420));
    }

    #[test]
    fn an_undo_writes_back_the_value_its_change_replaced() {
        let mut changes = Changes::default();
        changes.remember(5, "power.sleep", Value::Number(300));
        let Merged { writes, forgotten, .. } =
            merge(vec![Request::Undo { ticket: 9, of: 5 }, Request::Undo { ticket: 10, of: 77 }], &changes);
        assert_eq!((writes.len(), forgotten), (1, vec![10]), "a change no longer remembered");
        assert!(writes[0].undo && writes[0].ticket == 9 && writes[0].value == Value::Number(300));
    }

    #[test]
    fn a_change_asked_for_after_undo_all_is_made_after_it() {
        let requests =
            vec![set(1, "power.sleep", 360), Request::UndoAll { ticket: 2 }, set(3, "power.sleep", 420), Request::Wake];
        let parts = up_to_each_undo_all(requests);
        let order: Vec<(Vec<u32>, Option<u32>)> = parts
            .into_iter()
            .map(|(part, undo)| (merge(part, &Changes::default()).writes.iter().map(|w| w.ticket).collect(), undo))
            .collect();
        assert_eq!(order, [(vec![1], Some(2)), (vec![3], None)]);
    }

    #[test]
    fn a_refresh_comes_after_the_writes() {
        let Merged { refresh, writes, .. } =
            merge(vec![Request::Refresh, set(1, "power.sleep", 360)], &Changes::default());
        assert!(refresh);
        assert_eq!(writes.len(), 1);
    }
}
