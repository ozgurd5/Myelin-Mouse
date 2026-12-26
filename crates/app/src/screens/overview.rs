//! Overview: the mouse as it is now, with the two changes people make most, the stage and the light.

use std::rc::Rc;

use myelin_core::features::power::{BATTERY, SLEEP};
use myelin_core::features::report_rate;
use myelin_core::features::sensitivity::STAGES;
use myelin_core::value::{Dpi, Effect};
use myelin_host::{Event, Worker};

use super::lighting;
use crate::controls::drawing::Drawing;
use crate::controls::node::{Action, Id, Tone, What};
use crate::controls::ui::{Line, Ui, Wide};
use crate::frame::{Feature, Later, Screen, ScreenId};
use crate::model::notices::About;
use crate::model::stages::differ;
use crate::model::{words, Model};

const STAGE: &str = "stage";
const LIGHT: Id = Id("light", 0);
/// To another screen; the number is that of the screen.
const TO: &str = "to";
const AGAIN: Id = Id("failure.again", 0);
const USE_STAGE: Id = Id("off_stage.use", 0);
const ADD_STAGE: Id = Id("off_stage.add", 0);
const OTHERS: Id = Id("others.buttons", 0);

const SENSITIVITY_MEANS: &str = "Up to five saved sensitivities. One is active at a time. Choosing one here makes it \
                                 active on the mouse at once.";
const NOTHING_RUNS: &str = "Myelin Mouse closes when you close the window. Nothing runs in the background.";
const STAYS: &str = "Myelin Mouse stays in the tray when you close the window.";
const WHERE_TO_CHANGE: &str = "Change this in the menu behind the three dots.";

#[derive(Default)]
pub struct Overview {
    /// The drawing of the mouse with this name, read once.
    drawing: Option<(String, Option<Rc<Drawing>>)>,
    /// The active stage.
    active: u8,
}

/// The link at the right end of a heading.
fn to(line: &mut Line, screen: ScreenId) {
    line.end(|line| {
        line.link(Id(TO, screen as u16), screen.name());
    });
}

fn notices(model: &Model, ui: &mut Ui) {
    // While the message about it stands, it would say the same twice.
    let failed = model.last_failure().filter(|failed| model.notices().iter().all(|notice| notice.text != failed.text));
    if let Some(failed) = failed {
        let again = [(AGAIN, "Try again")];
        ui.notice(Id("failure", 0), &failed.text, if failed.again { &again } else { &[] });
    }
    if let Some(off) = model.off_stage() {
        let back = format!("Use stage {}", off.stage);
        let both = [(USE_STAGE, back.as_str()), (ADD_STAGE, "Add it as a stage")];
        ui.notice(Id("off_stage", 0), &off.text, if off.can_add { &both } else { &both[..1] });
    }
    if let Some(controls) = model.set_by_others() {
        let text = format!("{}: {controls}. Myelin Mouse leaves it as it is.", words::SET_BY_OTHERS);
        ui.notice(Id("others", 0), &text, &[(OTHERS, ScreenId::Buttons.name())]);
    }
}

fn buttons(model: &Model, ui: &mut Ui) {
    if model.buttons().next().is_none() {
        return;
    }
    ui.head("Buttons", |line| to(line, ScreenId::Buttons));
    let (mut changed, mut unread) = (false, false);
    for button in model.buttons() {
        match model.action(button.setting) {
            Some(action) if model.is_changed(&button) => {
                changed = true;
                ui.fact(164, &model.words().name(button.setting), &model.words().action(action));
            }
            Some(_) => {}
            None => unread = true,
        }
    }
    if unread {
        ui.words(words::UNKNOWN, Tone::Muted);
    } else if !changed {
        ui.words("Every control does its usual job.", Tone::Muted);
    }
}

