//! Lighting: the effect of the mouse's first light, its color and speed, and how bright it is. What the light is called
//! comes from the mouse's file.

use myelin_core::value::{Effect, Rgb};
use myelin_core::Value;
use myelin_host::{Event, Worker};

use super::power;
use crate::controls::node::{Action, Id, Tone, What};
use crate::controls::range::Range;
use crate::controls::ui::{Line, Ui, Wide};
use crate::frame::{Feature, Later, Screen, ScreenId};
use crate::model::lighting::{color_of, hue, typed_color, with_hue, Kind, PRESETS, SPEEDS};
use crate::model::notices::About;
use crate::model::{words, Model};

const EFFECT: &str = "effect";
const COLOR: &str = "color";
const SPEED: &str = "speed";
const HEX: Id = Id("hex", 0);
const HUE: Id = Id("hue", 0);
const BRIGHTNESS: Id = Id("brightness", 0);

const SPEED_MEANS: &str = "The light lights up when a button is pressed, then fades. Speed sets how fast it fades.";

#[derive(Default)]
pub struct Lighting {
    /// The controls that the page has for the effect, each at what is chosen in it.
    stops: Vec<Id>,
    /// The one that changed the effect last.
    used: Option<&'static str>,
}

/// The wheel as it shines, from the top. It is dark for an effect of other software, whose colors are not known.
pub(super) fn colors(effect: Option<&Effect>, brightness: Option<&Value>) -> Vec<u32> {
    if brightness == Some(&Value::Level(0)) {
        return Vec::new();
    }
    match effect {
        Some(Effect::Spectrum | Effect::Wave) => vec![0xFF3344, 0xFFDD00, 0x33DD66, 0x3399FF, 0xAA55FF],
        Some(effect) => color_of(effect).map(number).into_iter().collect(),
        None => Vec::new(),
    }
}

/// The effect of this light in words, for whoever does not see it drawn.
pub(super) fn told(model: &Model, light: &str, effect: Option<&Effect>) -> String {
    let effect = effect.map_or_else(|| words::UNKNOWN.into(), words::effect);
    format!("{}: {effect}", model.words().name(light))
}

/// What the effect of this light means.
pub(super) fn means(model: &Model, light: &str) -> String {
    let light = model.words().inside(light);
    format!("What {light} does. The mouse keeps it, so it goes on when Myelin Mouse is closed.")
}

/// "The wheel light."
fn sentence(inside: &str) -> String {
    let mut letters = inside.chars();
    letters.next().map(|first| format!("{}{}.", first.to_uppercase(), letters.as_str())).unwrap_or_default()
}

fn number(Rgb { r, g, b }: Rgb) -> u32 {
    u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
}

impl Lighting {
    fn effect(&mut self, model: &Model, ui: &mut Ui) {
        let Some(light) = model.light() else { return };
        let (setting, held) = (&light.effect, model.effect());
        let brightness = light.brightness.as_deref().and_then(|setting| model.shown(setting));
        let chosen = held.and_then(Kind::of).and_then(|kind| light.kinds.iter().position(|one| *one == kind));
        self.stops = vec![Id(EFFECT, chosen.unwrap_or(0) as u16)];
        ui.head("Effect", |line| {
            line.gap(4);
            line.help("Effect", &means(model, setting));
            line.gap(12);
            line.writing(model.writing(setting).is_some());
        });
        let names: Vec<&str> = light.kinds.iter().map(|kind| kind.name()).collect();
        let unknown = held.is_none().then_some(words::UNKNOWN);
        let wheel = |line: &mut Line| line.wheel(&told(model, setting, held), &colors(held, brightness));
        /// One of the joined buttons, the wheel, and what is free before it.
        const EACH: i32 = 90;
        const WHEEL: i32 = 26;
        const GAP: i32 = 14;
        let said = unknown.map_or(0, |unknown| GAP + ui.wide(unknown));
        if ui.width() >= EACH * names.len() as i32 + GAP + WHEEL + said {
            let lines: Vec<_> = names.iter().map(|name| [(*name, Tone::Text)]).collect();
            let lines: Vec<_> = lines.iter().map(<[_; 1]>::as_slice).collect();
            ui.line(44, |line| {
                line.choices(EFFECT, "Effect", &lines, chosen, EACH).usable(model.is_usable(setting));
                line.gap(GAP);
                wheel(line);
                if let Some(unknown) = unknown {
                    line.gap(GAP);
                    line.words(unknown, Tone::Muted);
                }
            });
        } else {
            // Too many for one row: radio buttons, as for the report rates of a fast mouse.
            ui.columns(&[Wide::Part(1), Wide::Units(WHEEL)], GAP, |n, ui| {
                if n == 0 {
                    ui.radios(EFFECT, "Effect", &names, chosen, 3).usable(model.is_usable(setting));
                } else {
                    ui.line(44, wheel);
                }
            });
            if let Some(unknown) = unknown {
                ui.words(unknown, Tone::Muted);
            }
        }
        if !model.reaches(setting) {
            ui.gap(8);
            return ui.words(words::ONLY_RECEIVER, Tone::Muted);
        }
        let Some(held) = held else { return };
        if chosen.is_none() {
            ui.gap(8);
            ui.caution(words::KEPT_AS_IT_IS);
        }
        if let Some(color) = color_of(held) {
            self.color(color, model.is_usable(setting), ui);
        }
        if let &Effect::Reactive { speed, .. } = held {
            self.speed(speed, model.is_usable(setting), ui);
        }
    }

