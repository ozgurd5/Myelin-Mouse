//! The messages in the window, and the writes they are about: one confirmation at a time, which goes after a while, and
//! failures that stay until they are closed or settled by the next message about the same thing.

use std::collections::BTreeMap;

use myelin_core::features::identity;
use myelin_core::{Code, Value};
use myelin_host::contract::{RepairEvent, WriteEvent, WritePhase};
use myelin_host::Worker;

use super::{words, Model};

/// Where a message stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// In place of the screen's sentence, for a while.
    Done,
    /// In a row of its own until it is closed, though nothing failed.
    Row,
    /// In a row of its own until it is closed or settled.
    Failed,
}

/// The button that a message has beside the one that closes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Help {
    Undo,
    TryAgain,
}

/// The setting a message is about, and which of its stages: where the keyboard goes back to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct About {
    pub setting: String,
    pub stage: Option<u8>,
}

/// What a message is about: the next one about the same takes its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Topic {
    Setting(About),
    UndoAll,
    /// A setting of the program itself.
    Program,
    Precision,
    PutBack,
    NotPutBack,
    /// Something a screen says.
    Said,
}

impl Topic {
    /// The stages are one setting: a message about one stage settles another's.
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Setting(one), Self::Setting(other)) => one.setting == other.setting,
            _ => self == other,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Deed {
    /// Takes the change with this ticket back, to this value.
    Undo { ticket: u32, to: Value },
    /// Writes this value once more.
    Again(Value),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub id: u16,
    pub kind: Kind,
    pub text: String,
    topic: Topic,
    deed: Option<Deed>,
}

impl Notice {
    pub fn help(&self) -> Option<Help> {
        self.deed.as_ref().map(|deed| match deed {
            Deed::Undo { .. } => Help::Undo,
            Deed::Again(_) => Help::TryAgain,
        })
    }

