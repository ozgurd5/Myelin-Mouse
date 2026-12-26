//! What a program is given at its start: the mouse and Windows. Which ones is decided by how it was built, never by
//! what it is told, so a build with the recorded mouse cannot reach a real mouse or the person's own Windows.

use std::sync::Arc;

use crate::connect::Connect;
use crate::system::System;

pub struct Outside {
    pub connect: Box<dyn Connect>,
    pub system: Arc<dyn System>,
}

/// The mouse attached to this computer, and Windows.
#[cfg(not(any(feature = "recorded", feature = "dev-faults")))]
#[must_use]
pub fn outside() -> Outside {
    Outside { connect: crate::connect::attached(), system: Arc::new(crate::system::Windows) }
}

/// The mouse attached to this computer, and Windows but for what a trial pretends through the pipe of [`crate::steer`].
///
/// # Panics
///
/// When the pipe cannot be made: a trial that cannot steer the program must not go on.
#[cfg(all(feature = "dev-faults", not(feature = "recorded")))]
#[must_use]
pub fn outside() -> Outside {
    let pretended = Arc::new(crate::system::pretended::Pretended::default());
    let steer = crate::steer::Steer { windows: Arc::clone(&pretended) };
    crate::steer::listen(steer).expect("the pipe a trial steers through");
    let system = Arc::new(crate::system::pretended::Partly { pretended, real: crate::system::Windows });
    Outside { connect: crate::connect::attached(), system }
}

/// The recorded mouse and a pretended Windows, as the variable `MYELIN_RECORDED` says they are at the start, and as a
/// test says later through the pipe of [`crate::steer`].
///
/// # Panics
///
/// When the variable holds a word that is not known, or the pipe cannot be made: a test would go on with another mouse
/// than it asked for.
#[cfg(feature = "recorded")]
#[must_use]
pub fn outside() -> Outside {
    let steer = crate::steer::Steer::default();
    let start = std::env::var("MYELIN_RECORDED").unwrap_or_default();
    for line in start.split(';').map(str::trim).filter(|line| !line.is_empty()) {
        let answer = steer.does(line);
        assert!(!answer.starts_with("error"), "MYELIN_RECORDED, {line}: {answer}");
    }
    let outside = Outside { connect: steer.mouse.connect(), system: Arc::clone(&steer.windows) as _ };
    crate::steer::listen(steer).expect("the pipe a test steers through");
    outside
}
