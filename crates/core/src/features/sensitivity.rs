//! Sensitivity: the stages (at most `stages`, one active) and the current DPI the mouse keeps apart from them.
//!
//! The screens show only the stages; the current DPI is kept equal to the active stage's value, so every stages write
//! also writes the current DPI (PRODUCT.md, "One model of sensitivity"). Writing it every time, not only when the
//! active stage's value changes, also brings back a mouse that another program set to a DPI off its stages ("Use stage
//! N"). Whether a stages write alone moves the current DPI is PRODUCT.md fact 1; writing both does not depend on it.

use serde::Deserialize;

use crate::command::{Command, VARSTORE};
use crate::error::{Error, Result};
use crate::feature::{
    args_of, config, wrong_value, Feature, FeatureFactory, Name, SettingKind, SettingSpec, Step, WritePlan,
};
use crate::mouse::Header;
use crate::report::{be_bytes, be_u16};
use crate::transport::Exchange;
use crate::value::{Dpi, Stages, Value};

pub const DPI_READ: Command = Command::new(0x04, 0x85, 0x07);
pub const DPI_WRITE: Command = Command::new(0x04, 0x05, 0x07);
pub const STAGES_READ: Command = Command::new(0x04, 0x86, 0x26);
pub const STAGES_WRITE: Command = Command::new(0x04, 0x06, 0x26);

pub const STAGES: &str = "sensitivity.stages";
pub const CURRENT: &str = "sensitivity.current";

/// Bytes per stage in the stages payload: number, X high, X low, Y high, Y low, 0, 0.
const STAGE_LEN: usize = 7;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    min: u16,
    max: u16,
    step: u16,
    stages: u8,
    separate_axes: bool,
}

pub struct Factory;

impl FeatureFactory for Factory {
    fn key(&self) -> &'static str {
        "sensitivity"
    }

    fn build(&self, table: &toml::Value, _mouse: &Header) -> Result<Box<dyn Feature>> {
        let config: Config = config(table)?;
        if config.min == 0 || config.min >= config.max || config.stages == 0 || config.step == 0 {
            return Err(Error::Internal("min, max, step or stages make no sense".into()));
        }
        let fits = 3 + usize::from(config.stages) * STAGE_LEN <= usize::from(STAGES_WRITE.size);
        if !fits {
            return Err(Error::Internal(format!("{} stages do not fit in the stages command", config.stages)));
        }
        Ok(Box::new(Sensitivity { config }))
    }
}

pub struct Sensitivity {
    config: Config,
}

impl Sensitivity {
    /// Plans a write of values from `min` to `max` DPI.
    fn plan(&self, setting: &str, value: &Value, min: u16, max: u16) -> Result<WritePlan> {
        let check = |dpi: &Dpi| {
            if (min..=max).contains(&dpi.x) && (min..=max).contains(&dpi.y) {
                Ok(())
            } else {
                Err(Error::out_of_range(setting, format!("{}×{} DPI is outside {min}–{max}", dpi.x, dpi.y)))
            }
        };
        match (setting, value) {
            (CURRENT, Value::Dpi(dpi)) => {
                check(dpi)?;
                Ok(WritePlan::one(DPI_WRITE, dpi_args(*dpi)))
            }
            (STAGES, Value::Stages(stages)) => {
                let count = stages.stages.len();
                if count == 0 || count > usize::from(self.config.stages) {
                    return Err(Error::out_of_range(setting, format!("{count} stages; 1 to {}", self.config.stages)));
                }
                stages.stages.iter().try_for_each(check)?;
                let active = stages.active_dpi().ok_or_else(|| {
                    Error::out_of_range(setting, format!("stage {} is not one of them", stages.active))
                })?;
                let mut plan = WritePlan::one(STAGES_WRITE, stages_args(stages));
                plan.steps.push(Step { command: DPI_WRITE, args: dpi_args(active) });
                plan.also.push((CURRENT.into(), Value::Dpi(active)));
                Ok(plan)
            }
            _ => Err(wrong_value(setting, value)),
        }
    }
}

fn dpi_args(dpi: Dpi) -> Vec<u8> {
    let [xh, xl] = be_bytes(dpi.x);
    let [yh, yl] = be_bytes(dpi.y);
    vec![VARSTORE, xh, xl, yh, yl, 0x00, 0x00]
}

