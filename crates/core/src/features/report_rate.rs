//! The report rate: how many times a second the mouse reports. Stored as a code (0x01 = 1000, 0x02 = 500,
//! 0x08 = 125 Hz).

use serde::Deserialize;

use crate::command::Command;
use crate::error::{Error, Result};
use crate::feature::{
    args_of, config, wrong_value, Feature, FeatureFactory, Name, SettingKind, SettingSpec, Unit, WritePlan,
};
use crate::mouse::Header;
use crate::transport::Exchange;
use crate::value::Value;

pub const READ: Command = Command::new(0x00, 0x85, 0x01);
pub const WRITE: Command = Command::new(0x00, 0x05, 0x01);
pub const SETTING: &str = "report_rate";

/// Hz and the code the mouse stores for it. The code is 1000 divided by the rate.
const CODES: &[(u32, u8)] = &[(1000, 0x01), (500, 0x02), (250, 0x04), (125, 0x08)];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    values: Vec<u32>,
}

pub struct Factory;

impl FeatureFactory for Factory {
    fn key(&self) -> &'static str {
        "report_rate"
    }

    fn build(&self, table: &toml::Value, _mouse: &Header) -> Result<Box<dyn Feature>> {
        let config: Config = config(table)?;
        if config.values.is_empty() || config.values.iter().any(|hz| code_of(*hz).is_none()) {
            return Err(Error::Internal(format!("rates {:?}: each must be one of 125, 250, 500, 1000", config.values)));
        }
        Ok(Box::new(ReportRate { values: config.values }))
    }
}

fn code_of(hz: u32) -> Option<u8> {
    CODES.iter().find(|(rate, _)| *rate == hz).map(|(_, code)| *code)
}

pub struct ReportRate {
    values: Vec<u32>,
}

impl Feature for ReportRate {
    fn name(&self) -> &'static str {
        "report_rate"
    }

    fn settings(&self) -> Vec<SettingSpec> {
        vec![SettingSpec {
            id: SETTING.into(),
            name: Name::new("Report rate", "the report rate"),
            kind: SettingKind::Choice { values: self.values.clone(), unit: Unit::Hz },
            readable: true,
            writable: true,
            restorable: true,
            restore_order: 1,
        }]
    }

    fn read(&self, link: &mut dyn Exchange, _setting: &str) -> Result<Value> {
        let answer = link.exchange(READ, &[])?;
        let code = args_of(&answer, 1)?[0];
        CODES
            .iter()
            .find(|(_, c)| *c == code)
            .map(|(hz, _)| Value::Number(*hz))
            .ok_or_else(|| Error::Internal(format!("report rate code 0x{code:02X} is not one this build knows")))
    }

    fn plan_write(&self, setting: &str, before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        match value {
            Value::Number(hz) if !self.values.contains(hz) => {
                Err(Error::out_of_range(setting, format!("{hz} Hz is not one of {:?}", self.values)))
            }
            _ => self.plan_put_back(setting, before, value),
        }
    }

    fn plan_put_back(&self, setting: &str, _before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        let Value::Number(hz) = value else { return Err(wrong_value(setting, value)) };
        let code = code_of(*hz).ok_or_else(|| Error::out_of_range(setting, format!("{hz} Hz has no code")))?;
        Ok(WritePlan::one(WRITE, vec![code]))
    }

    fn writes(&self) -> Vec<Command> {
        vec![WRITE]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::fixture::Answering;

    fn feature() -> ReportRate {
        ReportRate { values: vec![125, 500, 1000] }
    }

    #[test]
    fn codes_read_as_hertz() {
        for (code, hz) in [(0x01u8, 1000u32), (0x02, 500), (0x08, 125)] {
            let mut link = Answering::new(&[(READ, &[code])]);
            assert_eq!(feature().read(&mut link, SETTING).expect("reads"), Value::Number(hz));
        }
    }

    #[test]
    fn only_the_rates_of_this_mouse_are_written() {
        let plan = feature().plan_write(SETTING, None, &Value::Number(500)).expect("offered");
        assert_eq!(plan.steps[0].args, vec![0x02]);
        assert!(feature().plan_write(SETTING, None, &Value::Number(250)).is_err(), "not offered by this mouse");
        assert!(feature().plan_write(SETTING, None, &Value::Number(750)).is_err());
        let put_back = feature().plan_put_back(SETTING, None, &Value::Number(250)).expect("read from the mouse before");
        assert_eq!(put_back.steps[0].args, vec![0x04]);
        assert!(feature().plan_put_back(SETTING, None, &Value::Number(750)).is_err(), "no mouse reports it");
    }
}
