//! The 90-byte report every exchange carries, and its checksum. Pure functions; nothing here touches a device.
//!
//! ```text
//! [0]      status            0x00 on a request; in an answer 0x01 busy, 0x02 ok, 0x03 failed, 0x04 no answer
//!                            from the mouse, 0x05 not supported
//! [1]      transaction id
//! [2..3]   remaining packets (0)
//! [4]      protocol type (0)
//! [5]      data size
//! [6]      command class
//! [7]      command id        bit 7 set = read
//! [8..87]  arguments         80 bytes
//! [88]     checksum          XOR of bytes 2..87
//! [89]     reserved (0)
//! ```
//!
//! On the wire a report is preceded by the HID report id `0x00`, so the buffer is 91 bytes.

use crate::command::Command;
use crate::error::{Error, Result};

pub const REPORT_LEN: usize = 90;
pub const BUFFER_LEN: usize = REPORT_LEN + 1;
pub const ARGS_LEN: usize = 80;
const ARGS_AT: usize = 8;
const CRC_AT: usize = 88;

/// What the device says about a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    New,
    Busy,
    Ok,
    Failed,
    /// The receiver answered for a mouse that did not: asleep, switched off or out of range.
    NoAnswer,
    NotSupported,
    Unknown(u8),
}

impl Status {
    #[must_use]
    pub const fn from_byte(byte: u8) -> Self {
        match byte {
            0x00 => Self::New,
            0x01 => Self::Busy,
            0x02 => Self::Ok,
            0x03 => Self::Failed,
            0x04 => Self::NoAnswer,
            0x05 => Self::NotSupported,
            other => Self::Unknown(other),
        }
    }

    /// Ok, and busy, which a write usually is. Only a write is taken as applied while busy, and the session sends it
    /// again when its read-back differs, as a busy write can be dropped; a read answered busy carries no value
    /// (zeros, or the request's own bytes), and is asked again (PROTOCOL.md, rules the hardware taught).
    #[must_use]
    pub const fn is_applied(self) -> bool {
        matches!(self, Self::Ok | Self::Busy)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Report([u8; REPORT_LEN]);

impl std::fmt::Debug for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Report({})", hex(&self.0))
    }
}

impl Report {
    /// A request for `command` with `args`, its checksum filled in.
    pub fn request(transaction_id: u8, command: Command, args: &[u8]) -> Result<Self> {
        if args.len() > ARGS_LEN {
            return Err(Error::Internal(format!("{} arguments do not fit in a report", args.len())));
        }
        let mut bytes = [0u8; REPORT_LEN];
        bytes[1] = transaction_id;
        bytes[5] = command.size;
        bytes[6] = command.class;
        bytes[7] = command.id;
        bytes[ARGS_AT..ARGS_AT + args.len()].copy_from_slice(args);
        bytes[CRC_AT] = crc(&bytes);
        Ok(Self(bytes))
    }

    /// A report as read from the device, without the leading report id.
    #[must_use]
    pub fn from_wire(buffer: &[u8; BUFFER_LEN]) -> Self {
        let mut bytes = [0u8; REPORT_LEN];
        bytes.copy_from_slice(&buffer[1..]);
        Self(bytes)
    }

    /// The report with the leading report id, ready to send.
    #[must_use]
    pub fn to_wire(&self) -> [u8; BUFFER_LEN] {
        let mut buffer = [0u8; BUFFER_LEN];
        buffer[1..].copy_from_slice(&self.0);
        buffer
    }

