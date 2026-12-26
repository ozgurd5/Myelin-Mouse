//! Performance: the sensitivity stages, the report rate, and Windows' own "Enhance pointer precision".
//!
//! The mouse keeps the DPI it is set to apart from its stages. Only the stages are shown, and what changes them sets
//! the DPI too. When other software set another one, a notice above the stages says so.

use myelin_core::feature::SettingKind;
use myelin_core::features::{report_rate, sensitivity};
use myelin_core::value::{Dpi, Stages};
use myelin_core::Value;
use myelin_host::contract::{WriteEvent, WritePhase};
use myelin_host::{Event, Worker};

use crate::controls::node::{Action, Id, Tone, What};
use crate::controls::range::Range;
use crate::controls::ui::{Free, Line, Ui};
use crate::frame::{Feature, Later, Question, Screen, ScreenId};
use crate::model::notices::About;
use crate::model::stages::{self, Axis, Changed};
use crate::model::{words, Model};

/// Each stage has one of these, counted from 0.
const STAGE: &str = "stage";
const REMOVE: &str = "remove";
/// Two for each stage: sideways, which is the only one while both are the same, and up and down.
const DPI: &str = "dpi";
const RATE: &str = "rate";
const ADD: Id = Id("add", 0);
const SEPARATE: Id = Id("separate", 0);
const PRECISION: Id = Id("precision", 0);
const OFF_STAGE: Id = Id("off_stage", 0);
const USE_STAGE: Id = Id("off_stage.use", 0);
const ADD_OFF_STAGE: Id = Id("off_stage.add", 0);
const FASTER: Id = Id("faster", 0);
const TURN_OFF: Id = Id("faster.off", 0);

/// A row of the stages: what stands at its left before the slider, and at its right behind it.
const BEFORE: i32 = 192;
const BEHIND: i32 = 156;
/// The marks above the sliders between the two ends, those first that stay when there is little room.
const MARKS: [u16; 5] = [400, 1600, 800, 3200, 6400];
/// A letter is as wide as this at every scale.
const LETTER: i32 = 8;

/// What the mouse's file says of its stages.
#[derive(Clone, Copy)]
struct Limits {
    min: u16,
    max: u16,
    step: u16,
    separate: bool,
}

impl Limits {
    fn of(model: &Model) -> Option<Self> {
        match *model.kind(sensitivity::STAGES)? {
            SettingKind::Stages { min, max, step, separate_axes, .. } => {
                Some(Self { min, max, step, separate: separate_axes })
            }
            _ => None,
        }
    }

    fn range(self, at: u16) -> Range {
        let ends = (f64::from(self.min), f64::from(self.max));
        Range::growing(ends, f64::from(self.step), f64::from(at), |dpi| format!("{dpi} DPI"))
    }
}

#[derive(Default)]
pub struct Performance {
    /// Each stage shows two values. It stays on when they become the same, so that no slider goes away under the hand.
    separate: bool,
    /// What the last change of the stages was made with, and the stage its message names.
    changed_with: Option<(Option<u8>, Id)>,
    /// Which report rate is shown.
    rate: u16,
}

/// Why there is no value to show, in words that stand in its place.
fn missing(model: &Model, setting: &str) -> Option<&'static str> {
    if !model.reaches(setting) {
        Some(words::ONLY_RECEIVER)
    } else if model.shown(setting).is_none() {
        Some(words::UNKNOWN)
    } else {
        None
    }
}

/// The stage whose value or place is being written, and whether the stages are written at all.
fn being_written(model: &Model) -> (Option<u8>, bool) {
    let (Some(Value::Stages(held)), Some(Value::Stages(new))) =
        (model.value(sensitivity::STAGES), model.writing(sensitivity::STAGES))
    else {
        return (None, false);
    };
    let stage = match stages::changed(held, new) {
        Changed::Value(n, _) | Changed::Active(n, _) | Changed::Added(n, _) => Some(n),
        Changed::Removed(_) | Changed::Many => None,
    };
    (stage, true)
}

fn write_stages(model: &mut Model, worker: &Worker, change: impl FnOnce(Stages) -> Stages) {
    if let Some(stages) = model.stages().cloned() {
        model.write(worker, sensitivity::STAGES, Value::Stages(change(stages)));
    }
}