    fn color(&mut self, color: Rgb, usable: bool, ui: &mut Ui) {
        let chosen = PRESETS.iter().position(|(preset, _)| *preset == color);
        self.stops.extend([Id(COLOR, chosen.unwrap_or(0) as u16), HEX, HUE]);
        ui.heading("Color");
        // Whoever cannot tell them apart finds the names by pointing at them.
        let named = ui.meant(COLOR).map(usize::from).or(chosen).and_then(|at| PRESETS.get(at));
        ui.line(36, |line| {
            let presets = PRESETS.map(|(preset, name)| (name, number(preset)));
            line.swatches(COLOR, "Color", &presets, chosen).usable(usable);
            line.gap(8);
            line.words(named.map_or("", |(_, name)| name), Tone::Muted);
        });
        ui.gap(6);
        ui.line(28, |line| {
            line.field(HEX, "Color value", words::hex(color), 88).usable(usable);
            line.gap(16);
            line.end(|line| line.gap(5)); // the knob does not stand out over the edge
            let range = Range::even((0.0, 359.0), 1.0, f64::from(hue(color)), |hue| format!("{hue} degrees"));
            line.hue(HUE, "Hue", range).usable(usable);
        });
    }

    fn speed(&mut self, speed: u8, usable: bool, ui: &mut Ui) {
        let chosen = SPEEDS.iter().position(|one| *one == speed);
        self.stops.push(Id(SPEED, chosen.unwrap_or(0) as u16));
        ui.head("Speed", |line| {
            line.gap(4);
            line.help("Speed", SPEED_MEANS);
        });
        let names = SPEEDS.map(|speed| speed.to_string());
        let names: Vec<_> = names.iter().map(|name| [(name.as_str(), Tone::Text)]).collect();
        let names: Vec<_> = names.iter().map(<[_; 1]>::as_slice).collect();
        ui.line(32, |line| {
            line.choices(SPEED, "Speed", &names, chosen, 56).usable(usable);
        });
    }
}

impl Screen for Lighting {
    fn id(&self) -> ScreenId {
        ScreenId::Lighting
    }

    fn layout(&mut self, model: &Model, ui: &mut Ui) {
        self.stops.clear();
        let Some(light) = model.light() else { return };
        let inside = model.words().inside(&light.effect);
        ui.sentence(&sentence(&inside));
        self.effect(model, ui);
        if let Some(setting) = light.brightness {
            ui.gap(16);
            let means = format!("How bright {inside} is. 0% is off.");
            power::percent(model, ui, &setting, (BRIGHTNESS, "Brightness", &means));
        }
    }

    fn action(&mut self, action: Action, model: &mut Model, worker: &Worker, _: &mut Later) {
        let Some(light) = model.light() else { return };
        let Action { id, what } = action;
        if id == BRIGHTNESS {
            if let Some(setting) = light.brightness {
                power::set(model, worker, &setting, &what);
            }
            return;
        }
        self.used = Some(id.0);
        let at = usize::from(id.1);
        match (id, what) {
            (Id(EFFECT, _), What::Pressed) => {
                if let Some(&kind) = light.kinds.get(at) {
                    model.choose_effect(worker, kind);
                }
            }
            (Id(COLOR, _), What::Pressed) => {
                if let Some(&(color, _)) = PRESETS.get(at) {
                    model.choose_color(worker, color);
                }
            }
            (HEX, What::Typed(text)) => {
                if let Some(color) = typed_color(&text) {
                    model.choose_color(worker, color);
                }
            }
            (HUE, What::Slid(to)) => {
                if let Some(color) = model.effect().and_then(color_of) {
                    model.choose_color(worker, with_hue(color, to as u16));
                }
            }
            (Id(SPEED, _), What::Pressed) => {
                if let Some(&speed) = SPEEDS.get(at) {
                    model.choose_speed(worker, speed);
                }
            }
            _ => {}
        }
    }