    /// Builds a report from raw bytes; for answers in tests and in the scripted transport.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; REPORT_LEN]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn bytes(&self) -> [u8; REPORT_LEN] {
        self.0
    }

    #[must_use]
    pub const fn status(&self) -> Status {
        Status::from_byte(self.0[0])
    }

    #[must_use]
    pub const fn command(&self) -> Command {
        Command::new(self.0[6], self.0[7], self.0[5])
    }

    #[must_use]
    pub fn args(&self) -> &[u8] {
        &self.0[ARGS_AT..ARGS_AT + ARGS_LEN]
    }

    /// Whether this answer belongs to `request`: same command class and id. A leftover answer to an earlier request
    /// does not, and is asked for again.
    #[must_use]
    pub const fn answers(&self, request: &Self) -> bool {
        self.command().same_as(request.command())
    }

    /// An answer to `request` with `status` and `args`, as the device would send it. For tests.
    #[must_use]
    pub fn answer_to(request: &Self, status: u8, args: &[u8]) -> Self {
        let mut bytes = request.0;
        bytes[0] = status;
        bytes[ARGS_AT..ARGS_AT + ARGS_LEN].fill(0);
        let n = args.len().min(ARGS_LEN);
        bytes[ARGS_AT..ARGS_AT + n].copy_from_slice(&args[..n]);
        bytes[CRC_AT] = crc(&bytes);
        Self(bytes)
    }
}

/// XOR of bytes 2..87 inclusive (PROTOCOL.md: not 0..89, not 2..88).
#[must_use]
pub fn crc(bytes: &[u8; REPORT_LEN]) -> u8 {
    bytes[2..CRC_AT].iter().fold(0, |acc, byte| acc ^ byte)
}

/// Bytes as lowercase hex pairs separated by spaces, for logs.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join(" ")
}

#[must_use]
pub const fn be_u16(high: u8, low: u8) -> u16 {
    ((high as u16) << 8) | low as u16
}

#[must_use]
pub const fn be_bytes(value: u16) -> [u8; 2] {
    [(value >> 8) as u8, (value & 0xFF) as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    const DPI_READ: Command = Command::new(0x04, 0x85, 0x07);

    #[test]
    fn a_request_is_laid_out_as_the_protocol_says() {
        let report = Report::request(0x1F, DPI_READ, &[0x01]).expect("one argument fits");
        let bytes = report.bytes();
        assert_eq!(bytes[0], 0x00, "a request carries no status");
        assert_eq!(bytes[1], 0x1F);
        assert_eq!(&bytes[5..8], &[0x07, 0x04, 0x85]);
        assert_eq!(bytes[8], 0x01);
        assert_eq!(bytes[88], 0x07 ^ 0x04 ^ 0x85 ^ 0x01, "checksum over bytes 2..87");
        assert_eq!(bytes[89], 0x00);
    }

    #[test]
    fn the_checksum_ignores_status_and_transaction_id() {
        let a = Report::request(0x1F, DPI_READ, &[0x01]).expect("fits");
        let b = Report::request(0x3F, DPI_READ, &[0x01]).expect("fits");
        assert_eq!(a.bytes()[88], b.bytes()[88]);
    }

    #[test]
    fn the_wire_form_adds_and_removes_the_report_id() {
        let report = Report::request(0x1F, DPI_READ, &[0x01]).expect("fits");
        let wire = report.to_wire();
        assert_eq!(wire[0], 0x00);
        assert_eq!(Report::from_wire(&wire), report);
    }

    #[test]
    fn too_many_arguments_are_refused() {
        assert!(Report::request(0x1F, DPI_READ, &[0u8; ARGS_LEN + 1]).is_err());
    }

    #[test]
    fn an_answer_for_another_command_is_recognised() {
        let request = Report::request(0x1F, DPI_READ, &[0x01]).expect("fits");
        let other = Report::request(0x1F, Command::new(0x07, 0x80, 0x02), &[]).expect("fits");
        assert!(Report::answer_to(&request, 0x02, &[]).answers(&request));
        assert!(!Report::answer_to(&other, 0x02, &[]).answers(&request));
    }

    #[test]
    fn statuses_are_read_from_byte_zero() {
        assert_eq!(Status::from_byte(0x02), Status::Ok);
        assert_eq!(Status::from_byte(0x04), Status::NoAnswer);
        assert_eq!(Status::from_byte(0x42), Status::Unknown(0x42));
        assert!(Status::Busy.is_applied());
        assert!(!Status::Failed.is_applied());
    }
}
