//! Everything between the core and a window, with no window in it (ARCHITECTURE.md): the one thread that owns the
//! mouse, the app's settings, what is remembered of the lighting, and what is asked of Windows.
//!
//! Nothing here waits for the window's thread, and no function of [`Worker`] waits for the mouse but
//! [`Worker::finish`]: the two threads speak through channels, so neither can hold the other up.

pub mod beats;
pub mod connect;
pub mod contract;
mod files;
pub mod memory;
pub mod outside;
pub mod paths;
#[cfg(feature = "recorded")]
pub mod recorded;
mod requests;
pub mod settings;
#[cfg(any(feature = "recorded", feature = "dev-faults"))]
pub mod steer;
pub mod system;
pub mod tray_draw;
mod undo;
mod worker;

pub use beats::Beats;
pub use connect::Connect;
pub use contract::{Connection, Event, Snapshot};
pub use outside::{outside, Outside};
pub use paths::Paths;
pub use settings::{Settings, Store};
pub use system::System;
pub use worker::{start, Worker};