impl Performance {
    fn notices(model: &Model, ui: &mut Ui) {
        if let Some(off) = model.off_stage() {
            let back = format!("Use stage {}", off.stage);
            let buttons = [(USE_STAGE, back.as_str()), (ADD_OFF_STAGE, "Add it as a stage")];
            ui.notice(OFF_STAGE, &off.text, &buttons[..if off.can_add { 2 } else { 1 }]);
        }
        if model.pointer_is_faster() {
            ui.notice(
                FASTER,
                "Over Bluetooth the pointer now moves faster than through the receiver. The mouse's DPI is the same; \
                 Windows' \"Enhance pointer precision\" speeds up Bluetooth's fewer, larger movements more.",
                &[(TURN_OFF, "Turn it off")],
            );
        }
    }

    fn stages(&mut self, model: &Model, ui: &mut Ui) {
        let Some(limits) = Limits::of(model) else { return };
        let held = model.stages();
        self.separate |= held.is_some_and(stages::differ);
        let (stage_written, written) = being_written(model);
        /// Less room than this is none for the heading, "writing..." and the check box in one line.
        const ONE_LINE: i32 = 600;
        let one_line = ui.width() >= ONE_LINE;
        let two_values = limits.separate && held.is_some();
        let separate = |line: &mut Line| {
            const NAME: &str = "Separate horizontal and vertical";
            line.check(SEPARATE, NAME, self.separate);
            line.gap(4);
            line.help(NAME, "Lets sideways and up-down movement have different sensitivities.");
        };
        ui.head("Sensitivity stages", |line| {
            line.gap(4);
            line.help(
                "Sensitivity stages",
                "Up to five saved sensitivities. One is active at a time. DPI is how far the pointer moves for each \
                 inch the mouse moves; higher is faster.",
            );
            line.gap(12);
            line.writing(written && stage_written.is_none());
            if two_values && one_line {
                line.end(separate);
            }
        });
        if two_values && !one_line {
            ui.line(28, separate);
        }
        let Some(held) = held else {
            return ui.words(missing(model, sensitivity::STAGES).unwrap_or(words::UNKNOWN), Tone::Muted);
        };
        ui.free(16, |free| {
            for (left, text) in marks(limits, free.width() - BEFORE - BEHIND) {
                free.scale_word(BEFORE + left + text.len() as i32 * LETTER / 2, 0, &text);
            }
        });
        ui.group(STAGE, "Active stage");
        let single = held.stages.len() == 1;
        for (n, &dpi) in (1u8..).zip(&held.stages) {
            let active = n == held.active;
            let row = Row { n, dpi, active, limits, two: self.separate, writes: stage_written == Some(n), single };
            if active {
                ui.chosen(|ui| row.lay(ui));
            } else {
                row.lay(ui);
            }
        }
        let (count, most) = (held.stages.len(), model.most_stages());
        let full = count >= most;
        let why = match (full, single) {
            (true, _) => format!("{count} of {most}. A mouse holds up to {most} stages."),
            (_, true) => format!("{count} of {most}. {LAST}"),
            _ => format!("{count} of {most}"),
        };
        ui.line(36, |line| {
            let add = line.button(ADD, "Add stage").usable(!full);
            if full {
                add.helped(&why);
            }
            line.gap(12);
            line.words(&why, Tone::Muted);
        });
    }

    fn report_rate(&mut self, model: &Model, ui: &mut Ui) {
        let Some(SettingKind::Choice { values, .. }) = model.kind(report_rate::SETTING) else { return };
        ui.head("Report rate", |line| {
            line.gap(4);
            line.help(
                "Report rate",
                "How many times a second the mouse tells the computer where it is. Higher uses a little more battery.",
            );
            line.gap(12);
            line.writing(model.writing(report_rate::SETTING).is_some());
        });
        let shown = match model.shown(report_rate::SETTING) {
            Some(Value::Number(hz)) => values.iter().position(|value| value == hz),
            _ => None,
        };
        self.rate = shown.unwrap_or(0) as u16;
        rates(ui, values, shown, missing(model, report_rate::SETTING));
    }