fn stages_args(stages: &Stages) -> Vec<u8> {
    let mut args = vec![VARSTORE, stages.active, stages.stages.len() as u8];
    for (index, dpi) in stages.stages.iter().enumerate() {
        let [xh, xl] = be_bytes(dpi.x);
        let [yh, yl] = be_bytes(dpi.y);
        args.extend_from_slice(&[index as u8 + 1, xh, xl, yh, yl, 0x00, 0x00]);
    }
    args
}

impl Feature for Sensitivity {
    fn name(&self) -> &'static str {
        "sensitivity"
    }

    fn settings(&self) -> Vec<SettingSpec> {
        let c = &self.config;
        // To a person the DPI the mouse is set to is no setting of its own: it follows the active stage.
        let name = Name::new("Sensitivity stages", "the sensitivity stages");
        vec![
            SettingSpec {
                id: STAGES.into(),
                name: name.clone(),
                kind: SettingKind::Stages {
                    min: c.min,
                    max: c.max,
                    step: c.step,
                    max_stages: c.stages,
                    separate_axes: c.separate_axes,
                },
                readable: true,
                writable: true,
                restorable: true,
                restore_order: 10,
            },
            // Changed by the interface only through the stages; a restore writes it last, exactly as it was.
            SettingSpec {
                id: CURRENT.into(),
                name,
                kind: SettingKind::Dpi { min: c.min, max: c.max },
                readable: true,
                writable: false,
                restorable: true,
                restore_order: 11,
            },
        ]
    }

    fn read(&self, link: &mut dyn Exchange, setting: &str) -> Result<Value> {
        match setting {
            CURRENT => {
                let answer = link.exchange(DPI_READ, &[VARSTORE])?;
                let a = args_of(&answer, 5)?;
                let dpi = Dpi { x: be_u16(a[1], a[2]), y: be_u16(a[3], a[4]) };
                if dpi.x == 0 || dpi.y == 0 {
                    return Err(untrusted(format!("{}×{} DPI", dpi.x, dpi.y)));
                }
                Ok(Value::Dpi(dpi))
            }
            STAGES => {
                let answer = link.exchange(STAGES_READ, &[VARSTORE])?;
                let a = args_of(&answer, 3)?;
                let (active, count) = (a[1], usize::from(a[2]));
                if count == 0 || count > usize::from(self.config.stages) || 3 + count * STAGE_LEN > a.len() {
                    return Err(Error::Internal(format!("the mouse reports {count} stages")));
                }
                let stages = (0..count)
                    .map(|i| {
                        let s = &a[3 + i * STAGE_LEN..3 + (i + 1) * STAGE_LEN];
                        Dpi { x: be_u16(s[1], s[2]), y: be_u16(s[3], s[4]) }
                    })
                    .collect::<Vec<Dpi>>();
                if stages.iter().any(|d| d.x == 0 || d.y == 0) || active == 0 || usize::from(active) > count {
                    return Err(untrusted(format!("{count} stages, stage {active} active, one of them 0 DPI")));
                }
                Ok(Value::Stages(Stages { stages, active }))
            }
            other => Err(Error::Internal(format!("sensitivity has no setting {other}"))),
        }
    }

    fn plan_write(&self, setting: &str, _before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        self.plan(setting, value, self.config.min, self.config.max)
    }

    fn plan_put_back(&self, setting: &str, _before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        // Any DPI a mouse can hold; 0 is no mouse's value (`untrusted`).
        self.plan(setting, value, 1, u16::MAX)
    }

    fn writes(&self) -> Vec<Command> {
        vec![STAGES_WRITE, DPI_WRITE]
    }
}

