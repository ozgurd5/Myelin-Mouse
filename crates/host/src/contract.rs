//! What the worker tells: events, and the snapshot they keep up to date.

use std::collections::BTreeMap;

use myelin_core::transport::LogEntry;
use myelin_core::{Code, SettingSpec, Value};

use crate::memory::Lighting;

/// News from the worker, in the order things happened. The snapshot already holds what an event tells.
#[derive(Debug, Clone)]
pub enum Event {
    Connection(Connection),
    Mouse(MouseInfo),
    Value(ValueRead),
    Battery(Battery),
    /// What Myelin Mouse remembers of the mouse's lighting changed: all of it.
    Lighting(Lighting),
    Write(WriteEvent),
    /// The Undo with this ticket did nothing, as its change is no longer remembered: it was made to another mouse, or
    /// fifty others came after it. Which setting it was about is forgotten with it.
    UndoForgotten(u32),
    /// "Undo all changes" finished: what was put back and what failed.
    UndoAll(UndoAllEvent),
    /// The mouse woke on Bluetooth having lost settings, and Myelin Mouse wrote them back.
    Repaired(RepairEvent),
    /// New exchanges with the mouse, told only while Diagnostics is open.
    Diagnostics(Vec<LogEntry>),
}

/// What "Undo all changes" would do: every setting that differs from the backup taken before the first write since
/// the app started.
#[derive(Debug, Clone, PartialEq)]
pub struct UndoPreview {
    /// When the backup was taken: UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub taken_at: String,
    pub changes: Vec<Change>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub setting: String,
    /// What the mouse holds now, if known.
    pub now: Option<Value>,
    /// What it held then, which Undo all writes back.
    pub then: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UndoAllEvent {
    /// What `undo_all` returned.
    pub ticket: u32,
    /// The settings put back.
    pub restored: Vec<String>,
    pub failed: Vec<UndoFailure>,
}

/// A mouse that fell asleep on Bluetooth while it was still storing a write loses a group of its settings to the
/// factory's (PROTOCOL.md): once it answers again, Myelin Mouse writes back what it held before.
#[derive(Debug, Clone, PartialEq)]
pub struct RepairEvent {
    /// The settings written back.
    pub restored: Vec<String>,
    pub failed: Vec<UndoFailure>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UndoFailure {
    /// Empty when the whole undo could not start (the mouse not answering, another mouse).
    pub setting: String,
    pub code: Code,
    pub detail: String,
}

/// The progress of one write (PRODUCT.md, writing a setting). `ticket` is what `set` or `undo` returned.
#[derive(Debug, Clone, PartialEq)]
pub struct WriteEvent {
    pub ticket: u32,
    pub setting: String,
    /// The value asked for.
    pub value: Value,
    /// Whether this write is the Undo of an earlier one ("back to" instead of "set to").
    pub undo: bool,
    pub phase: WritePhase,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WritePhase {
    Writing,
    /// Read back and equal to what was written. `before` is what Undo writes back.
    Confirmed {
        before: Option<Value>,
        after: Value,
    },
    /// Written, but the mouse cannot report it back. No setting of the verified mouse is like this.
    Sent {
        before: Option<Value>,
    },
    /// Not changed, or not as asked. `value_now` is what the mouse holds, read again after the failure.
    Failed {
        code: Code,
        detail: String,
        value_now: Option<Value>,
    },
}

/// The connection states of PRODUCT.md.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Connection {
    /// On start, until the first answer.
    Looking,
    Ready,
    NoMouse,
    /// The receiver answers but the mouse does not.
    Asleep,
    /// Nothing is sent to the mouse while Synapse runs.
    SynapseRunning,
    /// The mouse stopped answering during use; the last values stay on screen.
    Lost,
}

/// Everything known now.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub connection: Connection,
    /// The mouse found, or the one last found while the state is `Lost`.
    pub mouse: Option<MouseInfo>,
    /// Every setting read so far, by setting id.
    pub values: BTreeMap<String, Value>,
    pub battery: Option<Battery>,
    /// What Myelin Mouse remembers of the mouse's lighting, by effect setting id: the mouse holds one effect.
    pub lighting: Lighting,
    /// The mice this build knows, for the "No mouse" state.
    pub supported: Vec<SupportedMouse>,
}

/// The mouse and what it can do, from its description file.
#[derive(Debug, Clone, PartialEq)]
pub struct MouseInfo {
    pub name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    /// How it is connected: "receiver", "cable" or "bluetooth".
    pub connection: String,
    /// Myelin Mouse's own drawing of the mouse (SVG text), if the build has one.
    pub drawing: Option<String>,
    pub settings: Vec<SettingSpec>,
    /// The settings this connection does not reach: shown, but changed only through the receiver.
    pub unreachable: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    pub percent: u8,
    /// When it was read, in milliseconds since 1970, UTC.
    pub at_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SupportedMouse {
    pub name: String,
    pub vendor_id: u16,
    pub product_id: u16,
}

/// A setting and the value just read from the mouse.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueRead {
    pub setting: String,
    pub value: Value,
}

impl Snapshot {
    pub fn looking(supported: Vec<SupportedMouse>) -> Self {
        Self {
            connection: Connection::Looking,
            mouse: None,
            values: BTreeMap::new(),
            battery: None,
            lighting: Lighting::new(),
            supported,
        }
    }
}
