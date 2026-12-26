//! Who the mouse is: firmware version (empty where it cannot be read), serial number, device mode. Read only; every
//! mouse has it.
//!
//! The device mode is read and shown, never written: mode `0x03` stops the physical DPI button working on this model,
//! and the write guard refuses the mode command outright (ARCHITECTURE.md, section 6).

use crate::command::Command;
use crate::error::{Error, Result};
use crate::feature::{args_of, Feature, Name, SettingKind, SettingSpec, WritePlan};
use crate::report::Status;
use crate::transport::Exchange;
use crate::value::{self, Value};

pub const FIRMWARE: Command = Command::new(0x00, 0x81, 0x02);
pub const SERIAL: Command = Command::new(0x00, 0x82, 0x16);
pub const MODE_READ: Command = Command::new(0x00, 0x84, 0x02);
/// The device mode write. Never planned by any feature; the guard refuses it with any argument.
pub const MODE_WRITE: Command = Command::new(0x00, 0x04, 0x02);

pub const SETTING: &str = "identity";

pub struct Identity;

impl Feature for Identity {
    fn name(&self) -> &'static str {
        "identity"
    }

    fn settings(&self) -> Vec<SettingSpec> {
        vec![SettingSpec {
            id: SETTING.into(),
            name: Name::new("Identity", "the identity"),
            kind: SettingKind::Identity,
            readable: true,
            writable: false,
            restorable: false,
            restore_order: 0,
        }]
    }

    fn read(&self, link: &mut dyn Exchange, _setting: &str) -> Result<Value> {
        // A connection that does not answer the firmware read leaves the version unknown, and empty.
        let firmware = match link.exchange(FIRMWARE, &[]) {
            Ok(answer) => {
                let a = args_of(&answer, 2)?;
                format!("{}.{}", a[0], a[1])
            }
            Err(Error::Refused { status: Status::NotSupported, .. }) => String::new(),
            Err(error) => return Err(error),
        };

        let serial = link.exchange(SERIAL, &[])?;
        let serial = args_of(&serial, usize::from(SERIAL.size))?;
        let serial =
            String::from_utf8_lossy(&serial[..usize::from(SERIAL.size)]).trim_end_matches('\0').trim().to_owned();

        let mode = link.exchange(MODE_READ, &[])?;
        let mode = match args_of(&mode, 1)?[0] {
            0x00 => "normal".to_owned(),
            0x03 => "driver".to_owned(),
            other => format!("0x{other:02X}"),
        };
        Ok(Value::Identity(value::Identity { firmware, serial, mode }))
    }

    fn plan_write(&self, setting: &str, _before: Option<&Value>, _value: &Value) -> Result<WritePlan> {
        Err(Error::Forbidden(format!("{setting} is read only")))
    }

    fn writes(&self) -> Vec<Command> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::fixture::Answering;

    #[test]
    fn identity_is_read_from_three_commands() {
        let mut serial = b"PM2123456789".to_vec();
        serial.resize(22, 0);
        let mut link = Answering::new(&[(FIRMWARE, &[0x01, 0x02]), (SERIAL, &serial), (MODE_READ, &[0x00, 0x00])]);
        let value = Identity.read(&mut link, SETTING).expect("reads");
        assert_eq!(
            value,
            Value::Identity(value::Identity {
                firmware: "1.2".into(),
                serial: "PM2123456789".into(),
                mode: "normal".into()
            })
        );
        assert!(link.asked.iter().all(|(c, _)| c.is_read()), "identity only reads");
    }

    #[test]
    fn driver_mode_is_named() {
        let mut link = Answering::new(&[(FIRMWARE, &[1, 0]), (SERIAL, &[0; 22]), (MODE_READ, &[0x03, 0x00])]);
        let Value::Identity(identity) = Identity.read(&mut link, SETTING).expect("reads") else {
            panic!("identity value");
        };
        assert_eq!(identity.mode, "driver");
    }
}
