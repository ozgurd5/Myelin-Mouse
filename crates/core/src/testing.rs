//! Test tools. Compiled only for tests (feature `testing`); the app always talks to the real mouse.

use std::sync::{Arc, Mutex};

use crate::error::Result;
use crate::report::Report;
use crate::transport::Transport;

type Script = Box<dyn FnMut(&Report) -> Report + Send>;

/// A transport that answers from a script and records every request it was sent.
pub struct Scripted {
    script: Script,
    sent: Arc<Mutex<Vec<Report>>>,
}

impl Scripted {
    pub fn new(script: impl FnMut(&Report) -> Report + Send + 'static) -> Self {
        Self { script: Box::new(script), sent: Arc::default() }
    }

    /// A handle on the requests sent, readable after the transport has been handed to a `Link`.
    #[must_use]
    pub fn sent(&self) -> Arc<Mutex<Vec<Report>>> {
        Arc::clone(&self.sent)
    }
}

impl Transport for Scripted {
    fn transfer(&mut self, request: &Report) -> Result<Report> {
        self.sent.lock().expect("the test's lock is not poisoned").push(*request);
        Ok((self.script)(request))
    }
}