/// What a button of a stage says: its number, and its DPI in one line or two.
fn stage(n: usize, Dpi { x, y }: Dpi) -> Vec<(String, Tone)> {
    let mut lines = vec![((n + 1).to_string(), Tone::Muted), (x.to_string(), Tone::Text)];
    if x != y {
        lines.push((format!("× {y}"), Tone::Text));
    }
    lines
}

fn light(model: &Model, ui: &mut Ui) {
    let Some(light) = model.light() else { return };
    ui.head("Lighting", |line| {
        line.gap(4);
        line.help("Lighting", &lighting::means(model, &light.effect));
        line.gap(12);
        line.writing(model.writing(&light.effect).is_some());
        to(line, ScreenId::Lighting);
    });
    let held = model.effect();
    let brightness = light.brightness.as_deref().map(|setting| (setting, model.shown(setting)));
    let level = brightness.and_then(|(_, level)| level);
    let button = model.light_switch().map(|next| if next == Effect::Off { "Light off" } else { "Light on" });
    // A narrow column has no room for the button beside the longest effect.
    const WORDS: i32 = 210;
    const BUTTON: i32 = 94;
    let below = button.is_some() && ui.width() < 40 + WORDS + 14 + BUTTON;
    ui.free(if below { 44 + 8 + 28 } else { 44 }, |free| {
        let wide = free.width();
        free.at(0, 0, 26, 44, |line| {
            line.wheel(&lighting::told(model, &light.effect, held), &lighting::colors(held, level))
        });
        let room = if below || button.is_none() { wide - 40 } else { wide - 40 - 14 - BUTTON };
        let effect = held.map_or_else(|| words::UNKNOWN.into(), words::effect);
        free.at(40, if brightness.is_some() { 4 } else { 13 }, room, 18, |line| line.words(&effect, Tone::Text));
        if let Some((setting, level)) = brightness {
            let level = level.map_or_else(|| "unknown".into(), |level| model.words().value(setting, level));
            free.at(40, 22, room, 18, |line| line.words(&format!("Brightness {level}"), Tone::Muted));
        }
        if let Some(label) = button {
            let (left, top) = if below { (40, 52) } else { (40 + room + 14, 8) };
            let put = |line: &mut Line| {
                line.button(LIGHT, label).usable(model.is_usable(&light.effect));
            };
            free.at(left, top, wide - left, 28, |line| if below { put(line) } else { line.end(put) });
        }
    });
}

fn background(model: &Model, ui: &mut Ui) {
    let settings = model.settings();
    let mut says = vec![if settings.tray { STAYS } else { NOTHING_RUNS }.to_owned()];
    if settings.tray && settings.low_battery && model.has_battery() {
        says.push(format!("{} at {}%.", words::LOW_BATTERY, settings.low_battery_at));
    }
    if settings.tray && settings.start_with_windows {
        says.push("Starts with Windows.".into());
    }
    says.push(WHERE_TO_CHANGE.into());
    ui.heading("Background");
    ui.words(&says.join(" "), Tone::Muted);
}

impl Overview {
    fn this_mouse(&mut self, model: &Model, ui: &mut Ui) {
        let Some(mouse) = model.mouse() else { return };
        if self.drawing.as_ref().is_none_or(|(of, _)| *of != mouse.name) {
            self.drawing = Some((mouse.name.clone(), mouse.drawing.as_deref().and_then(Drawing::read)));
        }
        let drawing = self.drawing.as_ref().and_then(|(_, drawing)| drawing.as_ref());
        ui.head("This mouse", |line| to(line, ScreenId::Device));
        let facts = |ui: &mut Ui| {
            const COLUMN: i32 = 104;
            ui.gap(4);
            ui.words(words::short_name(mouse), Tone::Text);
            ui.gap(4);
            ui.fact(COLUMN, "Connection", words::link(mouse));
            if model.kind(BATTERY).is_some() {
                ui.battery_fact(COLUMN, "Battery", model.battery());
            }
            if model.kind(SLEEP).is_some() {
                let after = model.shown(SLEEP).map(|after| model.words().value(SLEEP, after));
                ui.fact(COLUMN, "Sleeps after", after.as_deref().unwrap_or(words::UNKNOWN));
            }
        };
        let Some(drawing) = drawing else { return facts(ui) };
        ui.columns(&[Wide::Units(60), Wide::Part(1)], 14, |n, ui| {
            if n == 0 {
                ui.line(104, |line| line.mouse("The mouse from above", drawing, (60, 104)));
            } else {
                facts(ui);
            }
        });
    }

