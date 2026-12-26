//! Buttons: the mouse with a label for each of its controls, and beside it the panel in which the chosen one gets
//! another action. An action is written as soon as it is chosen; only a kind of action that has choices of its own, and
//! a shortcut that was recorded, wait for one more step.

mod keys;
#[cfg(all(test, feature = "recorded"))]
mod tests;

use std::rc::Rc;

use myelin_core::value::Action;
use myelin_core::Value;
use myelin_host::{Event, Worker};

use self::keys::{Recording, Shortcut, Shown};
use crate::controls::drawing::Drawing;
use crate::controls::mouse::Label;
use crate::controls::node::{self, Id, Tone, What};
use crate::controls::ui::{Ui, Wide};
use crate::frame::theme::Ink;
use crate::frame::{Feature, Later, Question, Row, Screen, ScreenId};
use crate::model::buttons::{Button, Kind};
use crate::model::notices::About;
use crate::model::{keys as all_keys, words, Model};

const SENTENCE: &str = "What each control does. Stored in the mouse, so it works without Myelin Mouse running.";
const NOT_HERE: &str =
    "Not in this version: second button layer (HyperShift), stage switching with the DPI button, macros.";
const NOT_READ: &str = "What this control does wasn't read. Refresh (F5) reads it again.";
const LOCKED: &str = "The left button can't be changed, so the mouse always has a way to click.";
const PRESS: &str = "Press the key or shortcut now. Tab moves on. Alt+F4 and keys Windows keeps, such as Win+L, can't \
                     be recorded.";
const HYPERSHIFT: &str = "A button that, while held, can give the other buttons a second set of actions. It is this \
                          button's role when the mouse ships. Whether it works with Myelin Mouse isn't known yet.";

/// Each comes back with the number of the control, the kind or the choice.
const CONTROL: &str = "control";
const KIND: &str = "kind";
const CLICK: &str = "click";
const MEDIA: &str = "media";
/// A key of the list; its number is the mouse's.
const LISTED: &str = "listed";
const KEY: Id = Id("key", 0);
const OTHERS: Id = Id("others", 0);
const USE: Id = Id("use", 0);
const NOTHING: Id = Id("nothing", 0);
const QUESTION: Id = Id("question", 0);

/// The panel stands beside the drawing from this width on, else below it, in two columns while there is room for them.
const BESIDE: i32 = 755;
const PANEL: i32 = 248;
const SECOND: i32 = 340;
/// Less room than this is none for radio buttons in two columns, nor for the longest words between two controls.
const NARROWEST: i32 = 290;
const BETWEEN: i32 = 16;
const GAP: i32 = 8;

#[derive(Default)]
pub struct Buttons {
    /// The picture of the mouse, and the text it was read from: another mouse has another one.
    drawing: Option<(String, Option<Rc<Drawing>>)>,
    /// The settings in the order of their labels.
    settings: Vec<String>,
    /// The setting of the chosen control.
    chosen: Option<String>,
    /// The kind whose choices are shown, when it is another than that of the action.
    kind: Option<Kind>,
    keys: Recording,
    /// What is written when the question is answered with yes, and to which setting.
    asked: Option<(String, Action)>,
}

/// What the panel is about.
struct Panel<'a> {
    model: &'a Model,
    button: Button<'a>,
    /// What the control does; `None` when that could not be read.
    action: Option<&'a Action>,
    kind: Option<Kind>,
    usable: bool,
    /// How many columns radio buttons have.
    columns: usize,
}

impl Buttons {
    /// The chosen control and its number; at first it is the one before all others that can be changed.
    fn button<'m>(&self, model: &'m Model) -> Option<(usize, Button<'m>)> {
        let all: Vec<Button> = model.buttons().collect();
        let chosen = all.iter().position(|button| Some(button.setting) == self.chosen.as_deref());
        let at = chosen.or_else(|| all.iter().position(|button| !button.control.locked))?;
        Some((at, all[at]))
    }

    /// The panel is about this control from now on, and shows what it does.
    fn choose(&mut self, at: usize) {
        self.chosen = self.settings.get(at).cloned();
        (self.kind, self.keys) = (None, Recording::default());
    }

    fn drawing(&mut self, model: &Model) -> Option<Rc<Drawing>> {
        let text = model.mouse()?.drawing.as_deref()?;
        if self.drawing.as_ref().is_none_or(|(of, _)| of != text) {
            self.drawing = Some((text.to_owned(), Drawing::read(text)));
        }
        self.drawing.as_ref()?.1.clone()
    }

    /// Gives a control another action. Where a job goes that nothing else does, it asks first.
    fn set(&mut self, action: Action, model: &mut Model, worker: &Worker, later: &mut Later) {
        let Some((_, button)) = self.button(model) else { return };
        let question = question(model, &button, &action);
        let setting = button.setting.to_owned();
        match question {
            Some(question) => {
                self.asked = Some((setting, action));
                later.ask(question);
            }
            None => self.write(&setting, action, model, worker),
        }
    }

    /// From here on the panel shows what the control does, and no longer what somebody looked at.
    fn write(&mut self, setting: &str, action: Action, model: &mut Model, worker: &Worker) {
        (self.kind, self.keys) = (None, Recording::default());
        model.write(worker, setting, Value::Action(action));
    }
}

