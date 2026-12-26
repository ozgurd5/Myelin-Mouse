//! A page with every control in every state, for the tests of the controls and for pictures to compare with the design.
//! It writes nothing to the mouse: it says which control told it what, and how often. Only in builds made for tests.

use std::rc::Rc;
use std::time::{Duration, Instant};

use myelin_host::{Event, Worker};

use crate::controls::drawing::Drawing;
use crate::controls::mouse::Label;
use crate::controls::node::{Action, Id, Tone, What};
use crate::controls::range::Range;
use crate::controls::ui::{RangeRow, Ui, Wide};
use crate::frame::{Feature, Later, Question, Row, Screen, ScreenId};
use crate::model::notices::About;
use crate::model::Model;
use crate::screens::trial::QUESTION;

const RATES: [&[(&str, Tone)]; 3] = [
    &[("125 Hz", Tone::Text), ("every 8 ms", Tone::Muted)],
    &[("500 Hz", Tone::Text), ("every 2 ms", Tone::Muted)],
    &[("1000 Hz", Tone::Text), ("every 1 ms", Tone::Muted)],
];
const MEDIA: [&str; 5] = ["Play / pause", "Next track", "Previous track", "Volume up", "Volume down"];
const KINDS: [&str; 4] = ["Mouse button", "Keyboard key or shortcut", "Media and apps", "Nothing"];
const COLORS: [(&str, u32); 4] = [("White", 0xFFFFFF), ("Red", 0xFF0000), ("Green", 0x44D62C), ("Blue", 0x0000FF)];
const SLEEP: &str =
    "How long the mouse waits without being moved before it sleeps. A sleeping mouse saves its battery.";

const SCALE: [f64; 5] = [100.0, 400.0, 1600.0, 6400.0, 18000.0];
/// So long the page says that something was told just now.
const JUST_NOW: Duration = Duration::from_millis(400);

/// Part, name, what it does, how that is said, and whether that is not its usual job.
const CONTROLS: [(&str, &str, &str, Tone, bool); 9] = [
    ("left", "Left button", "Left click", Tone::Text, false),
    ("right", "Right button", "Right click", Tone::Text, false),
    ("wheel_click", "Wheel click", "Middle click", Tone::Text, false),
    ("wheel_up", "Wheel up", "Scroll", Tone::Text, false),
    ("wheel_down", "Wheel down", "Scroll", Tone::Text, false),
    ("top", "Top button", "Set by other software", Tone::Notice, true),
    ("hypershift", "HyperShift button", "HyperShift", Tone::Text, false),
    ("thumb_front", "Thumb button, front", "Ctrl+Shift+Alt+Win+Print Screen", Tone::Text, true),
    ("thumb_back", "Thumb button, back", "Volume down", Tone::Text, true),
];

#[derive(Default)]
pub struct All {
    /// How often it was told something, and what last.
    times: u32,
    told: String,
    told_at: Option<Instant>,
    /// How often it came into sight, and how often it went.
    seen: (u32, u32),
    /// So many rows came on top of the first ones.
    more_rows: u16,
    closed: bool,
    /// What was chosen, by the name of the control.
    chosen: Vec<(&'static str, u16)>,
    dpi: Option<f64>,
    minutes: Option<f64>,
    hue: Option<f64>,
    hex: Option<String>,
    ticked: bool,
    open: bool,
    gone: bool,
    drawing: Option<Rc<Drawing>>,
    /// What was recorded, and what is held.
    key: Option<(u16, u8)>,
    held: u8,
}

impl All {
    fn at(&self, name: &str, first: usize) -> usize {
        self.chosen.iter().find(|(of, _)| *of == name).map_or(first, |(_, at)| usize::from(*at))
    }
}

/// Only what the tests press: the model knows them all.
fn key_name(place: u16) -> String {
    match place {
        0xE037 => "Print Screen".into(),
        0x3B => "F1".into(),
        _ => format!("{place:X}"),
    }
}

fn shortcut(held: u8, key: String) -> String {
    let names = [(0x01, "Ctrl"), (0x02, "Shift"), (0x04, "Alt"), (0x40, "Right Alt"), (0x08, "Win")];
    let held = names.into_iter().filter(|(bit, _)| held & bit != 0).map(|(_, name)| name.to_owned());
    held.chain(Some(key).filter(|key| !key.is_empty())).collect::<Vec<_>>().join("+")
}

fn dpi(at: f64) -> Range {
    Range::growing((100.0, 18000.0), 50.0, at, |dpi| format!("{dpi} DPI"))
}

fn minutes(at: f64) -> Range {
    Range::even((1.0, 15.0), 0.5, at, |minutes| format!("{minutes} min"))
}

impl Screen for All {
    fn id(&self) -> ScreenId {
        ScreenId::Overview
    }

