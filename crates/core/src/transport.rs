//! Carrying reports to the mouse and back. This layer knows bytes, not meanings.
//!
//! `hidapi` carries the traffic: it opens the control interface of this mouse and exchanges feature reports, so a
//! query-only fallback is documented, not built (ARCHITECTURE.md, fact 13).

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::command::Command;
use crate::error::{Error, Result};
use crate::report::{hex, Report, Status, BUFFER_LEN};

/// Time the device needs between a request and its answer; shorter waits read the previous answer.
const SETTLE: Duration = Duration::from_millis(15);
const RETRY_PAUSE: Duration = Duration::from_millis(10);
const ATTEMPTS: u32 = 5;
/// After a write the mouse stays busy for a while and answers reads busy, with no value; it is asked again this often,
/// for about a second at most, apart from the attempts above.
const BUSY_PAUSE: Duration = Duration::from_millis(50);
const BUSY_ATTEMPTS: u32 = 20;
/// Exchanges kept for Diagnostics (PRODUCT.md, X4).
pub const LOG_CAPACITY: usize = 200;

/// Sends one report and returns whatever comes back, with no judgement about it.
pub trait Transport: Send {
    fn transfer(&mut self, request: &Report) -> Result<Report>;
}

/// One exchange at a time with a mouse. Features read through this; only the write guard writes.
pub trait Exchange {
    fn exchange(&mut self, command: Command, args: &[u8]) -> Result<Report>;
}

/// What came back from one attempt.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Answer {
    Received { status: Status, bytes: String },
    NoReport { reason: String },
}

/// One attempt, kept so a fault can be seen byte by byte.
#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    /// Milliseconds since 1970, UTC.
    pub at_ms: u64,
    pub command: String,
    pub sent: String,
    pub answer: Answer,
}

/// A connection to one mouse: the transport, the retry policy and the log.
pub struct Link {
    transport: Box<dyn Transport>,
    transaction_id: u8,
    log: VecDeque<LogEntry>,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link").field("transaction_id", &self.transaction_id).finish_non_exhaustive()
    }
}

impl Link {
    #[must_use]
    pub fn new(transport: Box<dyn Transport>, transaction_id: u8) -> Self {
        Self { transport, transaction_id, log: VecDeque::with_capacity(LOG_CAPACITY) }
    }

    /// The most recent attempts, oldest first.
    pub fn log(&self) -> impl Iterator<Item = &LogEntry> {
        self.log.iter()
    }

    pub fn clear_log(&mut self) {
        self.log.clear();
    }

    fn record(&mut self, request: &Report, answer: Answer) {
        if self.log.len() == LOG_CAPACITY {
            self.log.pop_front();
        }
        let at_ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        self.log.push_back(LogEntry {
            at_ms,
            command: request.command().to_string(),
            sent: hex(&request.bytes()),
            answer,
        });
    }

    fn attempt(&mut self, request: &Report) -> Result<Report> {
        match self.transport.transfer(request) {
            Ok(answer) => {
                self.record(request, Answer::Received { status: answer.status(), bytes: hex(&answer.bytes()) });
                judge(request, answer)
            }
            Err(error) => {
                self.record(request, Answer::NoReport { reason: error.to_string() });
                Err(error)
            }
        }
    }
}

impl Exchange for Link {
    fn exchange(&mut self, command: Command, args: &[u8]) -> Result<Report> {
        let request = Report::request(self.transaction_id, command, args)?;
        let (mut tries, mut busy) = (0, 0);
        loop {
            match self.attempt(&request) {
                Ok(answer) => return Ok(answer),
                Err(error) if !error.worth_retrying() => return Err(error),
                Err(error) => {
                    let waiting = matches!(error, Error::Refused { status: Status::Busy, .. });
                    if waiting {
                        busy += 1;
                    } else {
                        tries += 1;
                    }
                    if tries >= ATTEMPTS || busy >= BUSY_ATTEMPTS {
                        return Err(error);
                    }
                    sleep(if waiting { BUSY_PAUSE } else { RETRY_PAUSE });
                }
            }
        }
    }
}

/// Whether an answer is this request's, and a success.
fn judge(request: &Report, answer: Report) -> Result<Report> {
    if !answer.answers(request) {
        return Err(Error::Mismatch { wanted: request.command().to_string(), got: answer.command().to_string() });
    }
    match answer.status() {
        Status::Busy if request.command().is_read() => {
            Err(Error::Refused { command: request.command().to_string(), status: Status::Busy })
        }
        status if status.is_applied() => Ok(answer),
        Status::NoAnswer => Err(Error::Asleep),
        status => Err(Error::Refused { command: request.command().to_string(), status }),
    }
}

/// A HID device found by vendor, product and interface; not yet confirmed to be the control interface.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub vendor_id: u16,
    pub product_id: u16,
    pub interface: i32,
    path: std::ffi::CString,
}

