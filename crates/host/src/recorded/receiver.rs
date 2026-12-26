//! The recorded mouse behind its USB receiver: the 90-byte report of PROTOCOL.md.

use myelin_core::command::{Command, VARSTORE};
use myelin_core::features::{buttons, identity, lighting, power, report_rate, sensitivity};
use myelin_core::report::{crc, Report};
use myelin_core::session::Over;
use myelin_core::transport::Transport;
use myelin_core::{Error, Result};

use super::memory::{Cell, EFFECT_LEN};
use super::{Mouse, Recorded};

const BUSY: u8 = 0x01;
const DONE: u8 = 0x02;
/// *Made up:* that a malformed request is answered so. No such request was ever sent to a mouse.
const FAILED: u8 = 0x03;
const NOT_SUPPORTED: u8 = 0x05;

/// The only profile and layer the app uses.
const PROFILE: u8 = 0x01;
const LAYER: u8 = 0x00;

pub(super) struct Receiver {
    recorded: Recorded,
    /// Which plugging in this connection belongs to.
    plugged: u32,
    transaction_id: u8,
}

impl Receiver {
    pub fn new(recorded: Recorded, plugged: u32, transaction_id: u8) -> Self {
        Self { recorded, plugged, transaction_id }
    }
}

impl Transport for Receiver {
    fn transfer(&mut self, request: &Report) -> Result<Report> {
        let there = |mouse: &Mouse| {
            if mouse.receiver && mouse.plugged == self.plugged {
                Ok(())
            } else {
                Err(Error::Io("the recorded receiver was taken out".into()))
            }
        };
        let bytes = request.bytes();
        let whole = bytes[1] == self.transaction_id && bytes[88] == crc(&bytes);
        self.recorded.exchange(request, Over::Receiver, there, |mouse| match request.command() {
            _ if !whole => (FAILED, Vec::new()),
            command if command.is_read() => read(mouse, command, request.args()),
            command => write(mouse, command, request.args()),
        })
    }
}

/// The status and the arguments of the answer to a read. A busy one carries no value.
fn read(mouse: &mut Mouse, command: Command, args: &[u8]) -> (u8, Vec<u8>) {
    if mouse.trouble.refuses(command) {
        return (NOT_SUPPORTED, Vec::new());
    }
    if mouse.trouble.take_busy_read() {
        return (BUSY, Vec::new());
    }
    let is = |other: Command| command.same_as(other);
    if is(power::BATTERY_READ) {
        return (DONE, vec![0, mouse.memory.next_battery()]);
    }
    // What stands before the value in the answer, and which control or light is asked for.
    let (before, of): (Vec<u8>, u8) = if is(buttons::READ) {
        if (args[0], args[2]) != (PROFILE, LAYER) {
            return (NOT_SUPPORTED, Vec::new());
        }
        (vec![PROFILE, args[1], LAYER], args[1])
    } else if is(lighting::BRIGHTNESS_READ) {
        (vec![VARSTORE, args[1]], args[1])
    } else if is(lighting::EFFECT_READ) {
        // It answers 0 where the store was asked for.
        (vec![0, args[1]], args[1])
    } else if is(sensitivity::DPI_READ) || is(sensitivity::STAGES_READ) {
        (vec![VARSTORE], 0)
    } else {
        (Vec::new(), 0)
    };
    let Some(held) = mouse.memory.get(Cell::at(command, of)) else { return (NOT_SUPPORTED, Vec::new()) };
    let mut answer = [&before[..], held].concat();
    if is(buttons::READ) && matches!(held[0], 0x02 | 0x0A) {
        // For keys and media the mouse says length 1 and gives two bytes.
        answer[before.len() + 1] = 1;
    }
    (DONE, answer)
}

/// The status of the answer to a write, which is stored as PROTOCOL.md lays it out.
fn write(mouse: &mut Mouse, command: Command, args: &[u8]) -> (u8, Vec<u8>) {
    let is = |other: Command| command.same_as(other);
    if mouse.trouble.refuses(command) || is(identity::MODE_WRITE) {
        return (NOT_SUPPORTED, Vec::new());
    }
    let size = usize::from(command.size);
    let exactly = |wanted: Command| size == usize::from(wanted.size);
    // The cell and its new bytes; nothing when the command is malformed.
    let stored: Option<(Cell, Vec<u8>)> = if is(report_rate::WRITE) {
        exactly(report_rate::WRITE).then(|| (Cell::RATE, args[..1].to_vec()))
    } else if is(power::SLEEP_WRITE) {
        exactly(power::SLEEP_WRITE).then(|| (Cell::SLEEP, args[..2].to_vec()))
    } else if is(power::LOW_POWER_WRITE) {
        exactly(power::LOW_POWER_WRITE).then(|| (Cell::LOW_POWER, args[..1].to_vec()))
    } else if is(sensitivity::DPI_WRITE) {
        // The stages do not follow it, nor it them: whether a stages write alone moves it is not known.
        (exactly(sensitivity::DPI_WRITE) && args[0] == VARSTORE).then(|| (Cell::DPI, args[1..5].to_vec()))
    } else if is(sensitivity::STAGES_WRITE) {
        let count = usize::from(args[2]);
        (exactly(sensitivity::STAGES_WRITE) && args[0] == VARSTORE && (1..=5).contains(&count))
            .then(|| (Cell::STAGES, args[1..3 + count * 7].to_vec()))
    } else if is(buttons::WRITE) {
        (exactly(buttons::WRITE) && (args[0], args[2]) == (PROFILE, LAYER))
            .then(|| (Cell::button(args[1]), args[3..10].to_vec()))
    } else if is(lighting::BRIGHTNESS_WRITE) {
        (exactly(lighting::BRIGHTNESS_WRITE) && args[0] == VARSTORE)
            .then(|| (Cell::at(command, args[1]), args[2..3].to_vec()))
    } else if is(lighting::EFFECT) {
        // Each effect has its size: off, spectrum and wave 6, the coloured ones 9; 12 carries all ten bytes.
        let fits = match args[2] {
            0x00 | 0x03 | 0x04 => size == 0x06 || size == 0x0C,
            _ => size == 0x09 || size == 0x0C,
        };
        (fits && args[0] == VARSTORE).then(|| (Cell::at(command, args[1]), args[2..2 + EFFECT_LEN].to_vec()))
    } else {
        return (NOT_SUPPORTED, Vec::new());
    };
    let Some((cell, bytes)) = stored else { return (FAILED, Vec::new()) };
    let busy = mouse.trouble.take_busy_write(command);
    if busy == Some(false) {
        return (BUSY, Vec::new());
    }
    if !mouse.store(cell, bytes) {
        return (NOT_SUPPORTED, Vec::new());
    }
    (if busy.is_some() { BUSY } else { DONE }, args[..size.min(args.len())].to_vec())
}
