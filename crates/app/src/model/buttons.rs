//! The buttons and the wheel: what each can be given, and which of them do something else than their usual job.

use myelin_core::feature::{Control, SettingKind};
use myelin_core::value::Action;
use myelin_core::Value;

use super::{words, Model};

/// The kinds of action, in the order they are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Scroll,
    Mouse,
    Key,
    Media,
    Nothing,
    HyperShift,
}

impl Kind {
    const ALL: [Self; 6] = [Self::Scroll, Self::Mouse, Self::Key, Self::Media, Self::Nothing, Self::HyperShift];

    /// Of an action; `None` for one set by other software that this program does not know.
    pub const fn of(action: &Action) -> Option<Self> {
        Some(match action {
            Action::Scroll => Self::Scroll,
            Action::Mouse { .. } => Self::Mouse,
            Action::Key { .. } => Self::Key,
            Action::Media { .. } => Self::Media,
            Action::Nothing => Self::Nothing,
            Action::HyperShift => Self::HyperShift,
            Action::Unknown { .. } => return None,
        })
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Scroll => "Scroll",
            Self::Mouse => "Mouse button",
            Self::Key => "Keyboard key or shortcut",
            Self::Media => "Media and apps",
            Self::Nothing => "Nothing",
            Self::HyperShift => "HyperShift",
        }
    }
}

/// One control of the mouse, as its file describes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Button<'a> {
    pub setting: &'a str,
    pub control: &'a Control,
    actions: &'a [String],
    media: &'a [u16],
}

impl Button<'_> {
    /// What it can be given.
    pub fn kinds(&self) -> Vec<Kind> {
        let offers = |id: &str| self.actions.iter().any(|action| action == id);
        let can = |kind: &Kind| match kind {
            Kind::Scroll => self.control.wheel.is_some(),
            Kind::Mouse => offers("mouse"),
            Kind::Key => offers("key"),
            Kind::Media => offers("media"),
            Kind::Nothing => offers("nothing"),
            Kind::HyperShift => self.control.hypershift && offers("hypershift"),
        };
        Kind::ALL.into_iter().filter(can).collect()
    }

    /// The media and app codes it can be given, in the order they are listed.
    pub fn media(&self) -> Vec<u16> {
        words::MEDIA.iter().map(|(code, ..)| *code).filter(|code| self.media.contains(code)).collect()
    }

    /// What it does on an ordinary mouse. `None` for a button that has no usual job, as the top one: whatever it does,
    /// somebody chose it.
    fn usual(&self) -> Option<Action> {
        match self.control.code {
            _ if self.control.wheel.is_some() => Some(Action::Scroll),
            _ if self.control.hypershift => Some(Action::HyperShift),
            // The mouse numbers its first five as it numbers their clicks.
            button @ 1..=5 => Some(Action::Mouse { button }),
            _ => None,
        }
    }
}

impl Model {
    /// The controls of the mouse, as its file lists them.
    pub fn buttons(&self) -> impl Iterator<Item = Button<'_>> {
        self.specs.iter().filter_map(|spec| match &spec.kind {
            SettingKind::Action { control, actions, media } => {
                Some(Button { setting: &spec.id, control, actions, media })
            }
            _ => None,
        })
    }

    /// What a control does, as the screen shows it; `None` while it is not read.
    pub fn action(&self, setting: &str) -> Option<&Action> {
        match self.shown(setting) {
            Some(Value::Action(action)) => Some(action),
            _ => None,
        }
    }

    /// Whether a control does something else than its usual job.
    pub fn is_changed(&self, button: &Button) -> bool {
        self.action(button.setting).is_some_and(|action| button.usual().as_ref() != Some(action))
    }

    /// The names of the controls that hold an action set by other software, for the middle of a sentence. `None` when
    /// there are none.
    pub fn set_by_others(&self) -> Option<String> {
        let unknown = |button: &Button| self.action(button.setting).is_some_and(|action| Kind::of(action).is_none());
        let names: Vec<String> = self.buttons().filter(unknown).map(|b| self.words().inside(b.setting)).collect();
        (!names.is_empty()).then(|| words::list(names))
    }
}
