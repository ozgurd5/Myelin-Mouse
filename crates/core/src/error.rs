//! One error type for the core. Each error has a stable code (ARCHITECTURE.md, section 5); the host maps the code to
//! the sentence the user reads, and shows the technical detail only in Diagnostics.

use serde::Serialize;

use crate::report::Status;

pub type Result<T> = std::result::Result<T, Error>;

/// The stable codes of ARCHITECTURE.md, section 5. `Lost` and `Synapse` are decided by the host, not the core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    NoMouse,
    Asleep,
    Lost,
    Synapse,
    OpenFailed,
    Refused,
    Busy,
    ReadbackDiffers,
    Io,
    BackupFailed,
    OutOfRange,
    Forbidden,
    Internal,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum Error {
    #[error("no supported mouse is attached")]
    NoMouse,
    #[error("the receiver answered, but the mouse did not (status 0x04)")]
    Asleep,
    #[error("couldn't open the mouse: {0}")]
    OpenFailed(String),
    #[error("the mouse refused {command}: {status:?}")]
    Refused { command: String, status: Status },
    #[error("{setting}: wrote {wanted}, the mouse holds {actual}")]
    ReadbackDiffers { setting: String, wanted: String, actual: String },
    /// The feature report could not be sent or read.
    #[error("the exchange did not complete: {0}")]
    Io(String),
    /// An answer to another command arrived; retried inside one exchange, reported only if every attempt got one.
    #[error("asked {wanted}, the answer was for {got}")]
    Mismatch { wanted: String, got: String },
    #[error("couldn't save a backup, so nothing was changed: {0}")]
    BackupFailed(String),
    #[error("{setting}: {detail}")]
    OutOfRange { setting: String, detail: String },
    #[error("refused by the write guard: {0}")]
    Forbidden(String),
    #[error("{file}: {reason}")]
    MouseFile { file: String, reason: String },
    #[error("{0}")]
    Internal(String),
}

impl Error {
    #[must_use]
    pub const fn code(&self) -> Code {
        match self {
            Self::NoMouse => Code::NoMouse,
            Self::Asleep => Code::Asleep,
            Self::OpenFailed(_) => Code::OpenFailed,
            Self::Refused { status: Status::Busy, .. } => Code::Busy,
            Self::Refused { .. } => Code::Refused,
            Self::ReadbackDiffers { .. } => Code::ReadbackDiffers,
            Self::Io(_) | Self::Mismatch { .. } => Code::Io,
            Self::BackupFailed(_) => Code::BackupFailed,
            Self::OutOfRange { .. } => Code::OutOfRange,
            Self::Forbidden(_) => Code::Forbidden,
            Self::MouseFile { .. } | Self::Internal(_) => Code::Internal,
        }
    }

    /// Whether asking again, inside one exchange, could get a different answer. A leftover answer, an incomplete
    /// exchange, busy and failed can; a sleeping mouse answers the same five times, and "not supported" is settled.
    #[must_use]
    pub const fn worth_retrying(&self) -> bool {
        match self {
            Self::Mismatch { .. } | Self::Io(_) => true,
            Self::Refused { status, .. } => matches!(status, Status::Busy | Status::Failed),
            _ => false,
        }
    }

    /// A value the mouse cannot take; features outside the core build it too.
    #[must_use]
    pub fn out_of_range(setting: &str, detail: impl Into<String>) -> Self {
        Self::OutOfRange { setting: setting.to_owned(), detail: detail.into() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_answers_that_can_change_are_retried() {
        assert!(Error::Mismatch { wanted: "a".into(), got: "b".into() }.worth_retrying());
        assert!(Error::Io("interrupted".into()).worth_retrying());
        assert!(Error::Refused { command: "x".into(), status: Status::Busy }.worth_retrying());
        assert!(!Error::Refused { command: "x".into(), status: Status::NotSupported }.worth_retrying());
        assert!(!Error::Asleep.worth_retrying(), "a sleeping mouse gives the same answer every time");
        assert!(!Error::Forbidden("mode".into()).worth_retrying());
    }
}