/// What is asked before this control loses what it does now.
fn question(model: &Model, button: &Button, to: &Action) -> Option<Question> {
    let from = model.action(button.setting).filter(|from| *from != to)?;
    let (title, text, yes) = match (from, &button.control.wheel) {
        (Action::Scroll, Some(way)) => {
            let name = model.words().name(button.setting);
            let does = match to {
                Action::Nothing => "nothing".into(),
                _ => format!("\"{}\"", model.words().action(to)),
            };
            (
                format!("Stop scrolling {way}?"),
                format!(
                    "{name} will do {does} instead of scrolling {way}. Scrolling {way} stops working until you set it \
                     back to Scroll."
                ),
                format!("Remap {name}"),
            )
        }
        (Action::HyperShift, _) => (
            "Replace HyperShift?".into(),
            "This button is set to HyperShift. Whether HyperShift works with Myelin Mouse isn't known yet; if it does, \
             a second set of button actions becomes usable."
                .into(),
            "Replace".into(),
        ),
        _ => return None,
    };
    Some(Question { id: QUESTION, title, text, buttons: vec![yes] })
}

/// The shortcut that the control has.
fn shortcut(action: Option<&Action>) -> Option<Shortcut> {
    match action {
        Some(Action::Key { modifiers, key }) => Some((*modifiers, *key)),
        _ => None,
    }
}

/// The mouse with its labels, and what this version leaves out.
fn mouse(ui: &mut Ui, model: &Model, drawing: Option<&Rc<Drawing>>, chosen: usize) {
    let words = model.words();
    let texts: Vec<(Button, String, String)> = model
        .buttons()
        .map(|button| {
            let does = model.action(button.setting).map_or(words::UNKNOWN.into(), |action| words.action(action));
            (button, words.name(button.setting), does)
        })
        .collect();
    let labels: Vec<Label> = texts
        .iter()
        .map(|(button, name, does)| {
            let by_others = model.action(button.setting).is_some_and(|action| Kind::of(action).is_none());
            Label {
                part: &button.control.id,
                name,
                does,
                tone: if by_others { Tone::Notice } else { Tone::Text },
                changed: model.is_changed(button),
                locked: button.control.locked,
            }
        })
        .collect();
    if let Some(drawing) = drawing {
        ui.mouse(CONTROL, "Controls of the mouse", drawing, &labels, Some(chosen));
    }
    ui.gap(GAP);
    ui.words(NOT_HERE, Tone::Muted);
    ui.gap(GAP);
}

/// Quiet words with room for so much at least: they change while somebody is at it, and what is below stays there.
fn words_in(ui: &mut Ui, high: i32, text: &str) {
    ui.columns(&[Wide::Part(1), Wide::Units(0)], 0, |n, ui| match n {
        0 => ui.words(text, Tone::Muted),
        _ => ui.gap(high),
    });
}

