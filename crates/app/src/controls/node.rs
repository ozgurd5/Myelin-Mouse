//! One thing in a window: where it is, how it looks, and what a screen reader is told of it. All of it stands in one
//! place, so none can be drawn without a name.

use std::rc::Rc;

use windows::Win32::Foundation::RECT;

use super::drawing::Drawing;
use super::range::{Range, Say};
use crate::frame::curves::Shape;
use crate::frame::draw::{Face, Side};
use crate::frame::theme::Ink;

/// A name that stays while a page is laid out anew: focus, a drag and half-typed text belong to it. The number tells
/// rows of one kind apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Id(pub &'static str, pub u16);

impl Id {
    const BOX: u16 = 0x8000;
    const GROUP: u16 = 0x4000;
    const PART: u16 = 0x2000;

    /// The number box of a slider: for a screen both are one control.
    pub fn boxed(self) -> Self {
        Self(self.0, self.1 | Self::BOX)
    }

    /// What a screen named it.
    pub fn plain(self) -> Self {
        Self(self.0, self.1 & !Self::BOX)
    }

    /// What a label belongs to in the drawing of the mouse, and the label of such a part.
    pub fn part(self) -> Self {
        Self(self.0, self.1 | Self::PART)
    }

    pub fn whole(self) -> Self {
        Self(self.0, self.1 & !Self::PART)
    }

