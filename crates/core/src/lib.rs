//! Myelin Mouse's core: mouse descriptions, feature modules, the write guard and backups, over HID feature reports.
//! No interface, no printing (ARCHITECTURE.md).

pub mod backup;
pub mod bluetooth;
pub mod command;
pub mod error;
pub mod feature;
pub mod features;
pub mod mouse;
pub mod report;
pub mod session;
pub mod transport;
pub mod value;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use error::{Code, Error, Result};
pub use feature::{Registry, SettingSpec};
pub use session::{Outcome, Session};
pub use value::Value;
