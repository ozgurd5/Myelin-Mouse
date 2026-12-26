//! The light: the effects, their colors as they are typed and as a hue, and what a choice writes. The mouse holds one
//! effect; the worker remembers the colors and the speed of the others, and the last one that was not off.

use myelin_core::feature::SettingKind;
use myelin_core::value::{Effect, Rgb};
use myelin_core::Value;
use myelin_host::Worker;

use super::Model;

/// The effects a person can choose, in the order they stand. The mouse can hold another one, set by other software.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Off,
    Static,
    Breathing,
    Spectrum,
    Wave,
    Reactive,
}

impl Kind {
    const ALL: [Self; 6] = [Self::Off, Self::Static, Self::Breathing, Self::Spectrum, Self::Wave, Self::Reactive];

    /// Of an effect; `None` for one set by other software that this program does not offer.
    pub const fn of(effect: &Effect) -> Option<Self> {
        Some(match effect {
            Effect::Off => Self::Off,
            Effect::Static { .. } => Self::Static,
            Effect::Breathing { .. } => Self::Breathing,
            Effect::Spectrum => Self::Spectrum,
            Effect::Wave => Self::Wave,
            Effect::Reactive { .. } => Self::Reactive,
            Effect::Unknown { .. } => return None,
        })
    }

    /// As a mouse's file and the worker's memory call it.
    const fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Static => "static",
            Self::Breathing => "breathing",
            Self::Spectrum => "spectrum",
            Self::Wave => "wave",
            Self::Reactive => "reactive",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Static => "Static",
            Self::Breathing => "Breathing",
            Self::Spectrum => "Spectrum",
            Self::Wave => "Wave",
            Self::Reactive => "Reactive",
        }
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

/// The color of an effect chosen before any color was used with it.
const GREEN: Rgb = rgb(0x44, 0xD6, 0x2C);

pub const PRESETS: [(Rgb, &str); 10] = [
    (GREEN, "Green"),
    (rgb(0xFF, 0xFF, 0xFF), "White"),
    (rgb(0xFF, 0x3B, 0x30), "Red"),
    (rgb(0xFF, 0x95, 0x00), "Orange"),
    (rgb(0xFF, 0xD6, 0x0A), "Yellow"),
    (rgb(0x2D, 0xD4, 0xBF), "Teal"),
    (rgb(0x0A, 0x84, 0xFF), "Blue"),
    (rgb(0x5E, 0x5C, 0xE6), "Indigo"),
    (rgb(0xBF, 0x5A, 0xF2), "Purple"),
    (rgb(0xFF, 0x2D, 0x92), "Pink"),
];

pub const SPEEDS: [u8; 4] = [1, 2, 3, 4];
/// Before one was chosen: it fades neither at once nor slowly.
const SPEED: u8 = 3;

/// The settings of a mouse's light. A mouse with several has the first one here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Light {
    pub effect: String,
    /// `None` for a light that cannot be dimmed.
    pub brightness: Option<String>,
    pub kinds: Vec<Kind>,
}

impl Model {
    pub fn light(&self) -> Option<Light> {
        let (effect, zone, offered) = self.specs.iter().find_map(|spec| match &spec.kind {
            SettingKind::Effect { zone, effects } => Some((spec.id.clone(), zone, effects)),
            _ => None,
        })?;
        let brightness = format!("lighting.{zone}.brightness");
        Some(Light {
            effect,
            brightness: self.specs.iter().any(|spec| spec.id == brightness).then_some(brightness),
            kinds: Kind::ALL.into_iter().filter(|kind| offered.iter().any(|id| id == kind.id())).collect(),
        })
    }

    /// The effect as a control shows it: the one being written, else the one the mouse holds.
    pub fn effect(&self) -> Option<&Effect> {
        match self.shown(&self.light()?.effect) {
            Some(Value::Effect(effect)) => Some(effect),
            _ => None,
        }
    }

    /// Writes an effect with the color last used with it, else the color on the screen, else green. The one that is
    /// chosen already stays as it is.
    pub fn choose_effect(&mut self, worker: &Worker, kind: Kind) {
        let shown = self.effect();
        if shown.and_then(Kind::of) == Some(kind) {
            return;
        }
        let memory = self.light().and_then(|light| self.snapshot.lighting.get(&light.effect));
        let used = memory.and_then(|memory| memory.colours.get(kind.id()).copied());
        let colour = used.or_else(|| shown.and_then(color_of)).unwrap_or(GREEN);
        let effect = match kind {
            Kind::Off => Effect::Off,
            Kind::Static => Effect::Static { colour },
            Kind::Breathing => Effect::Breathing { colour },
            Kind::Spectrum => Effect::Spectrum,
            Kind::Wave => Effect::Wave,
            Kind::Reactive => {
                Effect::Reactive { colour, speed: memory.and_then(|memory| memory.speed).unwrap_or(SPEED) }
            }
        };
        self.write_effect(worker, effect);
    }

    /// Gives the effect another color. One without a color stays as it is.
    pub fn choose_color(&mut self, worker: &Worker, color: Rgb) {
        let Some(mut effect) = self.effect().cloned() else { return };
        if let Effect::Static { colour } | Effect::Breathing { colour } | Effect::Reactive { colour, .. } = &mut effect
        {
            *colour = color;
            self.write_effect(worker, effect);
        }
    }

    /// Gives the reactive effect another speed.
    pub fn choose_speed(&mut self, worker: &Worker, speed: u8) {
        if let Some(&Effect::Reactive { colour, .. }) = self.effect() {
            self.write_effect(worker, Effect::Reactive { colour, speed });
        }
    }

