//! "Also on this mouse": the settings that only this mouse has, at the end of the screen their name belongs to. They are
//! laid out from what the mouse's file says of them, so a mouse with a setting of its own needs no line of code here.
//! The frame adds it to every screen; no screen knows of it.

use std::cell::RefCell;

use myelin_core::feature::{SettingKind, SettingSpec, Unit};
use myelin_core::value::{level_of, percent_of};
use myelin_core::Value;
use myelin_host::Worker;

use crate::controls::node::{Action, Id, Tone, What};
use crate::controls::range::Range;
use crate::controls::ui::{RangeRow, Ui};
use crate::frame::ScreenId;
use crate::model::notices::About;
use crate::model::numbers::lowest_percent;
use crate::model::{words, Model};

const ROW: i32 = 32;
/// The room of the name before its choices, and the least that a choice has.
const NAME: i32 = 204;
const CHOICE: i32 = 64;
const BEFORE: &str = "also.";

/// What the control of this setting is called. An `Id` needs a name that lasts, so each is made once and kept.
fn name_of(setting: &str) -> &'static str {
    thread_local!(static NAMES: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) });
    NAMES.with_borrow_mut(|names| {
        if let Some(name) = names.iter().find(|name| name.strip_prefix(BEFORE) == Some(setting)) {
            return *name;
        }
        let name: &'static str = Box::leak(format!("{BEFORE}{setting}").into_boxed_str());
        names.push(name);
        name
    })
}

/// Whether this belongs here and not to the screen.
pub fn is_its(id: Id) -> bool {
    id.0.starts_with(BEFORE)
}

/// Lays it out below the screen, if this mouse has something for it.
pub fn lay_out(ui: &mut Ui, model: &Model, screen: ScreenId) {
    let specs = model.also_on(screen);
    if specs.is_empty() {
        return;
    }
    ui.heading("Also on this mouse");
    for spec in specs {
        one(ui, model, spec, Id(name_of(&spec.id), 0));
    }
}

fn one(ui: &mut Ui, model: &Model, spec: &SettingSpec, id: Id) {
    let (setting, words) = (spec.id.as_str(), model.words());
    let name = words.name(setting);
    let (value, usable) = (model.shown(setting), model.is_usable(setting));
    let writing = model.writing(setting).is_some();
    let far = !model.reaches(setting);
    match (&spec.kind, value) {
        (SettingKind::Range { .. } | SettingKind::Level { .. }, Some(value)) if spec.writable => {
            let Some((range, boxed, unit)) = range(&spec.kind, value) else { return };
            let limits = format!("{} to {}", (range.say.0)(range.low), (range.say.0)(range.high));
            let row =
                RangeRow { id, name: &name, explained: None, limits: &limits, range, boxed, unit, writing, usable };
            let row = ui.range(row);
            if far {
                row.helped(words::ONLY_RECEIVER);
            }
        }
        (SettingKind::Switch, Some(Value::Switch(on))) if spec.writable => ui.line(ROW, |line| {
            let check = line.check(id, &name, *on).usable(usable);
            if far {
                check.helped(words::ONLY_RECEIVER);
            }
            line.gap(8);
            line.writing(writing);
        }),
        (SettingKind::Choice { values, .. }, Some(value)) if spec.writable => {
            let texts: Vec<String> = values.iter().map(|n| words.value(setting, &Value::Number(*n))).collect();
            let chosen = values.iter().position(|n| *value == Value::Number(*n));
            choices(ui, id.0, &name, &texts, chosen, (usable, far, writing));
        }
        // Something to read, or not read yet.
        (_, value) => ui.line(ROW, |line| {
            let text = value.map_or_else(|| words::UNKNOWN.to_owned(), |value| words.value(setting, value));
            line.end(|line| line.words(&text, if value.is_some() { Tone::Text } else { Tone::Muted }));
            line.words(&name, if value.is_some() { Tone::Text } else { Tone::Muted });
        }),
    }
    if far {
        ui.words(words::ONLY_RECEIVER, Tone::Muted);
    }
}

