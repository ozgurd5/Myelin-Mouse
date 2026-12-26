//! Power: the battery level (read only), the sleep timer, and the battery level below which the mouse enters its low
//! power mode.

use serde::Deserialize;

use crate::command::Command;
use crate::error::{Error, Result};
use crate::feature::{
    args_of, config, wrong_value, Feature, FeatureFactory, Name, SettingKind, SettingSpec, Unit, WritePlan,
};
use crate::mouse::Header;
use crate::report::{be_bytes, be_u16};
use crate::transport::Exchange;
use crate::value::Value;

pub const BATTERY_READ: Command = Command::new(0x07, 0x80, 0x02);
pub const SLEEP_READ: Command = Command::new(0x07, 0x83, 0x02);
pub const SLEEP_WRITE: Command = Command::new(0x07, 0x03, 0x02);
pub const LOW_POWER_READ: Command = Command::new(0x07, 0x81, 0x01);
pub const LOW_POWER_WRITE: Command = Command::new(0x07, 0x01, 0x01);

pub const BATTERY: &str = "battery";
pub const SLEEP: &str = "power.sleep";
pub const LOW_POWER: &str = "power.low_power";

// ---------------------------------------------------------------- battery

pub struct BatteryFactory;

impl FeatureFactory for BatteryFactory {
    fn key(&self) -> &'static str {
        "battery"
    }

    fn build(&self, table: &toml::Value, _mouse: &Header) -> Result<Box<dyn Feature>> {
        if table.as_table().is_some_and(|t| !t.is_empty()) {
            return Err(Error::Internal("[battery] takes no keys".into()));
        }
        Ok(Box::new(Battery))
    }
}

pub struct Battery;

impl Feature for Battery {
    fn name(&self) -> &'static str {
        "battery"
    }

    fn settings(&self) -> Vec<SettingSpec> {
        vec![SettingSpec {
            id: BATTERY.into(),
            name: Name::new("Battery", "the battery"),
            kind: SettingKind::Readout { unit: Unit::Percent },
            readable: true,
            writable: false,
            restorable: false,
            restore_order: 0,
        }]
    }

    fn read(&self, link: &mut dyn Exchange, _setting: &str) -> Result<Value> {
        let answer = link.exchange(BATTERY_READ, &[])?;
        Ok(Value::Level(args_of(&answer, 2)?[1]))
    }

    fn plan_write(&self, setting: &str, _before: Option<&Value>, _value: &Value) -> Result<WritePlan> {
        Err(Error::Forbidden(format!("{setting} is read only")))
    }

    fn writes(&self) -> Vec<Command> {
        Vec::new()
    }
}

// ---------------------------------------------------------------- sleep timer

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SleepConfig {
    min: u16,
    max: u16,
    step: u16,
}

pub struct SleepFactory;

impl FeatureFactory for SleepFactory {
    fn key(&self) -> &'static str {
        "sleep"
    }

    fn build(&self, table: &toml::Value, _mouse: &Header) -> Result<Box<dyn Feature>> {
        let config: SleepConfig = config(table)?;
        if config.min == 0 || config.min >= config.max || config.step == 0 {
            return Err(Error::Internal("min, max or step make no sense".into()));
        }
        Ok(Box::new(Sleep { config }))
    }
}

pub struct Sleep {
    config: SleepConfig,
}

impl Feature for Sleep {
    fn name(&self) -> &'static str {
        "sleep"
    }

    fn settings(&self) -> Vec<SettingSpec> {
        vec![SettingSpec {
            id: SLEEP.into(),
            name: Name::new("Sleep timer", "the sleep timer"),
            kind: SettingKind::Range {
                min: self.config.min.into(),
                max: self.config.max.into(),
                step: self.config.step.into(),
                unit: Unit::Seconds,
            },
            readable: true,
            writable: true,
            restorable: true,
            restore_order: 2,
        }]
    }

    fn read(&self, link: &mut dyn Exchange, _setting: &str) -> Result<Value> {
        let answer = link.exchange(SLEEP_READ, &[])?;
        let a = args_of(&answer, 2)?;
        Ok(Value::Number(be_u16(a[0], a[1]).into()))
    }

    fn plan_write(&self, setting: &str, before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        let range = u32::from(self.config.min)..=u32::from(self.config.max);
        match value {
            Value::Number(seconds) if !range.contains(seconds) => {
                Err(Error::out_of_range(setting, format!("{seconds} s is outside {range:?}")))
            }
            _ => self.plan_put_back(setting, before, value),
        }
    }

    fn plan_put_back(&self, setting: &str, _before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        let Value::Number(seconds) = value else { return Err(wrong_value(setting, value)) };
        let seconds = u16::try_from(*seconds).map_err(|_| Error::out_of_range(setting, "too long"))?;
        Ok(WritePlan::one(SLEEP_WRITE, be_bytes(seconds).to_vec()))
    }

    fn writes(&self) -> Vec<Command> {
        vec![SLEEP_WRITE]
    }
}

