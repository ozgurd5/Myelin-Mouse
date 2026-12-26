//! Numbers as people type them into the box beside a slider.

use myelin_core::feature::{SettingKind, Unit};
use myelin_core::value::{level_of, percent_of};
use myelin_core::Value;

use super::Model;

impl Model {
    /// The value typed for a setting, as [`typed`] reads it. A level has more steps than there are percents: the
    /// percent that is shown means the level that is there.
    pub fn typed(&self, setting: &str, text: &str) -> Option<Value> {
        let value = typed(self.kind(setting)?, text)?;
        Some(match (self.shown(setting), value) {
            (Some(Value::Level(held)), Value::Level(to)) if percent_of(*held) == percent_of(to) => Value::Level(*held),
            (_, value) => value,
        })
    }
}

/// The value typed for a setting, brought to the nearest one it can have: a time in minutes, a level in percent, any
/// other as it is. The unit may stand behind it. `None` when it is no number, or the setting is none.
fn typed(kind: &SettingKind, text: &str) -> Option<Value> {
    match *kind {
        SettingKind::Range { min, max, step, unit } => {
            let (behind, times) = match unit {
                Unit::Seconds => ("min", 60.0),
                Unit::Percent => ("%", 1.0),
                Unit::Dpi => ("DPI", 1.0),
                Unit::Hz => ("Hz", 1.0),
                Unit::None => ("", 1.0),
            };
            let step = step.max(1);
            // Less than none is none. The last step is the last that does not lead past the end.
            let steps = ((number(text, behind)? * times - f64::from(min)) / f64::from(step)).round() as u32;
            let last = (max - min) / step;
            Some(Value::Number(min + steps.min(last) * step))
        }
        SettingKind::Level { min } => {
            let percent = number(text, "%")?.round().clamp(f64::from(lowest_percent(min)), 100.0) as u8;
            Some(Value::Level(level_of(percent)))
        }
        _ => None,
    }
}

/// The lowest percentage whose level may be written.
pub fn lowest_percent(level: u8) -> u8 {
    (0..100).find(|&percent| level_of(percent) >= level).unwrap_or(100)
}

/// "4.5", "4,5", "4.5 min".
pub fn number(text: &str, unit: &str) -> Option<f64> {
    let text = text.trim();
    let unit_at = text.len().checked_sub(unit.len()).filter(|&at| text.is_char_boundary(at)).unwrap_or(text.len());
    let (digits, behind) = text.split_at(unit_at);
    let digits = if behind.eq_ignore_ascii_case(unit) { digits.trim_end() } else { text };
    // Rust would also read "inf" and "1e3".
    if !digits.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b',')) {
        return None;
    }
    digits.replace(',', ".").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_read_as_people_type_it() {
        let sleep = SettingKind::Range { min: 60, max: 900, step: 30, unit: Unit::Seconds };
        for (text, seconds) in [
            ("5", 300),
            (" 4.5 ", 270),
            ("4,5", 270),
            ("4.5 min", 270),
            ("5MIN", 300),
            ("4.3", 270),
            ("4.2", 240),
            ("0", 60),
            ("99999999999999999999", 900),
        ] {
            assert_eq!(typed(&sleep, text), Some(Value::Number(seconds)), "{text}");
        }
        for text in ["", "min", ".", "-5", "five", "inf", "1e1", "4.5.6", "5 %", "5 ×"] {
            assert_eq!(typed(&sleep, text), None, "{text}");
        }
    }

    #[test]
    fn a_number_stays_on_the_steps_and_within_the_ends() {
        let odd = SettingKind::Range { min: 1, max: 10, step: 4, unit: Unit::None };
        for (text, value) in [("1", 1), ("2.9", 1), ("3", 5), ("8", 9), ("10", 9), ("0", 1)] {
            assert_eq!(typed(&odd, text), Some(Value::Number(value)), "{text}");
        }
        assert_eq!(typed(&SettingKind::Switch, "1"), None);
    }

    #[test]
    fn a_level_is_typed_in_percent_and_not_below_its_lowest() {
        let level = |min, text| typed(&SettingKind::Level { min }, text);
        assert_eq!(
            (level(0, "5"), level(0, "5 %"), level(0, "100%")),
            (level(1, "5%"), Some(Value::Level(13)), level(1, "200"))
        );
        assert_eq!(
            (level(0, "0"), level(1, "0"), level(1, "0.4")),
            (Some(Value::Level(0)), Some(Value::Level(3)), level(1, "1"))
        );
        assert_eq!((level(0, "41.6"), level(0, "5\u{D7}")), (level(0, "42"), None));
        assert_eq!([0, 1, 3, 4, 255].map(lowest_percent), [0, 1, 1, 2, 100]);
    }
}
