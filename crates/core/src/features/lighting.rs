//! Lighting, per zone: the effect and the brightness.
//!
//! Effect payloads after `[varstore, led]`, with the data size each declares (PROTOCOL.md):
//! off `0x06: 00` · static `0x09: 01 00 00 01 R G B` · breathing `0x09: 02 01 00 01 R G B` · spectrum `0x06: 03` ·
//! wave `0x06: 04 01 28` (the only direction and speed tried) · reactive `0x09: 05 00 speed 01 R G B`. The read gives the
//! same bytes back after `[?, led]`.

use serde::Deserialize;

use crate::command::{Command, VARSTORE};
use crate::error::{Error, Result};
use crate::feature::{
    args_of, config, wrong_value, Feature, FeatureFactory, Name, SettingKind, SettingSpec, WritePlan,
};
use crate::mouse::Header;
use crate::transport::Exchange;
use crate::value::{Effect, Rgb, Value};

pub const BRIGHTNESS_READ: Command = Command::new(0x0F, 0x84, 0x03);
pub const BRIGHTNESS_WRITE: Command = Command::new(0x0F, 0x04, 0x03);
pub const EFFECT_READ: Command = Command::new(0x0F, 0x82, 0x0C);
/// The effect command; its data size depends on the effect.
pub const EFFECT: Command = Command::new(0x0F, 0x02, 0x00);
/// The effect's bytes in a read, after the store and the LED, and the data size that carries them all.
const EFFECT_AT: usize = 2;
const EFFECT_LEN: usize = 10;
const EFFECT_SIZE: u8 = (EFFECT_AT + EFFECT_LEN) as u8;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Zone {
    id: String,
    led: u8,
    /// What its light is called: "Wheel light".
    name: String,
    /// The same in the middle of a sentence: "the wheel light".
    inside: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    #[serde(deserialize_with = "crate::feature::parts")]
    zones: Vec<Zone>,
    effects: Vec<String>,
    brightness: bool,
}

const EFFECTS: &[&str] = &["off", "static", "breathing", "spectrum", "wave", "reactive"];

pub struct Factory;

impl FeatureFactory for Factory {
    fn key(&self) -> &'static str {
        "lighting"
    }

    fn build(&self, table: &toml::Value, _mouse: &Header) -> Result<Box<dyn Feature>> {
        let config: Config = config(table)?;
        if let Some(unknown) = config.effects.iter().find(|e| !EFFECTS.contains(&e.as_str())) {
            return Err(Error::Internal(format!("effect {unknown:?} is not one this build knows")));
        }
        Ok(Box::new(Lighting { config }))
    }
}

pub struct Lighting {
    config: Config,
}

fn effect_setting(zone: &str) -> String {
    format!("lighting.{zone}.effect")
}

fn brightness_setting(zone: &str) -> String {
    format!("lighting.{zone}.brightness")
}

fn effect_name(effect: &Effect) -> &'static str {
    match effect {
        Effect::Off => "off",
        Effect::Static { .. } => "static",
        Effect::Breathing { .. } => "breathing",
        Effect::Spectrum => "spectrum",
        Effect::Wave => "wave",
        Effect::Reactive { .. } => "reactive",
        Effect::Unknown { .. } => "unknown",
    }
}

/// An effect's bytes after `[varstore, led]`, and the data size its write declares.
fn encode(effect: &Effect) -> (u8, Vec<u8>) {
    let coloured = |head: [u8; 4], c: &Rgb| (0x09, [&head[..], &[c.r, c.g, c.b]].concat());
    match effect {
        Effect::Off => (0x06, vec![0x00]),
        Effect::Static { colour } => coloured([0x01, 0x00, 0x00, 0x01], colour),
        Effect::Breathing { colour } => coloured([0x02, 0x01, 0x00, 0x01], colour),
        Effect::Spectrum => (0x06, vec![0x03]),
        Effect::Wave => (0x06, vec![0x04, 0x01, 0x28]),
        Effect::Reactive { colour, speed } => coloured([0x05, 0x00, *speed, 0x01], colour),
        Effect::Unknown { raw } => (EFFECT_SIZE, raw.clone()),
    }
}