/// Joined buttons at the right end of the name's line, or below it as radio buttons where they are too many for that.
fn choices(
    ui: &mut Ui,
    id: &'static str,
    name: &str,
    texts: &[String],
    chosen: Option<usize>,
    (usable, far, writing): (bool, bool, bool),
) {
    let wide = texts.iter().map(|text| ui.wide(text) + 20).max().unwrap_or(0).max(CHOICE);
    let beside = NAME + wide * texts.len() as i32 <= ui.width();
    let tone = if usable { Tone::Text } else { Tone::Muted };
    ui.line(ROW, |line| {
        if beside {
            let one_line: Vec<[(&str, Tone); 1]> = texts.iter().map(|text| [(text.as_str(), Tone::Text)]).collect();
            let one_line: Vec<&[(&str, Tone)]> = one_line.iter().map(|text| &text[..]).collect();
            line.end(|line| {
                let row = line.choices(id, name, &one_line, chosen, wide).usable(usable);
                if far {
                    row.helped(words::ONLY_RECEIVER);
                }
            });
        }
        line.words(name, tone);
        line.gap(8);
        line.writing(writing);
    });
    if !beside {
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        // The box and what is free around it belong to each.
        let columns = (ui.width() / (wide + 24)).clamp(1, 4);
        let all = ui.radios(id, name, &texts, chosen, columns as usize).usable(usable);
        if far {
            all.helped(words::ONLY_RECEIVER);
        }
    }
}

type Written = fn(f64) -> String;

/// The slider of a number: where it is, how its box writes it, and in what unit.
fn range(kind: &SettingKind, value: &Value) -> Option<(Range, Written, &'static str)> {
    let whole: Written = |n| n.to_string();
    match (kind, value) {
        (SettingKind::Range { min, max, step, unit }, Value::Number(at)) => {
            let (say, boxed, unit): (Written, Written, _) = match unit {
                Unit::None => (whole, whole, ""),
                Unit::Dpi => (|n| format!("{n} DPI"), whole, "DPI"),
                Unit::Hz => (|n| format!("{n} Hz"), whole, "Hz"),
                Unit::Percent => (|n| format!("{n}%"), whole, "%"),
                // As it is typed: in minutes, to the hundredth.
                Unit::Seconds => {
                    (|n| words::duration(n as u32), |n| ((n / 60.0 * 100.0).round() / 100.0).to_string(), "min")
                }
            };
            let ends = (f64::from(*min), f64::from(*max));
            Some((Range::even(ends, f64::from((*step).max(1)), f64::from(*at), say), boxed, unit))
        }
        (SettingKind::Level { min }, Value::Level(at)) => {
            let ends = (f64::from(lowest_percent(*min)), 100.0);
            Some((Range::even(ends, 1.0, f64::from(percent_of(*at)), |n| format!("{n}%")), whole, "%"))
        }
        _ => None,
    }
}

/// Somebody did something with one of them.
pub fn action(action: &Action, model: &mut Model, worker: &Worker, screen: ScreenId) {
    let found = {
        let specs = model.also_on(screen);
        let spec = specs.into_iter().find(|spec| action.id.0.strip_prefix(BEFORE) == Some(&spec.id));
        spec.and_then(|spec| {
            let typed = |text: &str| model.typed(&spec.id, text);
            let value = wanted(&spec.kind, model.shown(&spec.id), action, typed)?;
            Some((spec.id.clone(), value))
        })
    };
    if let Some((setting, value)) = found {
        model.write(worker, &setting, value);
    }
}