    fn pointer(model: &Model, ui: &mut Ui) {
        ui.heading("Pointer in Windows");
        ui.check(PRECISION, "Enhance pointer precision", model.pointer_precision());
        ui.words(
            "A setting of Windows, for every mouse on this computer: the faster you move the mouse, the further the \
             pointer goes for the same distance. When it is off, the pointer moves the same over Bluetooth and through \
             the receiver.",
            Tone::Muted,
        );
    }

    fn set_dpi(&self, model: &mut Model, worker: &Worker, control: u16, to: u16) {
        let (stage, up_down) = ((control / 2) as u8 + 1, control % 2 == 1);
        write_stages(model, worker, |all| {
            let Some(now) = stages::dpi_of(&all, stage) else { return all };
            let dpi = match (self.separate, up_down) {
                (false, _) => Dpi { x: to, y: to },
                (_, false) => Dpi { x: to, ..now },
                (_, true) => Dpi { y: to, ..now },
            };
            stages::with_value(all, stage, dpi)
        });
    }

    /// The check box was pressed. Switching it off while a stage has two values asks which one stays.
    fn separate(&mut self, model: &Model, later: &mut Later) {
        if self.separate && model.stages().is_some_and(stages::differ) {
            later.ask(Question {
                id: SEPARATE,
                title: "Use one sensitivity for both directions?".into(),
                text: "Some stages have different horizontal and vertical values. Which should every stage keep?"
                    .into(),
                buttons: vec!["Keep horizontal".into(), "Keep vertical".into()],
            });
        } else {
            self.separate = !self.separate;
        }
    }
}

const LAST: &str = "A mouse needs at least one stage.";

/// The numbers above sliders of this width, each over the place where a slider has it: both ends, and between them
/// those that have room. Tells where each begins.
fn marks(limits: Limits, wide: i32) -> Vec<(i32, String)> {
    let range = limits.range(limits.min);
    let long = |text: &str| text.len() as i32 * LETTER;
    let mut marks: Vec<(i32, String)> = Vec::new();
    let between = MARKS.into_iter().filter(|mark| (limits.min + 1..limits.max).contains(mark));
    for (n, mark) in [limits.min, limits.max].into_iter().chain(between).enumerate() {
        let text = mark.to_string();
        let middle = (range.part(f64::from(mark)) * f64::from(wide)).round() as i32;
        // Those at the ends do not stand out over them.
        let left = (middle - long(&text) / 2).clamp(0, (wide - long(&text)).max(0));
        let has_room = marks
            .iter()
            .all(|(other, said)| left >= other + long(said) + 2 * LETTER || other - 2 * LETTER >= left + long(&text));
        if n < 2 || has_room {
            marks.push((left, text));
        }
    }
    marks.sort_unstable();
    marks
}

/// Every rate of this mouse to choose from, joined, or as radio buttons where there are too many for that.
fn rates(ui: &mut Ui, values: &[u32], shown: Option<usize>, why: Option<&str>) {
    const NAME: &str = "Report rate";
    /// Less room than this is none for a sentence.
    const SENTENCE: i32 = 240;
    let says = why.unwrap_or("The difference is hard to feel. The rate shown is read back from the mouse.");
    let texts: Vec<[String; 2]> = values.iter().map(|hz| [format!("{hz} Hz"), every(*hz)]).collect();
    // As wide as the design has them, unless the words of a fast mouse need more.
    let wide = texts.iter().map(|[_, ms]| ui.wide(ms) + 16).fold(104, i32::max);
    let room = ui.width() - wide * texts.len() as i32;
    if room >= 0 {
        let lines: Vec<_> =
            texts.iter().map(|[hz, ms]| [(hz.as_str(), Tone::Text), (ms.as_str(), Tone::Muted)]).collect();
        let choices: Vec<&[(&str, Tone)]> = lines.iter().map(|lines| &lines[..]).collect();
        ui.line(44, |line| {
            let put = line.choices(RATE, NAME, &choices, shown, wide).usable(why.is_none());
            if let Some(why) = why {
                put.helped(why);
            }
            if room >= SENTENCE {
                line.gap(12);
                line.rest(says, Tone::Muted);
            }
        });
    } else {
        let texts: Vec<String> = texts.iter().map(|text| text.join(", ")).collect();
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        // The box and what is free around it belong to each.
        let wide = texts.iter().map(|text| ui.wide(text) + 44).fold(1, i32::max);
        let columns = (ui.width() / wide).clamp(1, 4);
        let put = ui.radios(RATE, NAME, &texts, shown, columns as usize).usable(why.is_none());
        if let Some(why) = why {
            put.helped(why);
        }
    }
    if room < SENTENCE {
        if room >= 0 {
            ui.gap(8);
        }
        ui.words(says, Tone::Muted);
    }
}