/// An answer no mouse gives: seen from the receiver while the mouse falls asleep, a "done" status with the request's
/// own bytes and zeros after them (PROTOCOL.md, rules the hardware taught). Refused, so a zero is never taken for the
/// mouse's value, backed up or written back.
fn untrusted(what: String) -> Error {
    Error::Internal(format!("the mouse answered {what}, which no mouse holds; the answer is not trusted"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::fixture::Answering;

    #[test]
    fn an_answer_of_zeros_is_not_taken_for_the_mouse_s_value() {
        let mut link = Answering::new(&[(DPI_READ, &[0x01, 0, 0, 0, 0, 0, 0])]);
        assert!(feature().read(&mut link, CURRENT).is_err());
        let mut stages = vec![0x01, 0, 1];
        stages.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0]);
        let mut link = Answering::new(&[(STAGES_READ, &stages)]);
        assert!(feature().read(&mut link, STAGES).is_err(), "a stage of 0 DPI, and stage 0 active");
    }

    fn feature() -> Sensitivity {
        Sensitivity { config: Config { min: 100, max: 18000, step: 50, stages: 5, separate_axes: true } }
    }

    fn dpi(v: u16) -> Dpi {
        Dpi { x: v, y: v }
    }

    #[test]
    fn stages_are_read_seven_bytes_each_and_counted_from_one() {
        let answer = [
            0x01, 0x02, 0x02, // varstore, active stage 2, two stages
            0x01, 0x01, 0x90, 0x01, 0x90, 0x00, 0x00, // stage 1: 400
            0x02, 0x03, 0x20, 0x03, 0x20, 0x00, 0x00, // stage 2: 800
        ];
        let mut link = Answering::new(&[(STAGES_READ, &answer)]);
        let value = feature().read(&mut link, STAGES).expect("reads");
        assert_eq!(value, Value::Stages(Stages { stages: vec![dpi(400), dpi(800)], active: 2 }));
        assert_eq!(link.asked[0].1, vec![VARSTORE], "asks the stored stages");
    }

    #[test]
    fn the_current_dpi_is_big_endian() {
        let mut link = Answering::new(&[(DPI_READ, &[0x01, 0x06, 0x40, 0x06, 0x40, 0x00, 0x00])]);
        assert_eq!(feature().read(&mut link, CURRENT).expect("reads"), Value::Dpi(dpi(1600)));
    }

    #[test]
    fn a_stages_write_carries_every_stage_and_the_active_one() {
        let stages = Stages { stages: vec![dpi(400), dpi(800)], active: 1 };
        let plan = feature().plan_write(STAGES, None, &Value::Stages(stages)).expect("valid");
        assert_eq!(
            plan.steps[0].args,
            vec![0x01, 0x01, 0x02, 0x01, 0x01, 0x90, 0x01, 0x90, 0x00, 0x00, 0x02, 0x03, 0x20, 0x03, 0x20, 0x00, 0x00]
        );
        assert_eq!(plan.steps[1].command, DPI_WRITE, "the current DPI follows a new active stage");
        assert_eq!(plan.steps[1].args, vec![0x01, 0x01, 0x90, 0x01, 0x90, 0x00, 0x00]);
        assert_eq!(plan.also, vec![(CURRENT.to_owned(), Value::Dpi(dpi(400)))], "and is checked with it");
    }

    #[test]
    fn a_dpi_set_by_other_software_can_be_put_back_but_never_zero() {
        let f = feature();
        let held = |v: u16| Value::Stages(Stages { stages: vec![dpi(400), dpi(v)], active: 1 });
        assert!(f.plan_write(STAGES, None, &held(26000)).is_err());
        assert!(f.plan_put_back(STAGES, None, &held(26000)).is_ok());
        assert!(f.plan_put_back(CURRENT, None, &Value::Dpi(dpi(50))).is_ok());
        assert!(f.plan_put_back(STAGES, None, &held(0)).is_err());
        assert!(f.plan_put_back(CURRENT, None, &Value::Dpi(dpi(0))).is_err());
    }

    #[test]
    fn every_stages_write_brings_the_current_dpi_to_the_active_stage() {
        // Even when the active stage's value does not change: the mouse may have been set off its stages.
        let before = Stages { stages: vec![dpi(400), dpi(800)], active: 1 };
        let after = Stages { stages: vec![dpi(400), dpi(900)], active: 1 };
        let plan = feature().plan_write(STAGES, Some(&Value::Stages(before)), &Value::Stages(after)).expect("valid");
        assert_eq!(plan.steps.len(), 2);
        assert_eq!(plan.steps[1].command, DPI_WRITE);
        assert_eq!(plan.steps[1].args, vec![0x01, 0x01, 0x90, 0x01, 0x90, 0x00, 0x00]);
    }

    #[test]
    fn values_outside_the_mouse_are_refused() {
        let f = feature();
        assert!(f.plan_write(CURRENT, None, &Value::Dpi(dpi(50))).is_err());
        assert!(f.plan_write(STAGES, None, &Value::Stages(Stages { stages: vec![], active: 1 })).is_err());
        let six = Stages { stages: vec![dpi(400); 6], active: 1 };
        assert!(f.plan_write(STAGES, None, &Value::Stages(six)).is_err());
        let orphan = Stages { stages: vec![dpi(400)], active: 2 };
        assert!(f.plan_write(STAGES, None, &Value::Stages(orphan)).is_err());
    }
}