/// The effect whose write gives exactly these bytes; one that none does (another direction of the wave, two colours,
/// an effect Myelin Mouse does not offer) stays as its bytes.
fn decode(raw: &[u8]) -> Effect {
    let colour = Rgb { r: raw[4], g: raw[5], b: raw[6] };
    let effect = match raw[0] {
        0x00 => Effect::Off,
        0x01 => Effect::Static { colour },
        0x02 => Effect::Breathing { colour },
        0x03 => Effect::Spectrum,
        0x04 => Effect::Wave,
        0x05 if (1..=4).contains(&raw[2]) => Effect::Reactive { colour, speed: raw[2] },
        _ => return Effect::Unknown { raw: raw.to_vec() },
    };
    let mut written = encode(&effect).1;
    written.resize(raw.len(), 0);
    if written == raw {
        effect
    } else {
        Effect::Unknown { raw: raw.to_vec() }
    }
}

impl Lighting {
    /// The zone a setting belongs to, and whether it is the brightness.
    fn zone(&self, setting: &str) -> Result<(&Zone, bool)> {
        self.config
            .zones
            .iter()
            .find_map(|zone| {
                if setting == effect_setting(&zone.id) {
                    Some((zone, false))
                } else if setting == brightness_setting(&zone.id) && self.config.brightness {
                    Some((zone, true))
                } else {
                    None
                }
            })
            .ok_or_else(|| Error::Internal(format!("lighting has no setting {setting}")))
    }
}