/// How long a mouse with this report rate waits between two reports.
fn every(hz: u32) -> String {
    format!("every {} ms", 1000.0 / f64::from(hz.max(1)))
}

/// One stage with everything that changes it.
struct Row {
    /// Counted from 1, as the mouse counts.
    n: u8,
    dpi: Dpi,
    active: bool,
    limits: Limits,
    two: bool,
    writes: bool,
    single: bool,
}

impl Row {
    fn lay(&self, ui: &mut Ui) {
        let (at, name) = (u16::from(self.n) - 1, format!("Stage {}", self.n));
        // With two values everything that is there once stands between them.
        let (high, down) = if self.two { (64, 14) } else { (36, 0) };
        ui.free(high, |free| {
            let wide = free.width();
            free.at(3, 4 + down, 90, 28, |line| {
                line.gap(7);
                line.radio(Id(STAGE, at), &name, self.active);
            });
            free.at(96, 9 + down, 80, 18, |line| {
                if self.writes {
                    line.writing(true);
                } else if self.active {
                    line.words("active", Tone::Muted);
                }
            });
            if self.two {
                self.value(free, 0, Id(DPI, 2 * at), &format!("{name}, horizontal"), self.dpi.x, "H");
                self.value(free, 28, Id(DPI, 2 * at + 1), &format!("{name}, vertical"), self.dpi.y, "V");
            } else {
                self.value(free, 0, Id(DPI, 2 * at), &name, self.dpi.x, "");
            }
            free.at(wide - 32, 3 + down, 32, 30, |line| {
                let remove = line.sign(Id(REMOVE, at), &format!("Remove stage {}", self.n), '\u{E74D}');
                if self.single {
                    remove.usable(false).helped(LAST);
                }
            });
        });
    }

    /// A slider with its number box, so far down in the row.
    fn value(&self, free: &mut Free, down: i32, id: Id, name: &str, dpi: u16, axis: &str) {
        let wide = free.width();
        free.at(177, 9 + down, LETTER, 18, |line| line.words(axis, Tone::Muted));
        free.at(BEFORE, 4 + down, wide - BEFORE - BEHIND, 28, |line| {
            line.slider(id, name, self.limits.range(dpi), Some(|dpi| dpi.to_string()));
        });
        free.at(wide - 68 - 72, 4 + down, 72, 28, |line| {
            line.number(id, &format!("{name}, DPI"), dpi.to_string(), 72);
        });
        free.at(wide - 36 - 3 * LETTER, 9 + down, 3 * LETTER, 18, |line| line.words("DPI", Tone::Muted));
    }
}

impl Screen for Performance {
    fn id(&self) -> ScreenId {
        ScreenId::Performance
    }

    fn layout(&mut self, model: &Model, ui: &mut Ui) {
        ui.sentence("Changes are written to the mouse when you let go, and read back.");
        Self::notices(model, ui);
        self.stages(model, ui);
        self.report_rate(model, ui);
        Self::pointer(model, ui);
    }