    fn layout(&mut self, model: &Model, ui: &mut Ui) {
        ui.sentence("Every control in every state.");
        if !self.gone {
            ui.notice(
                Id("notice", 0),
                "The sensitivity is 1200 DPI, which is not one of the stages.",
                &[(Id("notice.add", 0), "Add it"), (Id("notice.back", 0), "Back to stage 2")],
            );
        }
        ui.heading("What was told");
        ui.words(&format!("{} times, last: {}", self.times, self.told), Tone::Text);
        ui.words(&format!("Came into sight: {}, gone: {}", self.seen.0, self.seen.1), Tone::Muted);
        let left = self.told_at.and_then(|at| JUST_NOW.checked_sub(at.elapsed()));
        ui.again_after(Duration::from_secs(3600));
        if let Some(left) = left {
            ui.again_after(left);
        }
        ui.words(if left.is_some() { "Told just now" } else { "Told a while ago, or never" }, Tone::Muted);

        ui.head("Buttons", |line| {
            line.help("buttons", "Each does something when it is let go.");
            line.gap(4);
            line.writing(self.ticked);
            line.end(|line| {
                line.link(Id("link", 0), "Lighting");
            });
        });
        ui.line(32, |line| {
            line.button(QUESTION.id, "Press");
            line.gap(8);
            line.button(Id("grey", 0), "Grey").usable(false).helped("Only through the receiver.");
            line.gap(8);
            line.words("Only through the receiver.", Tone::Off);
            line.gap(8);
            line.sign(Id("sign", 0), "Remove", '\u{E74D}');
            line.gap(8);
            line.sign(Id("sign", 1), "Remove another", '\u{E74D}').usable(false);
            line.gap(8);
            line.chevron(Id("open", 0), "Show more", self.open);
            line.gap(8);
            line.drop(Id("drop", 0), "Other keys", 160);
        });
        if self.open {
            ui.words("This is more.", Tone::Muted);
            ui.button(Id("more", 0), "More");
        }

        ui.heading("Choices");
        ui.line(44, |line| {
            line.choices("rate", "Report rate", &RATES, Some(self.at("rate", 2)), 104);
            line.gap(24);
            line.choices("grey.rate", "Grey report rate", &RATES, Some(1), 104).usable(false);
        });
        ui.gap(8);
        ui.line(32, |line| {
            line.choices("low", "Stage", &[&[("1", Tone::Text)], &[("2", Tone::Text)], &[("3", Tone::Text)]], None, 48);
            line.gap(24);
            line.check(Id("tick", 0), "Wake on lift", self.ticked);
            line.gap(16);
            line.check(Id("tick", 1), "Grey and ticked", true).usable(false);
        });
        ui.gap(8);
        ui.columns(&[Wide::Part(1), Wide::Units(216)], 24, |n, ui| {
            if n == 0 {
                ui.radios("media", "Media", &MEDIA, Some(self.at("media", 0)), 2);
                let meant = ui.meant("media").map_or(self.at("media", 0), usize::from);
                ui.words(&format!("About {}", MEDIA[meant.min(MEDIA.len() - 1)]), Tone::Muted);
                ui.radios("grey.media", "Grey media", &MEDIA[..2], Some(1), 2).usable(false);
            } else {
                ui.options("kind", "Kind of action", &KINDS, Some(self.at("kind", 2)));
            }
        });
        ui.gap(8);
        ui.line(36, |line| {
            line.swatches("color", "Color", &COLORS, Some(self.at("color", 2)));
            line.gap(16);
            line.words(COLORS[self.at("color", 2).min(COLORS.len() - 1)].0, Tone::Text);
        });

        ui.heading("Numbers");
        let at = self.dpi.unwrap_or(1600.0);
        ui.free(16, |free| {
            // Beside the slider below it stand a box and a gap.
            let wide = free.width() - 72 - 12;
            for word in SCALE {
                free.scale_word((dpi(at).part(word) * f64::from(wide)) as i32, 0, &word.to_string());
            }
        });
        ui.line(36, |line| {
            line.end(|line| {
                line.gap(12);
                line.number(Id("dpi", 0), "Sensitivity, DPI", at.to_string(), 72);
            });
            line.slider(Id("dpi", 0), "Sensitivity", dpi(at), Some(|dpi| dpi.to_string()));
        });
        for (id, usable) in [(Id("sleep", 0), true), (Id("sleep", 1), false)] {
            ui.range(RangeRow {
                id,
                name: if usable { "Sleep after" } else { "Grey sleep" },
                explained: usable.then_some(SLEEP),
                limits: "1 to 15 minutes",
                range: minutes(self.minutes.filter(|_| usable).unwrap_or(5.0)),
                boxed: |minutes| minutes.to_string(),
                unit: "min",
                writing: usable && self.ticked,
                usable,
            });
        }
        ui.line(36, |line| {
            line.field(Id("hex", 0), "Color value", self.hex.clone().unwrap_or("#44D62C".into()), 88);
            line.gap(16);
            line.end(|line| line.gap(5)); // so that the knob does not stand out over the edge
            let hue = Range::even((0.0, 360.0), 1.0, self.hue.unwrap_or(111.0), |hue| format!("{hue} degrees"));
            line.hue(Id("hue", 0), "Hue", hue);
        });

        ui.heading("On a chosen row");
        ui.group("stage", "Active stage");
        ui.chosen(|ui| {
            ui.free(36, |free| {
                let wide = free.width();
                free.at(3, 0, 90, 36, |line| {
                    line.gap(9);
                    line.radio(Id("stage", 0), "Stage 1", true);
                });
                free.at(192, 4, wide - 192 - 156, 28, |line| {
                    line.slider(Id("on", 0), "On a chosen row", dpi(at), Some(|dpi| dpi.to_string()));
                });
                free.at(wide - 68 - 72, 4, 72, 28, |line| {
                    line.number(Id("on", 0), "On a chosen row, DPI", at.to_string(), 72);
                });
                free.at(wide - 32, 3, 32, 30, |line| {
                    line.sign(Id("sign", 2), "Remove stage 1", '\u{E74D}');
                });
            });
        });

        ui.heading("To read");
        ui.fact(120, "Connection", "USB receiver");
        ui.battery_fact(120, "Battery", model.battery());
        ui.battery_fact(120, "Old battery", None);
        ui.line(48, |line| {
            line.battery(41);
            line.gap(12);
            line.big("41%", Tone::Text);
            line.gap(24);
            line.wheel("The light is green", &[0x44D62C]);
            line.gap(8);
            line.wheel("The light is a wave", &[0xFF0000, 0xFFFF00, 0x00FF00, 0x00FFFF, 0x0000FF]);
            line.gap(8);
            line.wheel("The light is off", &[]);
            line.gap(16);
            line.rest("What stands behind takes the rest of the line, in as many lines as it needs.", Tone::Muted);
        });
        if self.drawing.is_none() {
            self.drawing = model.mouse().and_then(|mouse| Drawing::read(mouse.drawing.as_deref()?));
        }
        if let Some(drawing) = &self.drawing {
            ui.line(120, |line| line.mouse("The mouse", drawing, (80, 120)));
        }
        ui.check(Id("tick", 2), "A check box alone", self.ticked);
        ui.line(18, |line| {
            line.mark('\u{E73E}', Tone::Muted);
            line.gap(8);
            line.words(&format!("{} left", line.width()), Tone::Muted);
        });
        ui.caution("Low battery: the light is dimmed below 5%.");

        ui.heading("A key");
        ui.columns(&[Wide::Units(248), Wide::Units(248)], 16, |n, ui| {
            let text = match (self.held, self.key) {
                (0, None) => None,
                (0, Some((place, held))) => Some(shortcut(held, key_name(place))),
                (held, _) => Some(shortcut(held, String::new())),
            };
            if n == 0 {
                ui.recorder(Id("key", 0), "Key or shortcut", text.as_deref());
            } else {
                ui.recorder(Id("key", 1), "Grey key", Some("Ctrl+C")).usable(false);
            }
        });
        ui.heading("The mouse");
        if let Some(drawing) = &self.drawing {
            let labels = CONTROLS.map(|(part, name, does, tone, changed)| Label {
                part,
                name,
                does,
                tone,
                changed,
                locked: part == "left",
            });
            ui.mouse("control", "Controls of the mouse", drawing, &labels, Some(self.at("control", 5)));
        }

        let name = if self.closed { "Show the exchanges" } else { "Hide the exchanges" };
        ui.head_of(Id("log.open", 0), name, !self.closed, "Exchanges", |line| {
            line.help("exchanges", "What was sent to the mouse, and what it answered.");
            line.end(|line| {
                line.button(Id("copy", 0), "Copy");
                line.gap(4);
                line.button(Id("log.more", 0), "One more");
            });
        });
        if !self.closed {
            let row = |number: u16, time: &str, what: &str, answer: &str, tone: Tone| {
                (number, vec![(time.into(), Tone::Text), (what.into(), Tone::Text), (answer.into(), tone)])
            };
            let mut rows: Vec<_> = (0..self.more_rows)
                .rev()
                .map(|n| row(n + 2, "14:02:13", &format!("read number {n}"), "ok", Tone::Text))
                .collect();
            rows.push(row(0, "14:02:11", "read battery", "ok", Tone::Text));
            rows.push(row(1, "14:02:12", "set stages", "refused", Tone::Notice));
            let chosen = self.chosen.iter().find(|(name, _)| *name == "log").map(|(_, number)| *number);
            let columns = [(80, "Time"), (200, "What"), (120, "Answer")];
            ui.table("log", "Exchanges", &columns, &rows, chosen, |ui| {
                ui.words(&format!("All of number {}", chosen.unwrap_or_default()), Tone::Muted);
                ui.words(&"00 1F ".repeat(40), Tone::Text);
            });
        }

        ui.heading("Side by side");
        ui.columns_with_line(&[Wide::Part(1), Wide::Units(248)], 16, |n, ui| {
            if n == 0 {
                ui.words("At the right stands a list that holds none of these.", Tone::Muted);
            } else {
                let chosen = self.chosen.iter().find(|(name, _)| *name == "none").map(|(_, at)| usize::from(*at));
                ui.options("none", "Another kind of action", &["One kind", "Another kind", "A third kind"], chosen);
            }
        });
    }