/// The value that was meant; `None` for nothing new. A level has more steps than there are percents, so the same percent
/// is no change.
fn wanted(
    kind: &SettingKind,
    held: Option<&Value>,
    action: &Action,
    typed: impl FnOnce(&str) -> Option<Value>,
) -> Option<Value> {
    let value = match (kind, &action.what) {
        (_, What::Typed(text)) => typed(text)?,
        (SettingKind::Range { .. }, What::Slid(to)) => Value::Number(*to as u32),
        (SettingKind::Level { .. }, What::Slid(to)) => Value::Level(level_of(*to as u8)),
        (SettingKind::Switch, What::Pressed) => Value::Switch(held != Some(&Value::Switch(true))),
        (SettingKind::Choice { values, .. }, What::Pressed) => Value::Number(*values.get(usize::from(action.id.1))?),
        _ => return None,
    };
    match (held, &value) {
        (Some(Value::Level(held)), Value::Level(to)) if percent_of(*held) == percent_of(*to) => None,
        _ => Some(value),
    }
}

/// The control of this setting, when it stands here.
pub fn control(about: &About, model: &Model, screen: ScreenId) -> Option<Id> {
    let specs = model.also_on(screen);
    let spec = specs.into_iter().find(|spec| spec.id == about.setting)?;
    let chosen = match (&spec.kind, model.shown(&about.setting)) {
        (SettingKind::Choice { values, .. }, Some(Value::Number(held))) => {
            values.iter().position(|value| value == held)
        }
        _ => None,
    };
    Some(Id(name_of(&spec.id), chosen.unwrap_or(0) as u16))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(what: What) -> Action {
        Action { id: Id(name_of("wheel"), 1), what }
    }

    #[test]
    fn each_kind_writes_what_was_meant() {
        let none = |_: &str| None;
        let range = SettingKind::Range { min: 5, max: 120, step: 5, unit: Unit::Seconds };
        assert_eq!(wanted(&range, None, &told(What::Slid(45.0)), none), Some(Value::Number(45)));
        let typed = |text: &str| (text == "0.5").then_some(Value::Number(30));
        assert_eq!(wanted(&range, None, &told(What::Typed("0.5".into())), typed), Some(Value::Number(30)));
        assert_eq!(wanted(&range, None, &told(What::Typed("much".into())), typed), None);

        let level = SettingKind::Level { min: 1 };
        // 128 and 127 are both 50%.
        assert_eq!(wanted(&level, Some(&Value::Level(127)), &told(What::Slid(50.0)), none), None);
        assert_eq!(wanted(&level, Some(&Value::Level(127)), &told(What::Slid(51.0)), none), Some(Value::Level(130)));

        let on = Value::Switch(true);
        assert_eq!(wanted(&SettingKind::Switch, Some(&on), &told(What::Pressed), none), Some(Value::Switch(false)));
        let off = Some(&Value::Switch(false));
        assert_eq!(wanted(&SettingKind::Switch, off, &told(What::Pressed), none), Some(on));

        let choice = SettingKind::Choice { values: vec![2, 4, 8], unit: Unit::None };
        assert_eq!(wanted(&choice, None, &told(What::Pressed), none), Some(Value::Number(4)));
        assert_eq!(wanted(&SettingKind::Readout { unit: Unit::None }, None, &told(What::Pressed), none), None);
    }

    #[test]
    fn a_time_stands_in_the_box_as_it_is_typed() {
        let kind = SettingKind::Range { min: 5, max: 120, step: 5, unit: Unit::Seconds };
        let (range, boxed, unit) = range(&kind, &Value::Number(30)).expect("a slider");
        assert_eq!((boxed(range.at), unit), ("0.5".into(), "min"));
        assert_eq!((boxed(5.0), boxed(100.0)), ("0.08".into(), "1.67".into()));
        assert_eq!(((range.say.0)(range.low), (range.say.0)(range.high)), ("5 s".into(), "2 min".into()));
    }

    #[test]
    fn a_name_is_made_once() {
        assert_eq!((name_of("wheel"), name_of("power.wake")), ("also.wheel", "also.power.wake"));
        assert!(std::ptr::eq(name_of("wheel"), name_of("wheel")));
        assert!(is_its(Id(name_of("lift"), 0)) && !is_its(Id("dpi", 0)));
    }
}