    fn event(&mut self, _: &Event, _: &Model) {}

    fn control(&mut self, about: &About) -> Option<Id> {
        if about.setting.ends_with(".brightness") {
            return Some(BRIGHTNESS);
        }
        // The one that was used may be gone with the effect it belonged to.
        let used = self.stops.iter().find(|id| Some(id.0) == self.used);
        used.or(self.stops.first()).copied().filter(|_| about.setting.starts_with("lighting."))
    }

    fn features(&self) -> &'static [Feature] {
        &[
            Feature { name: "Effect", commands: &[], text: "Off, static, breathing, spectrum, wave or reactive." },
            Feature {
                name: "Color",
                commands: &[],
                text: "Ten colors, any other by its hex value, and a slider for the hue.",
            },
            Feature { name: "Speed", commands: &[], text: "How fast the reactive light fades." },
            Feature { name: "Brightness", commands: &[], text: "From 0% to 100%." },
        ]
    }
}

#[cfg(all(test, feature = "recorded"))]
mod tests {
    use myelin_core::feature::{Name, SettingKind};

    use super::super::overview::Overview;
    use super::power::tests::{model, page, snapshot, times, whole};
    use super::*;

    #[test]
    fn a_light_is_called_what_the_mouse_calls_it() {
        const LIGHT: &str = "lighting.logo.effect";
        let kind = SettingKind::Effect { zone: "logo".into(), effects: vec!["off".into(), "spectrum".into()] };
        let level = ("lighting.logo.brightness", SettingKind::Level { min: 0 }, Value::Level(255));
        let mut known = snapshot(vec![(LIGHT, kind, Value::Effect(Effect::Spectrum)), level], &[]);
        for spec in known.mouse.iter_mut().flat_map(|mouse| &mut mouse.settings).filter(|spec| spec.id == LIGHT) {
            spec.name = Name::new("Logo light", "the logo light");
        }
        let model = model(known);
        const MEANS: &str = "What the logo light does. The mouse keeps it, so it goes on when Myelin Mouse is closed.";
        const BRIGHT: &str = "How bright the logo light is. 0% is off.";

        let lighting = whole(|ui| Lighting::default().layout(&model, ui));
        assert_eq!(lighting.sentence, "The logo light.");
        let overview = whole(|ui| Overview::default().layout(&model, ui));
        for (page, means) in [(lighting, &[MEANS, BRIGHT][..]), (overview, &[MEANS])] {
            assert_eq!(times(&page.nodes, "Logo light: Spectrum"), 1);
            let explained: Vec<_> = page.nodes.iter().filter_map(|node| node.help.as_deref()).collect();
            assert!(means.iter().all(|text| explained.contains(text)), "{explained:?}");
        }
    }

    #[test]
    fn a_light_that_is_not_reached_is_grey_and_says_why() {
        const LIGHT: &str = "lighting.wheel.effect";
        let kind = SettingKind::Effect { zone: "wheel".into(), effects: vec!["off".into(), "static".into()] };
        let color = Rgb { r: 0x44, g: 0xD6, b: 0x2C };
        for (far, says) in [(&[][..], 0), (&[LIGHT], 1)] {
            let held = Value::Effect(Effect::Static { colour: color });
            let model = model(snapshot(vec![(LIGHT, kind.clone(), held)], far));
            let page = page(|ui| Lighting::default().layout(&model, ui));
            assert_eq!((times(&page, words::ONLY_RECEIVER), times(&page, "Color value")), (says, 1 - says));
            let choices: Vec<_> = page.iter().filter(|node| node.id.0 == EFFECT && node.name != "Effect").collect();
            assert!(choices.len() == 2 && choices.iter().all(|node| node.enabled == far.is_empty()));
        }
    }
}
