//! What a mouse has beyond what the screens are built for (ARCHITECTURE.md, section 1). A setting that only one mouse
//! has is of a general kind. The first word of its id names the screen it stands on, "power.wake_on_lift" on Power; any
//! other stands on Device. A screen that a mouse has nothing for is left out.

use myelin_core::feature::SettingKind;
use myelin_core::features::{identity, power, report_rate, sensitivity};
use myelin_core::SettingSpec;

use super::Model;
use crate::frame::ScreenId;

/// The settings that a screen has controls of its own for, or that follow one of them.
const OWN: [&str; 7] = [
    sensitivity::STAGES,
    sensitivity::CURRENT,
    report_rate::SETTING,
    power::BATTERY,
    power::SLEEP,
    power::LOW_POWER,
    identity::SETTING,
];

fn home_of(setting: &str) -> ScreenId {
    match setting.split('.').next() {
        Some("sensitivity" | "report_rate" | "performance") => ScreenId::Performance,
        Some("buttons") => ScreenId::Buttons,
        Some("lighting") => ScreenId::Lighting,
        Some("battery" | "power") => ScreenId::Power,
        _ => ScreenId::Device,
    }
}

/// Whether a control for any setting of this kind can show it.
const fn is_general(kind: &SettingKind) -> bool {
    matches!(
        kind,
        SettingKind::Range { .. }
            | SettingKind::Choice { .. }
            | SettingKind::Level { .. }
            | SettingKind::Switch
            | SettingKind::Readout { .. }
    )
}

impl Model {
    /// The settings that stand under "Also on this mouse" on this screen.
    pub fn also_on(&self, screen: ScreenId) -> Vec<&SettingSpec> {
        let dimmed = self.light().and_then(|light| light.brightness);
        let also = |spec: &&SettingSpec| {
            home_of(&spec.id) == screen
                && is_general(&spec.kind)
                && !OWN.contains(&spec.id.as_str())
                && dimmed.as_ref() != Some(&spec.id)
        };
        self.specs.iter().filter(also).collect()
    }

    /// Whether the mouse has anything for this screen. Overview and Device show the mouse itself, and Performance has
    /// Windows' pointer setting.
    pub fn has_screen(&self, screen: ScreenId) -> bool {
        match screen {
            ScreenId::Overview | ScreenId::Performance | ScreenId::Device => true,
            _ => self.specs.iter().any(|spec| home_of(&spec.id) == screen),
        }
    }
}