    /// What holds all choices of this name.
    pub fn group(name: &'static str) -> Self {
        Self(name, Self::GROUP)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Words,
    Heading,
    Button,
    /// Goes to another screen.
    Link,
    Check,
    List,
    /// The arrows choose it at once.
    Row,
    /// Choosing it may write something: the arrows only go to it.
    Option,
    /// Holds choices.
    Group,
    Choice,
    /// A button that opens a menu.
    Drop,
    Slider,
    Field,
    /// Takes the next key somebody presses.
    Recorder,
    Picture,
    /// Something that is said by itself, a failure at once.
    Note {
        urgent: bool,
    },
    /// Comes and goes beside a control, and is said when it comes.
    Status,
    /// Only for the eye.
    Shade,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Nothing,
    Words(String),
    Range(Range),
    Chosen(bool),
    Ticked(bool),
    /// Whether what a button opens is there.
    Open(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Text,
    Muted,
    Heading,
    /// A caution, in words.
    Notice,
    /// The words beside a control that can't be used now.
    Off,
}

/// What a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// It went well. It stands in the strip, for a moment.
    Done,
    /// It went well and stays until it is read.
    Row,
    Failed,
    Caution,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Look {
    /// It only holds others together, or something else draws it.
    Nothing,
    /// The name, behind the sign for a caution.
    Caution,
    Words {
        lines: Vec<String>,
        face: Face,
        tone: Tone,
        side: Side,
    },
    /// A sign that only says something.
    Mark(char, Face, Tone),
    /// A button that is a sign.
    Sign {
        sign: char,
        open: bool,
    },
    /// Opens and closes what stands below it.
    Chevron,
    /// A button that is a word.
    Press,
    Link,
    /// Of the list of screens, with its sign.
    Row {
        sign: char,
    },
    /// Of a list whose chosen row shows more: its cells, each with how far from the left it begins.
    Cells(Vec<(i32, String, Tone)>),
    Check,
    Radio,
    /// Of a row of choices: its lines.
    Choice(Vec<(String, Tone)>),
    Drop,
    Slider,
    /// A slider over all colors.
    Hue,
    Field {
        /// Numbers stand at the right.
        number: bool,
    },
    Swatch(u32),
    /// "?". The number is where the explanation begins.
    Help(i32),
    /// How full, in percent.
    Battery(u8),
    /// The colors of the wheel's light, from the top; none when it is off.
    Wheel(Vec<u32>),
    Fill(Ink),
    /// At the left edge of what is chosen; in high contrast the ground alone shows that.
    Strip,
    Shapes(Vec<(Shape, Ink)>),
    Mouse(Rc<Drawing>),
    /// A control in the drawing with labels.
    Part {
        shape: Shape,
        changed: bool,
        locked: bool,
    },
    /// Its label: the name, and what it does.
    Label {
        name: String,
        lines: Vec<String>,
        tone: Tone,
        side: Side,
        locked: bool,
    },
    /// What was recorded, or what to do.
    Recorder {
        lines: Vec<String>,
        waits: bool,
    },
    Note {
        lines: Vec<String>,
        kind: Kind,
    },
    /// Two columns; the number is where the second begins.
    Pair {
        left: Vec<String>,
        right: Vec<String>,
        second: i32,
        tones: (Tone, Tone),
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: Id,
    /// What holds it; `None` for the window itself.
    pub parent: Option<Id>,
    pub role: Role,
    pub name: String,
    pub value: Value,
    pub look: Look,
    /// In pixels from the top of the content, not of what is in sight.
    pub place: RECT,
    pub enabled: bool,
    /// The mouse stopped answering: it looks as before, only dimmed, and cannot be used.
    pub resting: bool,
    /// It stands on a chosen row, which has colors of its own.
    pub on_chosen: bool,
    /// It does something: when the pointer is released on it, or already when it is pressed.
    pub acts: Acts,
    /// `Tab` stops here.
    pub stop: bool,
    /// What the tooltip says.
    pub tip: Option<String>,
    /// What a screen reader can say besides: an explanation, or why it is grey.
    pub help: Option<String>,
    /// The number box that shows where the knob of this slider is, and how it writes that.
    pub shown_in: Option<(Id, Say)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acts {
    Never,
    OnRelease,
    OnPress,
    /// It follows the pointer until it is released.
    Dragged,
}

impl Node {
    /// Something that is only read. The others are made from it.
    pub fn new(id: Id, role: Role, name: impl Into<String>, look: Look, place: RECT) -> Self {
        Self {
            id,
            parent: None,
            role,
            name: name.into(),
            value: Value::Nothing,
            look,
            place,
            enabled: true,
            resting: false,
            on_chosen: false,
            acts: Acts::Never,
            stop: false,
            tip: None,
            help: None,
            shown_in: None,
        }
    }

    pub fn button(id: Id, name: impl Into<String>, look: Look, place: RECT) -> Self {
        Self { acts: Acts::OnRelease, stop: true, ..Self::new(id, Role::Button, name, look, place) }
    }

    pub fn is_usable(&self) -> bool {
        self.enabled && self.acts != Acts::Never
    }

    /// It is not drawn grey.
    pub fn looks_usable(&self) -> bool {
        self.enabled || self.resting
    }

    /// One of Windows' own fields lies there and speaks for itself. A grey one is drawn like everything else: Windows
    /// would give it a grey of its own.
    pub fn has_window(&self) -> bool {
        self.role == Role::Field && self.enabled
    }

    /// What is typed goes there, and a press puts the keyboard there.
    pub fn is_typed_in(&self) -> bool {
        self.enabled && matches!(self.role, Role::Field | Role::Recorder)
    }

    /// Whether it is there, for the pointer: a part of the drawing has no corners.
    pub fn is_at(&self, x: i32, y: i32) -> bool {
        let there = holds(&self.place, x, y);
        match &self.look {
            Look::Part { shape, .. } => there && shape.holds(x as f32 + 0.5, y as f32 + 0.5),
            _ => there,
        }
    }

    /// A screen reader is told of it by the window itself, or need not be told.
    pub fn is_told(&self) -> bool {
        !self.has_window() && self.role != Role::Shade
    }

    /// Where the middle of a slider's knob may go: from, to.
    pub fn track(&self, knob: i32) -> (i32, i32) {
        (self.place.left + knob, self.place.right - knob)
    }

    /// Everything of it lies elsewhere now.
    pub fn shift(&mut self, x: i32, y: i32) {
        let r = &mut self.place;
        *r = RECT { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y };
        match &mut self.look {
            Look::Help(left) | Look::Pair { second: left, .. } => *left += x,
            Look::Part { shape, .. } => *shape = std::mem::take(shape).placed(x as f32, y as f32, 1.0),
            Look::Shapes(shapes) => {
                for (shape, _) in shapes {
                    *shape = std::mem::take(shape).placed(x as f32, y as f32, 1.0);
                }
            }
            _ => {}
        }
    }
}

pub fn holds(r: &RECT, x: i32, y: i32) -> bool {
    (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
}

/// What somebody did with one of them, with the pointer, the keyboard or a screen reader.
#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub id: Id,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Pressed,
    Slid(f64),
    Typed(String),
    /// A key was pressed in a recorder: its place on the keyboard, and the bits of the modifiers held.
    Recorded {
        place: u16,
        held: u8,
    },
    /// Other modifiers are held now. With none, what was recorded before stays.
    Held(u8),
    /// A question was answered with its button of this place; `None` for Cancel.
    Answered(Option<usize>),
}
