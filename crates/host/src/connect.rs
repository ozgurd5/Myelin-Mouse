//! Finding the mouse. The worker asks through [`Connect`], so a test can give it a mouse that is not there.

use myelin_core::{Registry, Result, Session};

/// Looks for a mouse once, and opens it.
pub trait Connect: Send {
    /// The mouse found, or why there is none: `NoMouse` only when Windows knows of none, which news of a device would
    /// change; any other error means that there is one, and that asking again soon can help.
    fn connect(&mut self, registry: &Registry) -> Result<Session>;

    /// So many milliseconds before it is read the battery counts as read.
    #[cfg(feature = "recorded")]
    fn read_earlier(&self) -> u64 {
        0
    }
}

/// The mouse attached to this computer.
#[cfg(not(feature = "recorded"))]
struct Attached;

#[cfg(not(feature = "recorded"))]
impl Connect for Attached {
    fn connect(&mut self, registry: &Registry) -> Result<Session> {
        Session::connect(registry)
    }
}

/// The mouse attached to this computer. A build with the recorded mouse has no such function: it can never reach a real
/// one, whatever it is told or not told.
#[cfg(not(feature = "recorded"))]
#[must_use]
pub fn attached() -> Box<dyn Connect> {
    Box::new(Attached)
}