    fn action(&mut self, action: Action, model: &mut Model, worker: &Worker, later: &mut Later) {
        match (action.id, action.what) {
            (Id(STAGE, at), What::Pressed) => model.choose_stage(worker, at as u8 + 1),
            (Id(DPI, control), What::Slid(to)) => self.set_dpi(model, worker, control, to as u16),
            (Id(DPI, control), What::Typed(text)) => {
                let limits = Limits::of(model);
                if let Some(to) = limits.and_then(|limits| stages::typed_dpi(&text, limits.min, limits.max)) {
                    self.set_dpi(model, worker, control, to);
                }
            }
            (Id(REMOVE, at), What::Pressed) => {
                write_stages(model, worker, |all| stages::without(all, at as u8 + 1));
            }
            (ADD, What::Pressed) => write_stages(model, worker, stages::with_added),
            (SEPARATE, What::Pressed) => self.separate(model, later),
            (SEPARATE, What::Answered(Some(button))) => {
                self.separate = false;
                let keep = if button == 0 { Axis::Horizontal } else { Axis::Vertical };
                write_stages(model, worker, |all| stages::with_one_axis(all, keep));
            }
            (USE_STAGE, What::Pressed) => {
                if let Some(off) = model.off_stage() {
                    model.choose_stage(worker, off.stage);
                }
            }
            (ADD_OFF_STAGE, What::Pressed) => model.add_off_stage(worker),
            (Id(RATE, at), What::Pressed) => {
                let hz = match model.kind(report_rate::SETTING) {
                    Some(SettingKind::Choice { values, .. }) => values.get(usize::from(at)).copied(),
                    _ => None,
                };
                if let Some(hz) = hz {
                    model.write(worker, report_rate::SETTING, Value::Number(hz));
                }
            }
            (PRECISION, What::Pressed) => model.set_pointer_precision(!model.pointer_precision()),
            (TURN_OFF, What::Pressed) => model.set_pointer_precision(false),
            _ => {}
        }
    }

    fn event(&mut self, event: &Event, model: &Model) {
        let Event::Write(WriteEvent { setting, value: Value::Stages(new), phase: WritePhase::Writing, .. }) = event
        else {
            return;
        };
        let Some(Value::Stages(held)) = model.value(setting) else { return };
        self.changed_with = Some(match stages::changed(held, new) {
            Changed::Value(n, dpi) => {
                let up_down = stages::dpi_of(held, n).is_some_and(|was| was.x == dpi.x);
                (Some(n), Id(DPI, 2 * (u16::from(n) - 1) + u16::from(up_down)))
            }
            Changed::Active(n, _) => (Some(n), Id(STAGE, u16::from(n) - 1)),
            Changed::Added(n, _) => (Some(n), ADD),
            Changed::Removed(n) => (None, Id(REMOVE, u16::from(n) - 1)),
            Changed::Many => (None, SEPARATE),
        });
    }

    fn control(&mut self, about: &About) -> Option<Id> {
        match about.setting.as_str() {
            sensitivity::STAGES => Some(match (about.stage, self.changed_with) {
                (None, Some((_, id))) => id,
                (Some(n), Some((Some(of), id))) if n == of => id,
                // It was made on another screen, or in the tray.
                (n, _) => Id(STAGE, u16::from(n.unwrap_or(1)).saturating_sub(1)),
            }),
            report_rate::SETTING => Some(Id(RATE, self.rate)),
            _ => None,
        }
    }