/// The one `hidapi` context of the process.
fn api() -> Result<&'static Mutex<hidapi::HidApi>> {
    static API: OnceLock<std::result::Result<Mutex<hidapi::HidApi>, String>> = OnceLock::new();
    API.get_or_init(|| hidapi::HidApi::new().map(Mutex::new).map_err(|e| e.to_string()))
        .as_ref()
        .map_err(|reason| Error::OpenFailed(format!("hidapi: {reason}")))
}

/// Every attached HID interface from `vendor_id`, in the order Windows lists them.
pub fn candidates(vendor_id: u16) -> Result<Vec<Candidate>> {
    let mut api = api()?.lock().map_err(|_| Error::Internal("the hidapi lock was poisoned".into()))?;
    api.reset_devices().map_err(|e| Error::OpenFailed(e.to_string()))?;
    api.add_devices(vendor_id, 0).map_err(|e| Error::OpenFailed(e.to_string()))?;
    Ok(api
        .device_list()
        .map(|info| Candidate {
            vendor_id: info.vendor_id(),
            product_id: info.product_id(),
            interface: info.interface_number(),
            path: info.path().to_owned(),
        })
        .collect())
}

/// A transport over one HID interface.
pub struct HidTransport {
    device: hidapi::HidDevice,
}

impl HidTransport {
    pub fn open(candidate: &Candidate) -> Result<Self> {
        let api = api()?.lock().map_err(|_| Error::Internal("the hidapi lock was poisoned".into()))?;
        let device = api
            .open_path(&candidate.path)
            .map_err(|e| Error::OpenFailed(format!("{}: {e}", candidate.path.to_string_lossy())))?;
        Ok(Self { device })
    }
}

impl Transport for HidTransport {
    fn transfer(&mut self, request: &Report) -> Result<Report> {
        self.device.send_feature_report(&request.to_wire()).map_err(|e| Error::Io(format!("send: {e}")))?;
        sleep(SETTLE);
        let mut buffer = [0u8; BUFFER_LEN];
        self.device.get_feature_report(&mut buffer).map_err(|e| Error::Io(format!("receive: {e}")))?;
        Ok(Report::from_wire(&buffer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Scripted;

    const BATTERY: Command = Command::new(0x07, 0x80, 0x02);

    #[test]
    fn a_leftover_answer_is_asked_for_again() {
        let mut calls = 0;
        let scripted = Scripted::new(move |request| {
            calls += 1;
            if calls == 1 {
                let other = Report::request(0x1F, Command::new(0x00, 0x81, 0x02), &[]).expect("fits");
                Report::answer_to(&other, 0x02, &[])
            } else {
                Report::answer_to(request, 0x02, &[0x00, 0x80])
            }
        });
        let mut link = Link::new(Box::new(scripted), 0x1F);
        let answer = link.exchange(BATTERY, &[]).expect("the second attempt is the right answer");
        assert_eq!(answer.args()[1], 0x80);
        assert_eq!(link.log().count(), 2, "both attempts are in the log");
    }

    #[test]
    fn a_busy_read_is_asked_again_and_a_busy_write_is_applied() {
        let mut calls = 0;
        let scripted = Scripted::new(move |request| {
            calls += 1;
            if calls <= 8 {
                Report::answer_to(request, 0x01, &[])
            } else {
                Report::answer_to(request, 0x02, &[0x00, 0x80])
            }
        });
        let mut link = Link::new(Box::new(scripted), 0x1F);
        let answer = link.exchange(BATTERY, &[]).expect("the mouse stops being busy");
        assert_eq!(answer.args()[1], 0x80, "the busy answers' zeros are not the value");
        assert_eq!(link.log().count(), 9, "more than five attempts while busy");

        let write = Command::new(0x07, 0x03, 0x02);
        let scripted = Scripted::new(|request| Report::answer_to(request, 0x01, &[0x01, 0x2C]));
        let mut link = Link::new(Box::new(scripted), 0x1F);
        link.exchange(write, &[0x01, 0x2C]).expect("busy but applied");
        assert_eq!(link.log().count(), 1);

        let scripted = Scripted::new(|request| Report::answer_to(request, 0x01, &[]));
        let mut link = Link::new(Box::new(scripted), 0x1F);
        assert!(matches!(link.exchange(BATTERY, &[]), Err(Error::Refused { status: Status::Busy, .. })));
        assert_eq!(link.log().count(), BUSY_ATTEMPTS as usize, "a mouse busy for good is given up on");
    }

    #[test]
    fn a_sleeping_mouse_is_not_asked_five_times() {
        let scripted = Scripted::new(|request| Report::answer_to(request, 0x04, &[]));
        let mut link = Link::new(Box::new(scripted), 0x1F);
        assert!(matches!(link.exchange(BATTERY, &[]), Err(Error::Asleep)));
        assert_eq!(link.log().count(), 1);
    }

    #[test]
    fn the_log_never_grows_past_its_ceiling() {
        let scripted = Scripted::new(|request| Report::answer_to(request, 0x02, &[]));
        let mut link = Link::new(Box::new(scripted), 0x1F);
        for _ in 0..LOG_CAPACITY + 10 {
            link.exchange(BATTERY, &[]).expect("answers");
        }
        assert_eq!(link.log().count(), LOG_CAPACITY);
    }
}
