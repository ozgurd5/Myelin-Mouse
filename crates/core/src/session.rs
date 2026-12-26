//! A connected mouse: its description, its features and the one link to it. Every write goes through the write
//! guard here (ARCHITECTURE.md, section 6); nothing else in the crate can send one.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::backup::{self, Backup};
use crate::command::Command;
use crate::error::{Code, Error, Result};
use crate::feature::{Feature, Registry, SettingSpec};
use crate::features::identity;
use crate::mouse::{self, Header, MouseFile};
use crate::report::{Report, Status};
use crate::transport::{self, Exchange, HidTransport, Link, LogEntry};
use crate::value::Value;

/// How many times a write answered busy and not kept is sent in all, and the pause before each new send.
const BUSY_WRITE_SENDS: u32 = 4;
const BUSY_WRITE_PAUSE: std::time::Duration = std::time::Duration::from_millis(150);

/// What a write achieved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    /// Read back and equal to what was written. `before` is what the mouse held, for Undo.
    Confirmed { before: Option<Value>, after: Value },
    /// Written; the mouse cannot report it back.
    Sent { before: Option<Value> },
}

/// How the development fault switch makes the next write fail.
#[cfg(feature = "dev-faults")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Unreachable,
    Refused,
}

pub struct Session {
    file: String,
    header: Header,
    features: Vec<Box<dyn Feature>>,
    link: Link,
    over: Over,
    backup_dir: Option<PathBuf>,
    backed_up: bool,
    /// The backup taken before this session's first write: what "Undo all changes" puts back.
    taken: Option<Backup>,
    #[cfg(feature = "dev-faults")]
    fail_next: Option<Fault>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").field("file", &self.file).finish_non_exhaustive()
    }
}

/// Lets features read and nothing else: a write command is refused before it reaches the link.
struct ReadOnly<'a>(&'a mut Link);

impl Exchange for ReadOnly<'_> {
    fn exchange(&mut self, command: Command, args: &[u8]) -> Result<Report> {
        if !command.is_read() {
            return Err(Error::Forbidden(format!("{command} is a write, asked for while reading")));
        }
        self.0.exchange(command, args)
    }
}

/// Commands no plan may contain, whatever their arguments.
fn forbidden(command: Command) -> bool {
    // The device mode: 0x03 stops the physical DPI button working on this model (PROTOCOL.md).
    command.same_as(identity::MODE_WRITE)
}

/// Why there is no backup when a setting could not be read for it. A mouse that stopped answering is told as such, as
/// at any other moment of a write; an answer that is of no use leaves the backup incomplete.
fn not_backed_up(setting: &str, error: Error) -> Error {
    match error.code() {
        Code::Asleep | Code::Io | Code::NoMouse => error,
        _ => Error::BackupFailed(format!("{setting}: {error}")),
    }
}

/// How the session reaches the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    Receiver,
    /// The mouse's Bluetooth channel (`crate::bluetooth`), which reaches only the settings its file lists.
    Bluetooth,
}

impl Over {
    /// The name the interface shows, as a mouse file's `connections` lists it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Receiver => "receiver",
            Self::Bluetooth => "bluetooth",
        }
    }
}

impl Session {
    /// Finds the first attached mouse this build describes and opens its control interface, confirmed by reading the
    /// firmware version (a read: harmless on an interface that turns out to be the wrong one). Through a receiver
    /// first; then over Bluetooth, for a mouse whose file describes its channel there, confirmed by reading its serial.
    pub fn connect(registry: &Registry) -> Result<Self> {
        let files = mouse::embedded()?;
        let mut vendors: Vec<u16> = files.iter().map(|f| f.header.vendor_id).collect();
        vendors.sort_unstable();
        vendors.dedup();
        let mut last = Error::NoMouse;
        for vendor in vendors {
            let candidates = match transport::candidates(vendor) {
                Ok(candidates) => candidates,
                // The list of HID devices could not be taken: the mouse may still answer over Bluetooth.
                Err(error) => {
                    last = error;
                    continue;
                }
            };
            for candidate in candidates {
                let Some(file) = files.iter().find(|f| {
                    f.header.product_id == candidate.product_id && f.header.control_interface == candidate.interface
                }) else {
                    continue;
                };
                let attempt = HidTransport::open(&candidate).and_then(|hid| {
                    let mut link = Link::new(Box::new(hid), file.header.transaction_id);
                    link.exchange(identity::FIRMWARE, &[])?;
                    Self::with_link(file.clone(), registry, link)
                });
                match attempt {
                    Ok(session) => return Ok(session),
                    // A sleeping mouse says so on every interface; keep the most telling reason.
                    Err(error) => {
                        if !matches!(last, Error::Asleep) {
                            last = error;
                        }
                    }
                }
            }
        }
        #[cfg(windows)]
        for file in &files {
            let Some(bluetooth) = &file.header.bluetooth else { continue };
            let attempt = crate::bluetooth::windows::GattTransport::open(bluetooth.vendor_id, bluetooth.product_id)
                .and_then(|transport| {
                    let Some(transport) = transport else { return Err(Error::NoMouse) };
                    let mut link = Link::new(Box::new(transport), file.header.transaction_id);
                    link.exchange(identity::SERIAL, &[])?;
                    Self::with_link_over(file.clone(), registry, link, Over::Bluetooth)
                });
            match attempt {
                Ok(session) => return Ok(session),
                // Windows knows no such mouse over Bluetooth: the receiver's answer stands.
                Err(Error::NoMouse) => {}
                // Windows will not open the service yet (a program let it go moments ago): the mouse is there, so
                // this says more than a receiver whose mouse is away, and a caller may wait it out.
                Err(error @ Error::OpenFailed(_)) => last = error,
                // Paired but not answering: asleep or switched off, unless the receiver said more.
                Err(error) => {
                    if matches!(last, Error::NoMouse) {
                        last = error;
                    }
                }
            }
        }
        Err(last)
    }