    fn features(&self) -> &'static [Feature] {
        &[
            Feature {
                name: "Sensitivity stages",
                commands: &[],
                text: "One to five stages, each from 100 to 18000 DPI. Drag the slider, or type a value.",
            },
            Feature {
                name: "Separate horizontal and vertical",
                commands: &[],
                text: "Gives each stage two values, for sideways and for up and down.",
            },
            Feature {
                name: "Report rate",
                commands: &[],
                text:
                    "How often the mouse tells the computer where it is: 125, 500 or 1000 times a second. Only through \
                       the receiver.",
            },
            Feature {
                name: "Enhance pointer precision",
                commands: &[],
                text: "Windows' own setting, which makes the pointer faster over Bluetooth.",
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::node::{Node, Role};
    use crate::controls::ui::AtHand;
    use crate::frame::draw::Kit;

    fn said(min: u16, max: u16, wide: i32) -> Vec<String> {
        let limits = Limits { min, max, step: 50, separate: true };
        marks(limits, wide).into_iter().map(|(_, text)| text).collect()
    }

    #[test]
    fn the_marks_end_where_the_slider_of_this_mouse_ends() {
        assert_eq!(said(100, 18000, 407), ["100", "400", "800", "1600", "3200", "6400", "18000"]);
        assert_eq!(said(100, 18000, 299), ["100", "400", "1600", "18000"], "where there is little room");
        assert_eq!(said(100, 30000, 407), ["100", "400", "800", "1600", "3200", "6400", "30000"]);
        assert_eq!(said(200, 3200, 407), ["200", "400", "800", "1600", "3200"]);
        assert_eq!(said(400, 6500, 407), ["400", "800", "1600", "3200", "6500"], "6400 would lie under 6500");
        for wide in 80..900 {
            let marks = marks(Limits { min: 100, max: 26000, step: 50, separate: true }, wide);
            assert_eq!((marks[0].1.as_str(), marks[marks.len() - 1].1.as_str()), ("100", "26000"));
            let ends = marks.windows(2).all(|two| two[0].0 + two[0].1.len() as i32 * LETTER < two[1].0);
            assert!(ends, "{wide}: {marks:?}");
        }
    }

    /// The words over the sliders are only for the eye, so no test of the window finds them.
    #[test]
    fn each_mark_stands_over_the_place_where_a_slider_has_it() {
        let limits = Limits { min: 100, max: 18000, step: 50, separate: true };
        let marks = marks(limits, 407);
        for (left, text) in &marks[1..marks.len() - 1] {
            let middle = f64::from(left + text.len() as i32 * LETTER / 2);
            let part = limits.range(100).part(text.parse().expect("a number"));
            assert!((middle - part * 407.0).abs() <= 1.0, "{text} at {middle}");
        }
        let (left, text) = &marks[marks.len() - 1];
        assert_eq!((marks[0].0, left + text.len() as i32 * LETTER), (0, 407), "the ends stay between the ends");
    }

    /// The page of the smallest window: 755 wide.
    fn laid_out(values: &[u32], why: Option<&str>) -> Vec<Node> {
        let kit = Kit::new(96, "Consolas");
        let mut ui = Ui::new(&kit, 20, 775, AtHand::default());
        rates(&mut ui, values, Some(0), why);
        ui.done().nodes
    }

    #[test]
    fn every_report_rate_has_room_however_many_there_are() {
        let seven = [125, 250, 500, 1000, 2000, 4000, 8000];
        for count in 1..=seven.len() {
            let nodes = laid_out(&seven[..count], None);
            let told: Vec<&Node> = nodes.iter().filter(|n| matches!(n.role, Role::Choice | Role::Words)).collect();
            let names: Vec<&str> = told.iter().map(|n| n.name.as_str()).collect();
            let mut wanted: Vec<String> = seven[..count].iter().map(|hz| format!("{hz} Hz, {}", every(*hz))).collect();
            wanted.push("The difference is hard to feel. The rate shown is read back from the mouse.".into());
            assert_eq!(names, wanted);
            for (n, one) in told.iter().enumerate() {
                assert!(one.place.left >= 20 && one.place.right <= 775, "{} at {:?}", one.name, one.place);
                for other in &told[n + 1..] {
                    let (a, b) = (one.place, other.place);
                    // Joined ones share an edge.
                    let beside = a.right <= b.left + 1 || b.right <= a.left + 1;
                    assert!(beside || a.bottom <= b.top || b.bottom <= a.top, "{} lies on {}", one.name, other.name);
                }
            }
        }
        let grey = laid_out(&seven, Some(words::ONLY_RECEIVER));
        let choices: Vec<&Node> = grey.iter().filter(|n| n.role == Role::Choice).collect();
        assert_eq!(choices.len(), 7);
        assert!(choices.iter().all(|n| !n.enabled && n.help.as_deref() == Some(words::ONLY_RECEIVER)));
    }

    #[test]
    fn the_time_between_two_reports_is_told_in_parts_of_a_millisecond_too() {
        let rates = [125, 500, 1000, 2000, 4000, 8000];
        assert_eq!(rates.map(every), ["8", "2", "1", "0.5", "0.25", "0.125"].map(|ms| format!("every {ms} ms")));
    }
}