    fn sensitivity(&mut self, model: &Model, ui: &mut Ui) {
        if model.kind(STAGES).is_none() {
            return;
        }
        ui.head("Sensitivity", |line| {
            line.gap(4);
            line.help("Sensitivity", SENSITIVITY_MEANS);
            to(line, ScreenId::Performance);
        });
        let stages = model.stages();
        self.active = stages.map_or(1, |stages| stages.active);
        let active = stages.and_then(|stages| Some(words::stage(stages.active, stages.active_dpi()?)));
        ui.gap(4);
        ui.line(18, |line| {
            line.words(active.as_deref().unwrap_or(words::UNKNOWN), Tone::Text);
            line.gap(12);
            line.writing(model.writing(STAGES).is_some());
        });
        ui.gap(4);
        if model.kind(report_rate::SETTING).is_some() {
            let rate = model.shown(report_rate::SETTING).map(|rate| model.words().value(report_rate::SETTING, rate));
            let far = !model.reaches(report_rate::SETTING);
            let rate = if far { "only through the receiver" } else { rate.as_deref().unwrap_or("unknown") };
            ui.words(&format!("Report rate {rate}"), Tone::Muted);
        }
        let Some(stages) = stages else { return };
        ui.gap(8);
        let lines: Vec<_> = stages.stages.iter().enumerate().map(|(n, dpi)| stage(n, *dpi)).collect();
        let lines: Vec<Vec<_>> =
            lines.iter().map(|lines| lines.iter().map(|(text, tone)| (text.as_str(), *tone)).collect()).collect();
        let lines: Vec<&[_]> = lines.iter().map(Vec::as_slice).collect();
        let chosen = usize::from(stages.active).checked_sub(1);
        // Room for five, whose edges lie over each other.
        let wide = ((ui.width() + 4) / 5).min(72);
        ui.line(if differ(stages) { 62 } else { 44 }, |line| {
            line.choices(STAGE, "Active stage", &lines, chosen, wide).usable(model.is_usable(STAGES));
        });
    }
}

impl Screen for Overview {
    fn id(&self) -> ScreenId {
        ScreenId::Overview
    }

    fn layout(&mut self, model: &Model, ui: &mut Ui) {
        ui.sentence("Your mouse as it is right now.");
        notices(model, ui);
        /// A narrower column breaks the names of keys in the middle of a word.
        const COLUMN: i32 = 300;
        const BETWEEN: i32 = 28;
        if ui.width() < 2 * COLUMN + BETWEEN {
            // The mouse and what can be changed here first; the longest list last.
            self.this_mouse(model, ui);
            self.sensitivity(model, ui);
            light(model, ui);
            buttons(model, ui);
        } else {
            ui.columns(&[Wide::Part(1), Wide::Part(1)], BETWEEN, |n, ui| {
                if n == 0 {
                    self.this_mouse(model, ui);
                    buttons(model, ui);
                } else {
                    self.sensitivity(model, ui);
                    light(model, ui);
                }
            });
        }
        background(model, ui);
    }

    fn action(&mut self, action: Action, model: &mut Model, worker: &Worker, later: &mut Later) {
        if action.what != What::Pressed {
            return;
        }
        match action.id {
            Id(STAGE, n) => model.choose_stage(worker, n as u8 + 1),
            LIGHT => model.switch_light(worker),
            Id(TO, screen) => {
                if let Some(screen) = ScreenId::ALL.into_iter().find(|id| *id as u16 == screen) {
                    later.go(screen);
                }
            }
            AGAIN => model.try_last_again(worker),
            USE_STAGE => {
                if let Some(off) = model.off_stage() {
                    model.choose_stage(worker, off.stage);
                }
            }
            ADD_STAGE => model.add_off_stage(worker),
            OTHERS => later.go(ScreenId::Buttons),
            _ => {}
        }
    }