    fn action(&mut self, action: Action, _: &mut Model, _: &Worker, later: &mut Later) {
        self.times += 1;
        self.told_at = Some(Instant::now());
        self.told = format!("{}.{} {:?}", action.id.0, action.id.1, action.what);
        match (action.id, action.what) {
            (Id("link", _), _) => later.go(ScreenId::Lighting),
            (id, What::Pressed) if id == QUESTION.id => later.ask(Question {
                id: action.id,
                title: "Do it?".into(),
                text: "Nothing happens.".into(),
                buttons: vec!["Do it".into(), "Do something else".into()],
            }),
            (id @ Id("drop", _), _) => {
                later.menu_at(id, vec![Row::new(Id("key", 1), "Print Screen"), Row::new(Id("key", 2), "Pause")]);
            }
            (Id("tick", _), _) => self.ticked = !self.ticked,
            (Id("open", _), _) => self.open = !self.open,
            (Id("log.open", _), _) => self.closed = !self.closed,
            (Id("log.more", _), _) => self.more_rows += 1,
            (Id("copy", _), _) => later.copy("First line\nSecond line: ğ, 0x1F".into()),
            (Id("notice.add" | "notice.back", _), _) => self.gone = true,
            (Id("dpi" | "on", _), What::Slid(to)) => self.dpi = Some(to),
            (Id("dpi" | "on", _), What::Typed(text)) => {
                self.dpi = text.trim().parse().ok().map(|to| dpi(0.0).nearest(to)).or(self.dpi);
            }
            (Id("sleep", _), What::Slid(to)) => self.minutes = Some(to),
            (Id("sleep", _), What::Typed(text)) => self.minutes = text.trim().parse().ok().or(self.minutes),
            (Id("hue", _), What::Slid(to)) => self.hue = Some(to),
            (Id("key", _), What::Recorded { place, held }) => (self.key, self.held) = (Some((place, held)), 0),
            (Id("key", _), What::Held(held)) => self.held = held,
            (Id("hex", _), What::Typed(text)) => self.hex = Some(text),
            (Id(name, at), What::Pressed) => {
                self.chosen.retain(|(of, _)| *of != name);
                self.chosen.push((name, at));
            }
            _ => {}
        }
    }

    fn event(&mut self, _: &Event, _: &Model) {}

    /// Whatever it is about stands in what the chevron opens.
    fn control(&mut self, _: &About) -> Option<Id> {
        self.open = true;
        Some(Id("more", 0))
    }

    fn seen(&mut self, yes: bool, _: &Model, _: &Worker) {
        *(if yes { &mut self.seen.0 } else { &mut self.seen.1 }) += 1;
    }

    fn features(&self) -> &'static [Feature] {
        &[]
    }
}
