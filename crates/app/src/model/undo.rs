//! "Undo all changes": what it would do, the question before it, and what came of it.

use myelin_core::features::sensitivity::{CURRENT, STAGES};
use myelin_core::Code;
use myelin_host::contract::{UndoAllEvent, UndoFailure, UndoPreview};
use myelin_host::{Connection, Worker};

use super::notices::{Kind, Topic};
use super::{words, Model, Question};

#[derive(Debug)]
pub(super) struct UndoAll {
    /// What it would do now; `None` while this mouse was not changed.
    pub(super) ahead: Option<UndoPreview>,
    /// Something came that may have changed it.
    pub(super) stale: bool,
    pub(super) running: Option<Running>,
}

impl UndoAll {
    pub(super) const fn new() -> Self {
        Self { ahead: None, stale: true, running: None }
    }
}

#[derive(Debug)]
pub(super) struct Running {
    pub(super) ticket: u32,
    what: UndoPreview,
}

impl Model {
    /// Finds out what Undo all changes would do, if that may be something else than before. For after the last of the
    /// events that wait: each of them alone would ask for it.
    pub fn catch_up(&mut self, worker: &Worker) {
        if std::mem::take(&mut self.undo.stale) {
            self.undo.ahead = worker.undo_preview();
            if let Some(ahead) = &mut self.undo.ahead {
                without_the_follower(&mut ahead.changes, |change| &change.setting);
            }
        }
    }

    /// The question to ask before it. `None` while it can do nothing: its button and its row are gray.
    pub fn undo_all_question(&self) -> Option<Question> {
        let ahead = self.undo.ahead.as_ref().filter(|ahead| !ahead.changes.is_empty())?;
        let usable = self.connection() == Connection::Ready && self.undo.running.is_none();
        usable.then(|| self.words().undo_all_question(ahead, &self.taken_at(ahead)))
    }

    /// Whether it is putting things back at this moment.
    pub fn is_undoing_all(&self) -> bool {
        self.undo.running.is_some()
    }

    /// What it would do, in a sentence.
    pub fn undo_all_says(&self) -> String {
        let ahead = self.undo.ahead.as_ref().map(|ahead| (ahead.changes.len(), self.taken_at(ahead)));
        words::undo_all(ahead.as_ref().map(|(n, time)| (*n, time.as_str())))
    }

    pub(super) fn undo_all(&mut self, worker: &Worker) {
        if self.undo_all_question().is_some() {
            if let Some(what) = self.undo.ahead.clone() {
                self.undo.running = Some(Running { ticket: worker.undo_all(), what });
            }
        }
    }

    pub(super) fn undone_all(&mut self, event: &UndoAllEvent) {
        let Some(Running { what, .. }) = self.undo.running.take_if(|running| running.ticket == event.ticket) else {
            return;
        };
        if event.failed.is_empty() {
            self.forget_failures(&[]);
            let text = words::undone_all(&self.taken_at(&what));
            return self.notices.add(Kind::Done, Topic::UndoAll, text, None);
        }
        let mut failures = event.failed.clone();
        without_the_follower(&mut failures, |failed| &failed.setting);
        let mut failed: Vec<&str> = failures.iter().map(|failed| failed.setting.as_str()).collect();
        // One without a name stands for all of them.
        if failed.contains(&"") {
            failed.clear();
        } else {
            self.forget_failures(&failed);
        }
        let text = self.words().not_put_back(&failed, &self.reasons(&failures, &what));
        self.notices.add(Kind::Failed, Topic::UndoAll, text, None);
    }

    /// Each reason once, in the order they came.
    fn reasons(&self, failed: &[UndoFailure], what: &UndoPreview) -> Vec<String> {
        let far = |failed: &UndoFailure| failed.code == Code::Forbidden && !self.reaches(&failed.setting);
        let words = self.words();
        let mut reasons: Vec<String> = Vec::new();
        for one in failed {
            let then = what.changes.iter().find(|change| change.setting == one.setting).map(|change| &change.then);
            let reason = match then {
                _ if far(one) => {
                    let all = failed.iter().filter(|other| far(other)).map(|other| other.setting.as_str());
                    words.not_reached(all)
                }
                Some(then) => words.why_not(&one.setting, one.code, then, self.value(&one.setting)),
                None => words::why_nothing(one.code).into(),
            };
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
        reasons
    }

    fn taken_at(&self, ahead: &UndoPreview) -> String {
        // A backup writes its time itself, so one that cannot be read does not come.
        self.words().clock(milliseconds(&ahead.taken_at).unwrap_or_default())
    }
}

/// The DPI the mouse is set to is kept and put back apart from the stages. It follows the active one, so beside the
/// stages it is nothing of its own; alone it is there when other software set it.
fn without_the_follower<T>(all: &mut Vec<T>, setting: impl Fn(&T) -> &str) {
    if all.iter().any(|one| setting(one) == STAGES) {
        all.retain(|one| setting(one) != CURRENT);
    }
}

/// `YYYY-MM-DDTHH:MM:SSZ` in milliseconds after the start of 1970.
fn milliseconds(utc: &str) -> Option<u64> {
    let number = |from: usize, to: usize| utc.get(from..to)?.parse::<u64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    // A year here begins in March, so that the day a leap year adds is its last.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year.checked_sub(1)?, month + 9) };
    let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + day;
    // 1 January 1970, counted in the same way.
    let days = days.checked_sub(719_469)?;
    Some((days * 86_400 + number(11, 13)? * 3600 + number(14, 16)? * 60 + number(17, 19)?) * 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_of_a_backup_is_read_as_it_is_written() {
        for (text, seconds) in [
            ("1970-01-01T00:00:00Z", 0),
            ("2000-02-29T23:59:59Z", 951_868_799),
            ("2000-03-01T00:00:00Z", 951_868_800),
            ("2026-12-31T12:02:03Z", 1_798_718_523),
        ] {
            assert_eq!(milliseconds(text), Some(seconds * 1000), "{text}");
        }
        assert_eq!((milliseconds(""), milliseconds("1969-12-31T00:00:00Z")), (None, None));
    }
}