impl Feature for Lighting {
    fn name(&self) -> &'static str {
        "lighting"
    }

    fn settings(&self) -> Vec<SettingSpec> {
        let mut settings = Vec::new();
        for zone in &self.config.zones {
            settings.push(SettingSpec {
                id: effect_setting(&zone.id),
                name: Name::new(&zone.name, &zone.inside),
                kind: SettingKind::Effect { zone: zone.id.clone(), effects: self.config.effects.clone() },
                readable: true,
                writable: true,
                restorable: true,
                restore_order: 20,
            });
            if self.config.brightness {
                settings.push(SettingSpec {
                    id: brightness_setting(&zone.id),
                    name: Name::new(format!("{} brightness", zone.name), format!("{}'s brightness", zone.inside)),
                    kind: SettingKind::Level { min: 0 },
                    readable: true,
                    writable: true,
                    restorable: true,
                    restore_order: 4,
                });
            }
        }
        settings
    }

    fn read(&self, link: &mut dyn Exchange, setting: &str) -> Result<Value> {
        let (zone, brightness) = self.zone(setting)?;
        if !brightness {
            let answer = link.exchange(EFFECT_READ, &[VARSTORE, zone.led])?;
            let bytes = &args_of(&answer, EFFECT_AT + EFFECT_LEN)?[EFFECT_AT..EFFECT_AT + EFFECT_LEN];
            return Ok(Value::Effect(decode(bytes)));
        }
        let answer = link.exchange(BRIGHTNESS_READ, &[VARSTORE, zone.led])?;
        Ok(Value::Level(args_of(&answer, 3)?[2]))
    }

    fn plan_write(&self, setting: &str, before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        if let Value::Effect(effect) = value {
            let name = effect_name(effect);
            if !self.config.effects.iter().any(|e| e == name) {
                return Err(Error::out_of_range(setting, format!("this mouse has no {name} effect")));
            }
        }
        self.plan_put_back(setting, before, value)
    }

    fn plan_put_back(&self, setting: &str, _before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        let (zone, brightness) = self.zone(setting)?;
        match (brightness, value) {
            (true, Value::Level(level)) => Ok(WritePlan::one(BRIGHTNESS_WRITE, vec![VARSTORE, zone.led, *level])),
            (false, Value::Effect(effect)) => {
                match effect {
                    Effect::Reactive { speed, .. } if !(1..=4).contains(speed) => {
                        return Err(Error::out_of_range(setting, format!("speed {speed} is outside 1–4")));
                    }
                    Effect::Unknown { raw } if raw.len() != EFFECT_LEN => {
                        return Err(Error::out_of_range(setting, format!("an effect is {EFFECT_LEN} bytes")));
                    }
                    _ => {}
                }
                let (size, payload) = encode(effect);
                let args = [&[VARSTORE, zone.led][..], &payload].concat();
                Ok(WritePlan::one(Command::new(EFFECT.class, EFFECT.id, size), args))
            }
            _ => Err(wrong_value(setting, value)),
        }
    }

    fn writes(&self) -> Vec<Command> {
        vec![BRIGHTNESS_WRITE, EFFECT]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::fixture::Answering;

    fn feature() -> Lighting {
        Lighting {
            config: Config {
                zones: vec![Zone {
                    id: "wheel".into(),
                    led: 0x01,
                    name: "Wheel light".into(),
                    inside: "the wheel light".into(),
                }],
                effects: EFFECTS.iter().map(|e| (*e).to_owned()).collect(),
                brightness: true,
            },
        }
    }

    #[test]
    fn brightness_is_the_third_byte() {
        let mut link = Answering::new(&[(BRIGHTNESS_READ, &[0x01, 0x01, 0x54])]);
        assert_eq!(feature().read(&mut link, "lighting.wheel.brightness").expect("reads"), Value::Level(0x54));
        assert_eq!(link.asked[0].1, vec![VARSTORE, 0x01]);
    }

    #[test]
    fn effects_carry_their_own_data_size() {
        let colour = Rgb { r: 0x44, g: 0xD6, b: 0x2C };
        let plan = feature()
            .plan_write("lighting.wheel.effect", None, &Value::Effect(Effect::Static { colour }))
            .expect("static");
        assert_eq!(plan.steps[0].command.size, 0x09);
        assert_eq!(plan.steps[0].args, vec![0x01, 0x01, 0x01, 0x00, 0x00, 0x01, 0x44, 0xD6, 0x2C]);
        let wave = feature().plan_write("lighting.wheel.effect", None, &Value::Effect(Effect::Wave)).expect("wave");
        assert_eq!(
            (wave.steps[0].command.size, wave.steps[0].args.clone()),
            (0x06, vec![0x01, 0x01, 0x04, 0x01, 0x28])
        );
    }

    fn read_back(bytes: [u8; 10]) -> Effect {
        let answer = [&[0x00, 0x01][..], &bytes].concat();
        let mut link = Answering::new(&[(EFFECT_READ, &answer)]);
        let value = feature().read(&mut link, "lighting.wheel.effect").expect("reads");
        assert_eq!(link.asked[0].1, vec![VARSTORE, 0x01]);
        let Value::Effect(effect) = value else { panic!("not an effect: {value:?}") };
        effect
    }

    #[test]
    fn every_effect_reads_back_as_it_was_written() {
        let colour = Rgb { r: 0x2D, g: 0xD4, b: 0xBF };
        let all = [
            Effect::Off,
            Effect::Static { colour },
            Effect::Breathing { colour },
            Effect::Spectrum,
            Effect::Wave,
            Effect::Reactive { colour, speed: 3 },
        ];
        for effect in all {
            let mut bytes = encode(&effect).1;
            bytes.resize(EFFECT_LEN, 0);
            assert_eq!(read_back(bytes.try_into().expect("ten bytes")), effect);
        }
        // As the mouse answered it.
        assert_eq!(read_back([0x01, 0x00, 0x00, 0x01, 0x2D, 0xD4, 0xBF, 0, 0, 0]), Effect::Static { colour });
    }

    #[test]
    fn an_effect_myelin_does_not_offer_is_kept_and_put_back_byte_for_byte() {
        for raw in [[0x04, 0x02, 0x28, 0, 0, 0, 0, 0, 0, 0], [0x02, 0x02, 0x00, 0x02, 1, 2, 3, 4, 5, 6], [0x08; 10]] {
            let effect = read_back(raw);
            assert_eq!(effect, Effect::Unknown { raw: raw.to_vec() });
            let value = Value::Effect(effect);
            assert!(feature().plan_write("lighting.wheel.effect", None, &value).is_err(), "never offered");
            let plan = feature().plan_put_back("lighting.wheel.effect", None, &value).expect("put back");
            assert_eq!(plan.steps[0].command.size, 0x0C);
            assert_eq!(plan.steps[0].args, [&[0x01, 0x01][..], &raw].concat());
        }
    }

    #[test]
    fn reactive_speed_is_one_to_four() {
        let colour = Rgb { r: 1, g: 2, b: 3 };
        let effect = |speed| Value::Effect(Effect::Reactive { colour, speed });
        assert!(feature().plan_write("lighting.wheel.effect", None, &effect(0)).is_err());
        assert!(feature().plan_write("lighting.wheel.effect", None, &effect(4)).is_ok());
    }
}
