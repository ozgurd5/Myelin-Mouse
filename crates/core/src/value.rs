//! The values settings carry across the contract, in the units the screens show. Conversion to the mouse's own units
//! happens in each feature module.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Value {
    Stages(Stages),
    Dpi(Dpi),
    /// A whole number in the setting's unit: seconds, Hz.
    Number(u32),
    /// A level the mouse stores as 0–255 and the screens show as a percentage (`percent_of`). Kept raw so writing
    /// back a value read never rounds it.
    Level(u8),
    Switch(bool),
    Action(Action),
    Effect(Effect),
    Identity(Identity),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dpi {
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stages {
    pub stages: Vec<Dpi>,
    /// Which stage is active, counted from 1 as the mouse counts.
    pub active: u8,
}

impl Stages {
    #[must_use]
    pub fn active_dpi(&self) -> Option<Dpi> {
        self.stages.get(usize::from(self.active).checked_sub(1)?).copied()
    }
}

/// What a control does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Nothing,
    /// A mouse button, 1–5 (left, right, middle, back, forward).
    Mouse {
        button: u8,
    },
    /// A key with a bitmask of modifiers (ctrl 0x01, shift 0x02, alt 0x04, win 0x08; right-hand ones 0x10–0x80).
    Key {
        modifiers: u8,
        key: u8,
    },
    /// A HID Consumer Page usage.
    Media {
        usage: u16,
    },
    HyperShift,
    /// A wheel direction doing its normal job (stored as "mouse button = the control's own id").
    Scroll,
    /// An action this build cannot interpret, kept byte for byte (type, the length the mouse claimed, parameters) so
    /// it can be written back exactly as it was.
    Unknown {
        raw: Vec<u8>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "effect", rename_all = "snake_case")]
pub enum Effect {
    Off,
    Static {
        colour: Rgb,
    },
    Breathing {
        colour: Rgb,
    },
    Spectrum,
    Wave,
    Reactive {
        colour: Rgb,
        speed: u8,
    },
    /// An effect this build cannot interpret, kept byte for byte so it can be written back exactly as it was.
    Unknown {
        raw: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub firmware: String,
    pub serial: String,
    /// "normal", "driver" or the raw byte; the app never writes it.
    pub mode: String,
}

/// A 0–255 level as the whole percentage the screens show.
#[must_use]
pub fn percent_of(level: u8) -> u8 {
    ((u32::from(level) * 100 + 127) / 255) as u8
}

/// A whole percentage as the 0–255 level the mouse stores.
#[must_use]
pub fn level_of(percent: u8) -> u8 {
    ((u32::from(percent.min(100)) * 255 + 50) / 100) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_percentage_survives_the_trip_to_the_mouse_and_back() {
        for percent in 0..=100 {
            assert_eq!(percent_of(level_of(percent)), percent, "{percent}%");
        }
    }

    #[test]
    fn levels_read_from_the_mouse_show_as_expected() {
        assert_eq!(percent_of(0), 0);
        assert_eq!(percent_of(255), 100);
        assert_eq!(percent_of(0x80), 50);
        // Read from a mouse: its battery, the brightness of its light, its low power threshold.
        assert_eq!([104, 84, 13].map(percent_of), [41, 33, 5]);
    }

    #[test]
    fn the_active_stage_is_counted_from_one() {
        let stages = Stages { stages: vec![Dpi { x: 400, y: 400 }, Dpi { x: 800, y: 800 }], active: 2 };
        assert_eq!(stages.active_dpi(), Some(Dpi { x: 800, y: 800 }));
        assert_eq!(Stages { active: 0, ..stages.clone() }.active_dpi(), None);
    }
}
