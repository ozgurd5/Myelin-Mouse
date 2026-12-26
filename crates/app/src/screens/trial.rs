//! A page for the tests of the frame, in the place of Overview: it stays as it is while the screens change. Only in
//! builds made for tests.

use std::rc::Rc;

use myelin_core::features::sensitivity::STAGES;
use myelin_core::value::Dpi;
use myelin_core::Value;
use myelin_host::{Event, Worker};

use crate::controls::drawing::Drawing;
use crate::controls::node::{Action, Id, Tone, What};
use crate::controls::range::Range;
use crate::controls::ui::Ui;
use crate::frame::{Feature, Later, Question, Screen, ScreenId};
use crate::model::notices::About;
use crate::model::{words, Model};

const ASK: Id = Id("ask", 0);
const DPI: Id = Id("dpi", 0);

fn range(at: f64) -> Range {
    Range::growing((100.0, 18000.0), 50.0, at, |dpi| format!("{dpi} DPI"))
}

/// Asks the mouse for another sensitivity in the active stage.
fn change_dpi(model: &mut Model, worker: &Worker, to: f64) {
    let Some(mut stages) = model.stages().cloned() else { return };
    let active = usize::from(stages.active).wrapping_sub(1);
    let Some(stage) = stages.stages.get_mut(active) else { return };
    *stage = Dpi { x: to as u16, y: to as u16 };
    model.write(worker, STAGES, Value::Stages(stages));
}

/// The drawing of the mouse, a slider with its box, and a button that asks.
#[derive(Default)]
pub struct Trial {
    drawing: Option<Rc<Drawing>>,
}

impl Screen for Trial {
    fn id(&self) -> ScreenId {
        ScreenId::Overview
    }

    fn layout(&mut self, model: &Model, ui: &mut Ui) {
        ui.sentence("The mouse at a glance.");
        ui.heading("Overview");
        if let Some(mouse) = model.mouse() {
            // Read once, when it is first shown.
            if self.drawing.is_none() {
                self.drawing = mouse.drawing.as_deref().and_then(Drawing::read);
            }
            if let Some(drawing) = &self.drawing {
                ui.drawing(words::short_name(mouse), drawing);
            }
            ui.gap(12);
        }
        let dpi = model.stages().and_then(|stages| stages.active_dpi()).map(|dpi| dpi.x);
        let usable = model.is_usable(STAGES);
        let (at, words) = (f64::from(dpi.unwrap_or(100)), dpi.map(|dpi| dpi.to_string()).unwrap_or_default());
        ui.line(28, |line| {
            line.slider(DPI, "Sensitivity", range(at), Some(|dpi| dpi.to_string())).usable(usable);
        });
        ui.gap(8);
        ui.line(28, |line| {
            line.number(DPI, "Sensitivity in DPI", words, 90).usable(usable);
        });
        ui.gap(8);
        ui.button(ASK, "Remap Scroll up").usable(usable);
        ui.gap(8);
        ui.words("Every change is written to the mouse at once.", Tone::Muted);
    }

    fn action(&mut self, action: Action, model: &mut Model, worker: &Worker, later: &mut Later) {
        match action {
            Action { id: DPI, what: What::Slid(to) } => change_dpi(model, worker, to),
            Action { id: DPI, what: What::Typed(text) } => {
                if let Ok(to) = text.trim().parse::<f64>() {
                    change_dpi(model, worker, range(0.0).nearest(to));
                }
            }
            Action { id: ASK, what: What::Answered(Some(0)) } => model.say("Answered with the first button".into()),
            Action { id: ASK, what: What::Answered(_) } => model.say("Answered with Cancel".into()),
            Action { id: ASK, .. } => later.ask(Question {
                id: ASK,
                title: "Remap Scroll up?".into(),
                text: "Scroll up will press Enter instead of scrolling up.".into(),
                buttons: vec!["Remap Scroll up".into()],
            }),
            _ => {}
        }
    }

    fn event(&mut self, _: &Event, _: &Model) {}

    fn control(&mut self, about: &About) -> Option<Id> {
        (about.setting == STAGES).then_some(DPI)
    }

    fn features(&self) -> &'static [Feature] {
        &[
            Feature { name: "Drawing", commands: &[], text: "Shows the mouse as it is now." },
            Feature {
                name: "Sensitivity",
                commands: &[],
                text: "Changes how far the pointer goes when the mouse moves. The change is written to the mouse at \
                       once, and can be undone.",
            },
        ]
    }
}

/// The button of the page that asks, for the tests.
pub const QUESTION: Action = Action { id: ASK, what: What::Pressed };