impl Panel<'_> {
    /// Where the control is, what it does, and the kinds of action it can be given.
    fn about(&self, ui: &mut Ui) {
        let (setting, control, words) = (self.button.setting, self.button.control, self.model.words());
        ui.heading(&words.name(setting));
        if let Some(place) = words.place(setting) {
            ui.words(place, Tone::Muted);
        }
        if self.model.writing(setting).is_some() {
            ui.line(18, |line| line.writing(true));
        } else {
            let now = self.action.map_or(words::UNKNOWN.into(), |action| words.action(action));
            let mut now = format!("Now: {now}");
            // The name of a key stays whole, as on the label and in the field.
            if let Some(last) = now.rfind('+').filter(|_| ui.wide(&now) > ui.width()) {
                now.insert(last + 1, '\n');
            }
            ui.words(&now, Tone::Muted);
        }
        ui.gap(GAP);
        if control.locked {
            return ui.marked('\u{E72E}', Tone::Muted, LOCKED);
        }
        let why_grey = match self.action {
            _ if !self.model.reaches(setting) => Some(words::ONLY_RECEIVER),
            None => Some(NOT_READ),
            Some(_) => None,
        };
        if let Some(why) = why_grey {
            ui.words(why, Tone::Muted);
            ui.gap(GAP);
        }
        let kinds = self.button.kinds();
        let names: Vec<&str> = kinds.iter().map(|kind| kind.name()).collect();
        // An action of other software is none of them.
        let chosen = kinds.iter().position(|kind| Some(*kind) == self.kind);
        let kinds = ui.options(KIND, "Kind of action", &names, chosen).usable(self.usable);
        if let Some(why) = why_grey {
            kinds.helped(why);
        }
    }

    /// The choices of the kind that is chosen.
    fn choices(&self, ui: &mut Ui, keys: &Recording) {
        match self.kind {
            Some(Kind::Mouse) => {
                let chosen = match self.action {
                    Some(Action::Mouse { button }) => usize::from(*button).checked_sub(1),
                    _ => None,
                };
                let name = Kind::Mouse.name();
                ui.radios(CLICK, name, &words::CLICKS, chosen, self.columns).usable(self.usable);
            }
            Some(Kind::Media) => self.media(ui),
            Some(Kind::Key) => self.key(ui, keys),
            Some(Kind::Nothing) => {
                let mut text = "The control does nothing when pressed.".to_owned();
                if self.button.control.wheel.is_some() {
                    text += " Rolling the wheel this way will no longer scroll.";
                }
                ui.words(&text, Tone::Muted);
                ui.gap(GAP);
                ui.button(NOTHING, "Set it to do nothing").usable(self.usable);
            }
            Some(Kind::Scroll) => {
                let way = self.button.control.wheel.as_deref().unwrap_or_default();
                let text = format!("The wheel's normal job. Anything else replaces scrolling {way}.");
                ui.words(&text, Tone::Muted);
            }
            Some(Kind::HyperShift) => ui.words(HYPERSHIFT, Tone::Muted),
            None => {
                if let Some(bytes) = self.action.and_then(words::bytes) {
                    ui.caution(words::KEPT_AS_IT_IS);
                    ui.gap(GAP);
                    ui.words(&format!("Bytes: {bytes}"), Tone::Muted);
                }
            }
        }
    }

    fn media(&self, ui: &mut Ui) {
        /// Of the longest text.
        const ROOM: i32 = 72;
        let codes = self.button.media();
        let about = |code: &u16| words::MEDIA.iter().find(|(of, ..)| of == code);
        let names: Vec<&str> = codes.iter().filter_map(about).map(|(_, name, _)| *name).collect();
        let chosen = match self.action {
            Some(Action::Media { usage }) => codes.iter().position(|code| code == usage),
            _ => None,
        };
        ui.radios(MEDIA, Kind::Media.name(), &names, chosen, self.columns).usable(self.usable);
        let meant = ui.meant(MEDIA).map(usize::from).or(chosen);
        let does = meant.and_then(|at| codes.get(at)).and_then(about).map(|(.., does)| *does);
        let text =
            format!("{}\nWindows decides what opens.", does.unwrap_or("Keys that control playback or open apps."));
        ui.gap(GAP);
        words_in(ui, ROOM, &text);
    }

    fn key(&self, ui: &mut Ui, keys: &Recording) {
        /// Of the longer text, in a narrow panel and in a wide one.
        const ROOM: [i32; 2] = [72, 54];
        let shown = keys.shown(shortcut(self.action));
        let text = shown.text(self.model.system());
        ui.recorder(KEY, "Key or shortcut", text.as_deref()).usable(self.usable);
        ui.gap(GAP);
        let help = match shown {
            _ if keys.is_refused() => "The mouse can't send this key.".into(),
            Shown::Alone(modifiers) => {
                format!("Add a key to {}. A modifier on its own does nothing.", all_keys::held(modifiers))
            }
            _ => PRESS.into(),
        };
        words_in(ui, ROOM[usize::from(ui.width() >= SECOND)], &help);
        ui.gap(GAP);
        ui.line(28, |line| {
            let wide = line.width();
            line.drop(OTHERS, "Other keys", wide).usable(self.usable);
        });
        ui.gap(GAP);
        let ready = matches!(shown, Shown::Shortcut(_));
        let put = ui.button(USE, "Use this key").usable(self.usable && ready);
        if !ready {
            put.helped(&help);
        }
    }
}

impl Screen for Buttons {
    fn id(&self) -> ScreenId {
        ScreenId::Buttons
    }