// ---------------------------------------------------------------- low power threshold

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LowPowerConfig {
    /// The lowest level that may be written. The mouse accepts 0, which would never trigger (PROTOCOL.md landmine).
    min_level: u8,
}

pub struct LowPowerFactory;

impl FeatureFactory for LowPowerFactory {
    fn key(&self) -> &'static str {
        "low_power"
    }

    fn build(&self, table: &toml::Value, _mouse: &Header) -> Result<Box<dyn Feature>> {
        let config: LowPowerConfig = config(table)?;
        Ok(Box::new(LowPower { config }))
    }
}

pub struct LowPower {
    config: LowPowerConfig,
}

impl Feature for LowPower {
    fn name(&self) -> &'static str {
        "low_power"
    }

    fn settings(&self) -> Vec<SettingSpec> {
        vec![SettingSpec {
            id: LOW_POWER.into(),
            name: Name::new("Low power mode threshold", "the low power mode threshold"),
            kind: SettingKind::Level { min: self.config.min_level },
            readable: true,
            writable: true,
            restorable: true,
            restore_order: 3,
        }]
    }

    fn read(&self, link: &mut dyn Exchange, _setting: &str) -> Result<Value> {
        let answer = link.exchange(LOW_POWER_READ, &[])?;
        Ok(Value::Level(args_of(&answer, 1)?[0]))
    }

    fn plan_write(&self, setting: &str, before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        match value {
            Value::Level(level) if *level < self.config.min_level => {
                Err(Error::out_of_range(setting, format!("level {level} is below {}", self.config.min_level)))
            }
            _ => self.plan_put_back(setting, before, value),
        }
    }

    fn plan_put_back(&self, setting: &str, _before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        let Value::Level(level) = value else { return Err(wrong_value(setting, value)) };
        Ok(WritePlan::one(LOW_POWER_WRITE, vec![*level]))
    }

    fn writes(&self) -> Vec<Command> {
        vec![LOW_POWER_WRITE]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::fixture::Answering;

    #[test]
    fn the_battery_is_the_second_byte() {
        let mut link = Answering::new(&[(BATTERY_READ, &[0x00, 0x69])]);
        assert_eq!(Battery.read(&mut link, BATTERY).expect("reads"), Value::Level(0x69));
    }

    #[test]
    fn the_sleep_timer_is_big_endian_seconds() {
        let sleep = Sleep { config: SleepConfig { min: 60, max: 900, step: 30 } };
        let mut link = Answering::new(&[(SLEEP_READ, &[0x01, 0x2C])]);
        assert_eq!(sleep.read(&mut link, SLEEP).expect("reads"), Value::Number(300));
        assert_eq!(sleep.plan_write(SLEEP, None, &Value::Number(300)).expect("valid").steps[0].args, vec![0x01, 0x2C]);
        assert!(sleep.plan_write(SLEEP, None, &Value::Number(59)).is_err());
        assert!(sleep.plan_write(SLEEP, None, &Value::Number(901)).is_err());
        let put_back = sleep.plan_put_back(SLEEP, None, &Value::Number(1800)).expect("what the mouse held before");
        assert_eq!(put_back.steps[0].args, vec![0x07, 0x08]);
    }

    #[test]
    fn zero_is_never_offered_but_can_be_put_back() {
        let low = LowPower { config: LowPowerConfig { min_level: 1 } };
        assert!(low.plan_write(LOW_POWER, None, &Value::Level(0)).is_err());
        assert_eq!(low.plan_put_back(LOW_POWER, None, &Value::Level(0)).expect("put back").steps[0].args, vec![0]);
        assert_eq!(low.plan_write(LOW_POWER, None, &Value::Level(0x0D)).expect("valid").steps[0].args, vec![0x0D]);
    }
}