    pub fn about(&self) -> Option<&About> {
        match &self.topic {
            Topic::Setting(about) => Some(about),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Notices {
    list: Vec<Notice>,
    last: u16,
}

impl Notices {
    /// A message about the same thing goes, and with a new confirmation the last one, whatever it was about.
    pub(super) fn add(&mut self, kind: Kind, topic: Topic, text: String, deed: Option<Deed>) {
        self.settle(&topic);
        if kind == Kind::Done {
            self.list.retain(|notice| notice.kind != Kind::Done);
        }
        // Counted round, past those that still stand: a failure can stand for long.
        self.last = self.last.wrapping_add(1);
        while self.list.iter().any(|notice| notice.id == self.last) {
            self.last = self.last.wrapping_add(1);
        }
        self.list.push(Notice { id: self.last, kind, text, topic, deed });
    }

    /// Takes away what stood about this.
    pub(super) fn settle(&mut self, topic: &Topic) {
        self.list.retain(|notice| !notice.topic.same(topic));
    }

    fn take(&mut self, id: u16) -> Option<Notice> {
        let at = self.list.iter().position(|notice| notice.id == id)?;
        Some(self.list.remove(at))
    }

    /// Another mouse answers: what was changed on the last one is neither undone nor tried again on it.
    pub(super) fn another_mouse(&mut self) {
        for notice in &mut self.list {
            notice.deed = None;
        }
    }
}

/// A write that has not ended yet.
#[derive(Debug, Clone, PartialEq)]
struct Waiting {
    ticket: u32,
    value: Value,
}

/// The last change asked for in each setting, while it has not ended.
#[derive(Debug, Default)]
pub(super) struct Writes {
    waiting: BTreeMap<String, Waiting>,
}

impl Writes {
    /// A change that waited behind another of the same setting is dropped for it without a word, so news of a setting
    /// ends the older ones too. A newer one still waits.
    fn ended(&mut self, setting: &str, ticket: u32) {
        if self.waiting.get(setting).is_some_and(|waiting| waiting.ticket <= ticket) {
            self.waiting.remove(setting);
        }
    }
}

/// The last write, while it is a failed one.
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub text: String,
    /// Whether trying again can help.
    pub again: bool,
    setting: String,
    value: Value,
    /// Of the mouse it was meant for, which may be gone by the time that it fails.
    serial: Option<String>,
}

/// Whether the same value can be taken the next time.
const fn can_try_again(code: Code) -> bool {
    matches!(
        code,
        Code::Asleep
            | Code::Lost
            | Code::Io
            | Code::NoMouse
            | Code::Refused
            | Code::Busy
            | Code::BackupFailed
            | Code::Synapse
    )
}

impl Model {
    pub fn notices(&self) -> &[Notice] {
        &self.notices.list
    }

    pub fn close(&mut self, id: u16) {
        self.notices.take(id);
    }

    /// Says something that a screen did, such as that it copied a text.
    pub fn say(&mut self, text: String) {
        self.notices.add(Kind::Done, Topic::Said, text, None);
    }

    /// Says that something a screen tried did not work. A later word of a screen takes its place.
    pub fn say_failed(&mut self, text: String) {
        self.notices.add(Kind::Failed, Topic::Said, text, None);
    }

    /// Does what the message offers, and closes it.
    pub fn help(&mut self, worker: &Worker, id: u16) {
        let Some(notice) = self.notices.list.iter().find(|notice| notice.id == id) else { return };
        let (Topic::Setting(about), Some(deed)) = (&notice.topic, &notice.deed) else { return };
        let (setting, deed) = (about.setting.clone(), deed.clone());
        self.close(id);
        match deed {
            Deed::Undo { ticket, to } => {
                let ticket = worker.undo(ticket);
                self.writes.waiting.insert(setting, Waiting { ticket, value: to });
            }
            // Also what the mouse holds: it may have taken only a part of it.
            Deed::Again(value) => {
                self.ask(worker, &setting, value);
            }
        }
    }

    /// What is being written to this setting.
    pub fn writing(&self, setting: &str) -> Option<&Value> {
        self.writes.waiting.get(setting).map(|waiting| &waiting.value)
    }

    /// Writes a value. Choosing what the mouse already holds writes nothing.
    pub fn write(&mut self, worker: &Worker, setting: &str, value: Value) {
        if self.shown(setting) != Some(&value) {
            self.ask(worker, setting, value);
        }
    }

    /// Writes a value, also one the mouse holds.
    pub(super) fn ask(&mut self, worker: &Worker, setting: &str, value: Value) {
        let ticket = worker.set(setting, value.clone());
        self.writes.waiting.insert(setting.to_owned(), Waiting { ticket, value });
    }

    pub(super) fn written(&mut self, event: &WriteEvent) {
        let WriteEvent { ticket, setting, value, undo, phase } = event;
        let (before, after) = match phase {
            WritePhase::Writing => return,
            WritePhase::Confirmed { before, after } => (before.as_ref(), after),
            WritePhase::Sent { before } => (before.as_ref(), value),
            WritePhase::Failed { code, value_now, .. } => {
                self.writes.ended(setting, *ticket);
                return self.not_written(event, *code, value_now.as_ref());
            }
        };
        self.writes.ended(setting, *ticket);
        self.last_failure = None;
        let (text, stage) = self.words().confirmed(setting, before, after, *undo);
        // Nothing is offered where Undo would write what the mouse holds.
        let before = before.filter(|before| !undo && *before != after);
        let deed = before.map(|before| Deed::Undo { ticket: *ticket, to: before.clone() });
        self.notices.add(Kind::Done, about(setting, stage), text, deed);
    }

    fn not_written(&mut self, event: &WriteEvent, code: Code, value_now: Option<&Value>) {
        let WriteEvent { setting, value, .. } = event;
        let words = self.words();
        let why = words.why_not(setting, code, value, value_now.or_else(|| self.value(setting)));
        let text = words.not_changed(setting, &why);
        let again = can_try_again(code);
        self.last_failure = Some(Failure {
            text: text.clone(),
            again,
            setting: setting.clone(),
            value: value.clone(),
            serial: self.serial.clone(),
        });
        self.notices.add(Kind::Failed, about(setting, None), text, again.then(|| Deed::Again(value.clone())));
    }

    /// An Undo that did nothing: a person who pressed it must not be left to think that it did.
    pub(super) fn undo_forgotten(&mut self, ticket: u32) {
        let found = self.writes.waiting.iter().find(|(_, waiting)| waiting.ticket == ticket);
        let Some(setting) = found.map(|(setting, _)| setting.clone()) else { return };
        self.writes.waiting.remove(&setting);
        let text = self.words().not_put_back(&[&setting], &[words::FORGOTTEN.into()]);
        self.notices.add(Kind::Failed, about(&setting, None), text, None);
    }

    /// Takes away what stood about failed changes, but for these settings: every other one is back as it was.
    pub(super) fn forget_failures(&mut self, but: &[&str]) {
        let stays = |setting: &str| but.contains(&setting);
        self.notices.list.retain(|notice| match &notice.topic {
            Topic::Setting(about) => notice.kind != Kind::Failed || stays(&about.setting),
            _ => true,
        });
        self.last_failure = self.last_failure.take().filter(|failed| stays(&failed.setting));
    }

    /// The last write when it failed, until a later one goes well: not while the setting is written again, nor while
    /// another mouse answers than the one it was meant for.
    pub fn last_failure(&self) -> Option<&Failure> {
        self.last_failure
            .as_ref()
            .filter(|failed| self.writing(&failed.setting).is_none() && failed.serial.as_deref() == self.serial_now())
    }

    pub fn try_last_again(&mut self, worker: &Worker) {
        if let Some(failed) = self.last_failure().filter(|failed| failed.again).cloned() {
            self.notices.settle(&about(&failed.setting, None));
            self.ask(worker, &failed.setting, failed.value);
        }
    }

    pub(super) fn repaired(&mut self, event: &RepairEvent) {
        if !event.restored.is_empty() {
            let restored: Vec<&str> = event.restored.iter().map(String::as_str).collect();
            let text = self.words().lost(&restored, true);
            self.notices.add(Kind::Row, Topic::PutBack, text, None);
        }
        if !event.failed.is_empty() {
            let failed: Vec<&str> = event.failed.iter().map(|failed| failed.setting.as_str()).collect();
            let text = self.words().lost(&failed, false);
            self.notices.add(Kind::Failed, Topic::NotPutBack, text, None);
        }
    }

    /// The serial number of the mouse that answers, once it is read.
    fn serial_now(&self) -> Option<&str> {
        match self.value(identity::SETTING) {
            Some(Value::Identity(identity)) => Some(&identity.serial),
            _ => None,
        }
    }
}

fn about(setting: &str, stage: Option<u8>) -> Topic {
    Topic::Setting(About { setting: setting.to_owned(), stage })
}