    fn event(&mut self, _: &Event, _: &Model) {}

    fn control(&mut self, about: &About) -> Option<Id> {
        let stage = about.stage.unwrap_or(self.active);
        match about.setting.as_str() {
            STAGES => Some(Id(STAGE, u16::from(stage.max(1)) - 1)),
            setting if setting.starts_with("lighting.") && setting.ends_with(".effect") => Some(LIGHT),
            _ => None,
        }
    }

    fn features(&self) -> &'static [Feature] {
        &[
            Feature {
                name: "This mouse",
                commands: &[],
                text: "Its name, how it is connected, its battery, and when it sleeps.",
            },
            Feature { name: "Active stage", commands: &[], text: "Makes a sensitivity stage active with one click." },
            Feature {
                name: "Light on, Light off",
                commands: &[],
                text: "Switches the light off, and back to the effect it had.",
            },
            Feature {
                name: "Changed buttons",
                commands: &[],
                text: "Lists every control that does not do its usual job.",
            },
            Feature {
                name: "Notices",
                commands: &[],
                text: "Says when a change failed, when the sensitivity is not the active stage's, and when other \
                       software set a button.",
            },
        ]
    }
}

#[cfg(all(test, feature = "recorded"))]
mod tests {
    use myelin_core::feature::{Control, SettingKind};
    use myelin_core::value::{Action as Does, Stages};
    use myelin_core::Value;

    use super::super::power::tests::{model, page, snapshot, times};
    use super::*;

    const USUAL: &str = "Every control does its usual job.";

    fn button(id: &str, code: u8) -> SettingKind {
        let (name, inside, place) = (id.into(), id.into(), None);
        let control =
            Control { id: id.into(), code, name, inside, place, locked: false, wheel: None, hypershift: false };
        SettingKind::Action { control, actions: vec!["mouse".into()], media: Vec::new() }
    }

    #[test]
    fn it_says_when_every_control_does_its_usual_job() {
        for (does, says) in [(4, 1), (5, 0)] {
            let does = Value::Action(Does::Mouse { button: does });
            let model = model(snapshot(vec![("buttons.back", button("back", 4), does)], &[]));
            assert_eq!(times(&page(|ui| Overview::default().layout(&model, ui)), USUAL), says);
        }
        let none = model(snapshot(Vec::new(), &[]));
        let page = page(|ui| Overview::default().layout(&none, ui));
        assert_eq!((times(&page, USUAL), times(&page, "Buttons")), (0, 0), "this mouse has none");
    }

    #[test]
    fn a_stage_and_the_light_that_are_not_reached_are_grey() {
        const EFFECT: &str = "lighting.wheel.effect";
        let stages = SettingKind::Stages { min: 100, max: 18000, step: 50, max_stages: 5, separate_axes: true };
        let held = Stages { stages: vec![Dpi { x: 400, y: 400 }, Dpi { x: 800, y: 800 }], active: 1 };
        let light = SettingKind::Effect { zone: "wheel".into(), effects: vec!["off".into(), "wave".into()] };
        let settings = vec![(STAGES, stages, Value::Stages(held)), (EFFECT, light, Value::Effect(Effect::Wave))];
        for far in [&[][..], &[STAGES, EFFECT]] {
            let model = model(snapshot(settings.clone(), far));
            let page = page(|ui| Overview::default().layout(&model, ui));
            let greys = |id| page.iter().find(|node| node.id == id).map(|node| !node.enabled);
            let grey = Some(!far.is_empty());
            assert_eq!([greys(Id(STAGE, 1)), greys(LIGHT)], [grey, grey]);
        }
    }
}