    /// What Overview's button does: off, or while it is off, the last effect that was not. `None` when no such effect
    /// was ever seen, or the mouse's is not known.
    pub fn light_switch(&self) -> Option<Effect> {
        if *self.effect()? != Effect::Off {
            return Some(Effect::Off);
        }
        self.snapshot.lighting.get(&self.light()?.effect)?.lit.clone()
    }

    pub fn switch_light(&mut self, worker: &Worker) {
        if let Some(effect) = self.light_switch() {
            self.write_effect(worker, effect);
        }
    }

    fn write_effect(&mut self, worker: &Worker, effect: Effect) {
        if let Some(light) = self.light() {
            self.write(worker, &light.effect, Value::Effect(effect));
        }
    }
}

pub const fn color_of(effect: &Effect) -> Option<Rgb> {
    match effect {
        Effect::Static { colour } | Effect::Breathing { colour } | Effect::Reactive { colour, .. } => Some(*colour),
        _ => None,
    }
}

/// A color as people type it: `#44D62C`, `44d62c`, or `#4d2` with one digit for two.
pub fn typed_color(text: &str) -> Option<Rgb> {
    let text = text.trim();
    let digits = text.strip_prefix('#').unwrap_or(text);
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(digits, 16).ok()?;
    let part = |shift: u32, bits: u32| (n >> shift & ((1 << bits) - 1)) as u8;
    match digits.len() {
        3 => Some(rgb(part(8, 4) * 0x11, part(4, 4) * 0x11, part(0, 4) * 0x11)),
        6 => Some(rgb(part(16, 8), part(8, 8), part(0, 8))),
        _ => None,
    }
}

/// Hue 0 to 360, saturation and brightness 0 to 1.
fn hsv(Rgb { r, g, b }: Rgb) -> (f32, f32, f32) {
    let (r, g, b) = (f32::from(r), f32::from(g), f32::from(b));
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let apart = most - least;
    if apart == 0.0 {
        return (0.0, 0.0, most / 255.0);
    }
    let sixth = if most == r {
        ((g - b) / apart).rem_euclid(6.0)
    } else if most == g {
        (b - r) / apart + 2.0
    } else {
        (r - g) / apart + 4.0
    };
    (sixth * 60.0, apart / most, most / 255.0)
}

fn of_hsv(hue: f32, saturation: f32, brightness: f32) -> Rgb {
    let part = |n: f32| {
        let k = (n + hue / 60.0).rem_euclid(6.0);
        let less = k.min(4.0 - k).clamp(0.0, 1.0);
        (255.0 * brightness * (1.0 - saturation * less)).round() as u8
    };
    rgb(part(5.0), part(3.0), part(1.0))
}

/// The place of a color on the hue slider, 0 to 359.
pub fn hue(color: Rgb) -> u16 {
    (hsv(color).0.round() as u16) % 360
}

/// Below this, a gray or a dark color has no hue that could be seen.
const FAINT: f32 = 0.2;

/// The color at a place of the hue slider, as saturated and as bright as before; a gray gets full saturation, and a
/// very dark one full brightness. At its own place a color stays exactly what it is: a hue in whole degrees would move
/// it a little.
pub fn with_hue(color: Rgb, to: u16) -> Rgb {
    let (_, saturation, brightness) = hsv(color);
    if saturation >= FAINT && brightness >= FAINT && hue(color) == to {
        return color;
    }
    let or_full = |part: f32| if part < FAINT { 1.0 } else { part };
    of_hsv(f32::from(to), or_full(saturation), or_full(brightness))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = rgb(0xFF, 0x3B, 0x30);

    #[test]
    fn a_color_is_read_as_people_type_it() {
        for text in ["#44D62C", "44d62c", " #44d62C "] {
            assert_eq!(typed_color(text), Some(GREEN), "{text}");
        }
        assert_eq!(typed_color("#4d2"), Some(rgb(0x44, 0xDD, 0x22)));
        for text in ["", "#", "#44D62", "#44D62C0", "green", "+4D62C", "##44D62C", "4 4d62c"] {
            assert_eq!(typed_color(text), None, "{text}");
        }
    }

    #[test]
    fn a_color_has_a_hue_and_comes_back_from_it() {
        for (color, _) in PRESETS {
            let (h, s, v) = hsv(color);
            assert_eq!(of_hsv(h, s, v), color);
        }
        let all = [(0, (255, 0, 0)), (60, (255, 255, 0)), (120, (0, 255, 0)), (180, (0, 255, 255)), (240, (0, 0, 255))];
        for (at, (r, g, b)) in all {
            assert_eq!((hue(rgb(r, g, b)), of_hsv(at.into(), 1.0, 1.0)), (at, rgb(r, g, b)));
        }
        assert_eq!((hue(RED), hue(rgb(255, 0, 1))), (3, 0), "the last half degree is the first again");
        assert_eq!(hue(rgb(0xFF, 0x2D, 0x92)), 331, "between blue and red");
    }

    #[test]
    fn the_hue_slider_keeps_what_the_color_is_besides_its_hue() {
        let blue = with_hue(GREEN, 200);
        let ((_, s, v), (_, s2, v2)) = (hsv(GREEN), hsv(blue));
        assert_eq!(hue(blue), 200);
        assert!((s - s2).abs() < 0.01 && (v - v2).abs() < 0.01);
        for (color, _) in PRESETS.into_iter().filter(|(color, _)| *color != rgb(255, 255, 255)) {
            assert_eq!(with_hue(color, hue(color)), color, "let go where it was");
        }
        let red = |strength| rgb(strength, 0, 0);
        let faint = [rgb(255, 255, 255), rgb(0, 0, 0), rgb(20, 0, 0), rgb(90, 88, 88)];
        assert_eq!(faint.map(|color| with_hue(color, 0)), [red(255), red(255), red(255), red(90)]);
    }
}