    fn layout(&mut self, model: &Model, ui: &mut Ui) {
        ui.sentence(SENTENCE);
        self.settings = model.buttons().map(|button| button.setting.to_owned()).collect();
        let Some((at, button)) = self.button(model) else { return };
        let drawing = self.drawing(model);
        let action = model.action(button.setting);
        let beside = ui.width() >= BESIDE;
        let panel = Panel {
            model,
            button,
            action,
            kind: self.kind.or_else(|| action.and_then(Kind::of)),
            usable: model.is_usable(button.setting),
            columns: if beside { 1 } else { 2 },
        };
        if beside {
            ui.columns_with_line(&[Wide::Part(1), Wide::Units(PANEL)], BETWEEN, |n, ui| {
                if n == 0 {
                    return mouse(ui, model, drawing.as_ref(), at);
                }
                panel.about(ui);
                if !button.control.locked {
                    ui.gap(GAP);
                    panel.choices(ui, &self.keys);
                }
            });
            return;
        }
        mouse(ui, model, drawing.as_ref(), at);
        ui.free(1, |free| {
            let wide = free.width();
            free.fill(0, 0, wide, 1, Ink::Line);
        });
        ui.gap(GAP);
        let second = SECOND.min(ui.width() - PANEL - BETWEEN);
        if second < NARROWEST {
            panel.about(ui);
            if !button.control.locked {
                ui.gap(GAP);
                panel.choices(ui, &self.keys);
            }
            return;
        }
        ui.columns(&[Wide::Units(PANEL), Wide::Units(second)], BETWEEN, |n, ui| {
            if n == 0 {
                panel.about(ui);
            } else if !button.control.locked {
                ui.gap(GAP);
                panel.choices(ui, &self.keys);
            }
        });
    }

    fn action(&mut self, action: node::Action, model: &mut Model, worker: &Worker, later: &mut Later) {
        let node::Action { id, what } = action;
        let Some((_, button)) = self.button(model) else { return };
        let holds = shortcut(model.action(button.setting));
        let at = usize::from(id.1);
        match (id, what) {
            (Id(CONTROL, _), What::Pressed) => {
                self.choose(at);
            }
            (Id(KIND, _), What::Pressed) => match button.kinds().get(at) {
                Some(Kind::Scroll) => self.set(Action::Scroll, model, worker, later),
                Some(Kind::HyperShift) => self.set(Action::HyperShift, model, worker, later),
                kind => self.kind = kind.copied(),
            },
            (Id(CLICK, n), What::Pressed) => self.set(Action::Mouse { button: n as u8 + 1 }, model, worker, later),
            (Id(MEDIA, _), What::Pressed) => {
                if let Some(&usage) = button.media().get(at) {
                    self.set(Action::Media { usage }, model, worker, later);
                }
            }
            (NOTHING, What::Pressed) => self.set(Action::Nothing, model, worker, later),
            (KEY, What::Held(bits)) => self.keys.held(bits, holds),
            (KEY, What::Recorded { place, held }) => {
                self.keys.pressed(shortcut(all_keys::recorded(place, held).as_ref()));
            }
            (OTHERS, What::Pressed) => {
                let row = |key: u8| Row::new(Id(LISTED, key.into()), all_keys::name(key, model.system()));
                later.menu_at(OTHERS, all_keys::OTHERS.into_iter().map(row).collect());
            }
            (Id(LISTED, key), What::Pressed) => self.keys.listed(key as u8, holds),
            (USE, What::Pressed) => {
                if let Shown::Shortcut((modifiers, key)) = self.keys.shown(holds) {
                    self.set(Action::Key { modifiers, key }, model, worker, later);
                }
            }
            (QUESTION, What::Answered(answer)) => {
                let asked = self.asked.take().filter(|_| answer.is_some());
                if let Some((setting, action)) = asked {
                    self.write(&setting, action, model, worker);
                }
            }
            _ => {}
        }
    }

    fn event(&mut self, _event: &Event, _model: &Model) {}

    fn control(&mut self, about: &About) -> Option<Id> {
        let at = self.settings.iter().position(|setting| *setting == about.setting)?;
        // What somebody looks at in the panel of the same control stays.
        if self.chosen.as_ref() != self.settings.get(at) {
            self.choose(at);
        }
        Some(Id(CONTROL, at as u16))
    }

    fn features(&self) -> &'static [Feature] {
        const fn row(name: &'static str, text: &'static str) -> Feature {
            Feature { name, commands: &[], text }
        }
        const ROWS: [Feature; 6] = [
            row("Mouse button", "Left, right or middle click, back, forward."),
            row("Keyboard key or shortcut", "Press the key once and it is recorded, with Ctrl, Shift, Alt and Win."),
            row("Media and apps", "Play, volume, mail, calculator and more."),
            row("Nothing", "Switches a control off. The left button always clicks."),
            row("Scroll", "Gives a wheel direction its normal job back."),
            row("HyperShift", "Gives its button the role back that it has when the mouse ships."),
        ];
        &ROWS
    }
}