    /// A session over a link already open, through a receiver or a cable; used by `connect`, and by tests with a
    /// scripted transport.
    pub fn with_link(file: MouseFile, registry: &Registry, link: Link) -> Result<Self> {
        Self::with_link_over(file, registry, link, Over::Receiver)
    }

    /// A session over a link already open, which reaches the settings `over` does.
    pub fn with_link_over(file: MouseFile, registry: &Registry, link: Link, over: Over) -> Result<Self> {
        let features = registry.build(&file.file, &file.header, &file.tables)?;
        Ok(Self {
            file: file.file,
            header: file.header,
            features,
            link,
            over,
            backup_dir: None,
            backed_up: false,
            taken: None,
            #[cfg(feature = "dev-faults")]
            fail_next: None,
        })
    }

    #[must_use]
    pub const fn header(&self) -> &Header {
        &self.header
    }

    #[must_use]
    pub fn file(&self) -> &str {
        &self.file
    }

    #[must_use]
    pub fn settings(&self) -> Vec<SettingSpec> {
        self.features.iter().flat_map(|f| f.settings()).collect()
    }

    #[must_use]
    pub const fn over(&self) -> Over {
        self.over
    }

    /// The connection's name for the interface: "bluetooth", or, for the USB channel, "cable" when the mouse file lists
    /// a cable and no receiver.
    #[must_use]
    pub fn connection(&self) -> &'static str {
        let lists = |name: &str| self.header.connections.iter().any(|c| c == name);
        match self.over {
            Over::Receiver if lists("cable") && !lists("receiver") => "cable",
            over => over.name(),
        }
    }

    /// Whether this connection reaches a setting: through a receiver every one; over Bluetooth those the mouse file
    /// lists.
    #[must_use]
    pub fn reaches(&self, setting: &str) -> bool {
        match (self.over, &self.header.bluetooth) {
            (Over::Receiver, _) => true,
            (Over::Bluetooth, Some(bluetooth)) => bluetooth.settings.iter().any(|s| s == setting),
            (Over::Bluetooth, None) => false,
        }
    }

    /// The settings this connection does not reach; the interface shows them as reached only through the receiver.
    #[must_use]
    pub fn unreachable(&self) -> Vec<String> {
        self.settings().into_iter().map(|s| s.id).filter(|id| !self.reaches(id)).collect()
    }

    fn check_reach(&self, setting: &str) -> Result<()> {
        if self.reaches(setting) {
            Ok(())
        } else {
            Err(Error::Forbidden(format!("{setting} is reached only through the receiver")))
        }
    }

    fn find(&self, setting: &str) -> Result<(usize, SettingSpec)> {
        self.features
            .iter()
            .enumerate()
            .find_map(|(i, f)| f.settings().into_iter().find(|s| s.id == setting).map(|s| (i, s)))
            .ok_or_else(|| Error::Internal(format!("{} has no setting {setting}", self.header.name)))
    }

    pub fn read(&mut self, setting: &str) -> Result<Value> {
        self.check_reach(setting)?;
        let (index, spec) = self.find(setting)?;
        if !spec.readable {
            return Err(Error::Internal(format!("{setting} cannot be read from the mouse")));
        }
        self.features[index].read(&mut ReadOnly(&mut self.link), setting)
    }

    /// Every readable setting this connection reaches, each with its own result, in the order the features list them.
    pub fn read_all(&mut self) -> Vec<(String, Result<Value>)> {
        let ids: Vec<String> =
            self.settings().into_iter().filter(|s| s.readable && self.reaches(&s.id)).map(|s| s.id).collect();
        ids.into_iter()
            .map(|id| {
                let value = self.read(&id);
                (id, value)
            })
            .collect()
    }

    /// Where session backups are written. No write happens until one is set.
    pub fn set_backup_dir(&mut self, dir: impl Into<PathBuf>) {
        self.backup_dir = Some(dir.into());
    }

    /// Reads every restorable setting this connection reaches and saves it; returns the backup and its file. Over
    /// Bluetooth that is fewer settings than through the receiver.
    pub fn backup(&mut self) -> Result<(Backup, PathBuf)> {
        let dir = self.backup_dir.clone().ok_or_else(|| Error::BackupFailed("no backup folder is set".into()))?;
        let backup = self.take_backup()?;
        let path = backup::save(&backup, &dir).map_err(|e| Error::BackupFailed(e.to_string()))?;
        if !self.backed_up {
            self.taken = Some(backup.clone());
        }
        self.backed_up = true;
        Ok((backup, path))
    }

    /// The backup taken before this session's first write, once there has been one.
    #[must_use]
    pub const fn session_backup(&self) -> Option<&Backup> {
        self.taken.as_ref()
    }

    fn take_backup(&mut self) -> Result<Backup> {
        let identity = self.read(identity::SETTING).map_err(|e| not_backed_up(identity::SETTING, e))?;
        let Value::Identity(identity) = identity else {
            return Err(Error::Internal("identity is not an identity".into()));
        };
        let mut specs: Vec<SettingSpec> =
            self.settings().into_iter().filter(|s| s.restorable && s.readable && self.reaches(&s.id)).collect();
        specs.sort_by_key(|s| s.restore_order);
        let mut settings = Vec::new();
        for spec in specs {
            let value = self.read(&spec.id).map_err(|e| not_backed_up(&spec.id, e))?;
            settings.push((spec.id, value));
        }
        Ok(Backup::new(&self.header, identity, settings))
    }

    /// Changes a setting the interface may change, to a value it offers.
    pub fn write(&mut self, setting: &str, value: &Value) -> Result<Outcome> {
        self.guarded_write(setting, value, false)
    }

    /// Writes back a value the mouse held before (Undo, a repair), through the same guard. A value the interface
    /// does not offer, left by other software, goes back as well.
    pub fn put_back(&mut self, setting: &str, value: &Value) -> Result<Outcome> {
        self.guarded_write(setting, value, true)
    }

    /// Puts back every setting of a backup of this mouse, in restore order, each through the guard. With
    /// `only_changed`, a setting already holding its backed-up value is left alone. A setting this connection does not
    /// reach, or this build does not know, gets its own error and the others are still put back.
    pub fn restore(&mut self, backup: &Backup, only_changed: bool) -> Result<Vec<(String, Result<Option<Outcome>>)>> {
        let Value::Identity(identity) = self.read(identity::SETTING)? else {
            return Err(Error::Internal("identity is not an identity".into()));
        };
        if backup.vendor_id != self.header.vendor_id
            || backup.product_id != self.header.product_id
            || backup.serial != identity.serial
        {
            return Err(Error::Forbidden(format!(
                "the backup is of another mouse ({} {})",
                backup.mouse, backup.serial
            )));
        }
        let mut order: Vec<(u8, String, Value)> = Vec::new();
        let mut results = Vec::new();
        for (id, value) in &backup.settings {
            match self.find(id) {
                Ok((_, spec)) => order.push((spec.restore_order, id.clone(), value.clone())),
                Err(error) => results.push((id.clone(), Err(error))),
            }
        }
        order.sort_by_key(|(rank, _, _)| *rank);
        for (_, id, value) in order {
            let result = if only_changed && self.read(&id).ok().as_ref() == Some(&value) {
                Ok(None)
            } else {
                self.put_back(&id, &value).map(Some)
            };
            results.push((id, result));
        }
        Ok(results)
    }

    /// `putting_back`: the value is one the mouse held, so the limits of what the interface offers do not apply.
    fn guarded_write(&mut self, setting: &str, value: &Value, putting_back: bool) -> Result<Outcome> {
        self.check_reach(setting)?;
        let (index, spec) = self.find(setting)?;
        if !(spec.writable || (putting_back && spec.restorable)) {
            return Err(Error::Forbidden(format!("{setting} cannot be changed")));
        }
        if !self.backed_up {
            self.backup()?;
        }
        let before = if spec.readable { Some(self.read(setting)?) } else { None };
        let feature = &self.features[index];
        let plan = if putting_back {
            feature.plan_put_back(setting, before.as_ref(), value)?
        } else {
            feature.plan_write(setting, before.as_ref(), value)?
        };
        let declared = feature.writes();
        for step in &plan.steps {
            if step.command.is_read() || forbidden(step.command) || !declared.iter().any(|c| c.same_as(step.command)) {
                return Err(Error::Forbidden(format!("{} may not send {}", feature.name(), step.command)));
            }
        }
        #[cfg(feature = "dev-faults")]
        if let Some(fault) = self.fail_next.take() {
            return Err(match fault {
                Fault::Unreachable => Error::Asleep,
                Fault::Refused => {
                    Error::Refused { command: "(dev fault)".into(), status: crate::report::Status::Failed }
                }
            });
        }
        // A write answered busy is often kept, but not always: while the mouse still stores an earlier write it can
        // answer busy and drop this one (PROTOCOL.md, status codes). Only then is the same plan sent again, after a
        // pause; every write is a whole value, so sending it again is the same write. A plan may also have moved another
        // setting (`WritePlan::also`), whose step may be the one dropped; dropped to the end, the write has failed,
        // though the setting itself was kept. One that cannot be read back is sent until it is not answered busy, since
        // nothing else can tell whether it was kept.
        let mut sends = 0;
        loop {
            sends += 1;
            let mut busy = None;
            for step in &plan.steps {
                if self.link.exchange(step.command, &step.args)?.status() == Status::Busy {
                    busy = Some(step.command);
                }
            }
            let may_send_again = busy.is_some() && sends < BUSY_WRITE_SENDS;
            if !spec.readable {
                if may_send_again {
                    std::thread::sleep(BUSY_WRITE_PAUSE);
                    continue;
                }
                return Ok(Outcome::Sent { before });
            }
            let after = self.read(setting)?;
            if &after == value {
                let dropped = busy
                    .filter(|_| plan.also.iter().any(|(id, wanted)| self.read(id).is_ok_and(|held| held != *wanted)));
                match dropped {
                    None => return Ok(Outcome::Confirmed { before, after }),
                    Some(command) if !may_send_again => {
                        return Err(Error::Refused { command: command.to_string(), status: Status::Busy });
                    }
                    Some(_) => {}
                }
            } else if !may_send_again {
                return Err(Error::ReadbackDiffers {
                    setting: setting.to_owned(),
                    wanted: serde_json::to_string(value).unwrap_or_default(),
                    actual: serde_json::to_string(&after).unwrap_or_default(),
                });
            }
            std::thread::sleep(BUSY_WRITE_PAUSE);
        }
    }

    /// Development builds only: the next write fails inside the guard, before anything is sent.
    #[cfg(feature = "dev-faults")]
    pub fn fail_next_write(&mut self, fault: Fault) {
        self.fail_next = Some(fault);
    }

    pub fn log(&self) -> impl Iterator<Item = &LogEntry> {
        self.link.log()
    }

    pub fn clear_log(&mut self) {
        self.link.clear_log();
    }

    #[must_use]
    pub fn backup_dir(&self) -> Option<&Path> {
        self.backup_dir.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::{power, report_rate};
    use crate::testing::Scripted;

    #[test]
    fn a_link_over_bluetooth_reaches_only_what_the_mouse_file_lists() {
        let file = mouse::embedded()
            .expect("the mouse files parse")
            .into_iter()
            .find(|f| f.header.product_id == 0x00B9)
            .expect("the verified mouse has a file");
        let scripted = Scripted::new(|request| Report::answer_to(request, 0x05, &[]));
        let sent = scripted.sent();
        let link = Link::new(Box::new(scripted), file.header.transaction_id);
        let mut session = Session::with_link_over(file.clone(), &Registry::standard(), link, Over::Bluetooth)
            .expect("the mouse builds");
        assert_eq!((session.over(), session.connection()), (Over::Bluetooth, "bluetooth"));
        assert_eq!(session.unreachable(), [report_rate::SETTING]);
        assert!(session.reaches(power::SLEEP));
        let refused = session.write(report_rate::SETTING, &Value::Number(500)).expect_err("the receiver's alone");
        assert!(matches!(refused, Error::Forbidden(_)), "{refused}");
        assert!(sent.lock().expect("not poisoned").is_empty(), "refused before anything was sent");

        let quiet = Link::new(Box::new(Scripted::new(|request| Report::answer_to(request, 0x05, &[]))), 0x1F);
        let session = Session::with_link(file, &Registry::standard(), quiet).expect("the mouse builds");
        assert_eq!((session.over(), session.unreachable().len()), (Over::Receiver, 0));
    }
}
