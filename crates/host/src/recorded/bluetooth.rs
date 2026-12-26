//! The recorded mouse over Bluetooth: the keys and little-endian payloads of PROTOCOL.md, reached through the core's
//! own translation. What lies below it, the frames of 20 bytes and Windows' link to the service, is not played here.

use myelin_core::bluetooth::{
    is_stages_write, receiver_args, stages_payload, translate, Answer, Request, STAGES_READ, STAGES_WRITE,
};
use myelin_core::command::Command;
use myelin_core::features::{identity, power, sensitivity};
use myelin_core::report::Report;
use myelin_core::session::Over;
use myelin_core::transport::Transport;
use myelin_core::Result;

use super::memory::{Cell, WHEEL};
use super::{Mouse, Recorded};

const DONE: u8 = 0x02;
const FAILED: u8 = 0x03;
const NOT_SUPPORTED: u8 = 0x05;

/// A stages write: active, count, five slots of seven bytes and a final one.
const STAGES_LEN: usize = 38;
/// *Made up:* the bytes of the second action in a button's answer, which must not be taken for the first's.
const OTHER_LAYER: u8 = 0x5A;

pub(super) struct Bluetooth {
    recorded: Recorded,
}

impl Bluetooth {
    pub const fn new(recorded: Recorded) -> Self {
        Self { recorded }
    }
}

impl Transport for Bluetooth {
    /// As the real channel does: a stages write is made from the stages read just before it, and a command the channel
    /// does not know is answered "not supported" with nothing sent.
    fn transfer(&mut self, request: &Report) -> Result<Report> {
        let (command, args) = (request.command(), request.args());
        if is_stages_write(command, args) {
            self.recorded.pause(); // for reading them first
        }
        self.recorded.exchange(
            request,
            Over::Bluetooth,
            |_| Ok(()),
            |mouse| {
                if mouse.trouble.refuses(command) {
                    return (NOT_SUPPORTED, Vec::new());
                }
                let here = if is_stages_write(command, args) {
                    let (_, held) = answer(mouse, STAGES_READ, &[]);
                    stages_payload(args, &held).map(|payload| Request {
                        key: STAGES_WRITE,
                        payload,
                        answer: Answer::Nothing,
                    })
                } else {
                    translate(command, args)
                };
                let Some(here) = here else { return (NOT_SUPPORTED, Vec::new()) };
                let (status, payload) = answer(mouse, here.key, &here.payload);
                (status, receiver_args(here.answer, &payload))
            },
        )
    }
}

/// `[high, low]` pairs as `[low, high]`, and the other way.
fn swapped(bytes: &[u8]) -> Vec<u8> {
    bytes.chunks(2).flat_map(|pair| pair.iter().rev().copied()).collect()
}

/// The mouse's answer to a key and its payload: a status and a payload.
fn answer(mouse: &mut Mouse, key: [u8; 4], payload: &[u8]) -> (u8, Vec<u8>) {
    let held = |mouse: &Mouse, cell: Cell| mouse.memory.get(cell).map(<[u8]>::to_vec).unwrap_or_default();
    let of = |command: Command| Cell::at(command, 0);
    let read = match key {
        [0x05, 0x81, 0x00, 0x01] => vec![mouse.memory.next_battery()],
        [0x05, 0x84, 0x00, 0x00] => swapped(&held(mouse, of(power::SLEEP_READ))),
        [0x05, 0x82, 0x00, 0x00] => held(mouse, Cell::LOW_POWER),
        [0x0B, 0x81, 0x00, 0x00] => [swapped(&held(mouse, of(sensitivity::DPI_READ))), vec![0, 0]].concat(),
        [0x0B, 0x84, 0x01, 0x00] => {
            let stages = held(mouse, Cell::STAGES);
            let mut out = stages[..2].to_vec();
            for stage in stages[2..].chunks(7) {
                out.push(stage[0]);
                out.extend(swapped(&stage[1..5]));
                out.extend_from_slice(&[0, 0]);
            }
            out.pop(); // the last stage comes a byte short
            out
        }
        [0x10, 0x85, 0x01, 0x01] => held(mouse, Cell::BRIGHTNESS),
        [0x10, 0x83, 0x01, WHEEL] => held(mouse, Cell::EFFECT),
        [0x08, 0x84, 0x00, control] => {
            let action = held(mouse, Cell::button(control));
            if action.is_empty() {
                return (FAILED, Vec::new());
            }
            [control, 0].into_iter().chain(action.into_iter().flat_map(|byte| [byte, OTHER_LAYER])).collect()
        }
        [0x00, 0x81, 0x00, 0x00] => [held(mouse, of(identity::FIRMWARE)), vec![5, 0]].concat(),
        [0x01, 0x83, 0x00, 0x00] => held(mouse, Cell::SERIAL),
        [0x01, 0x82, 0x00, 0x00] => held(mouse, of(identity::MODE_READ)),
        _ => return (write(mouse, key, payload), Vec::new()),
    };
    if payload.is_empty() {
        (DONE, read)
    } else {
        (FAILED, Vec::new())
    }
}

fn write(mouse: &mut Mouse, key: [u8; 4], payload: &[u8]) -> u8 {
    let (cell, length, bytes) = match key {
        [0x05, 0x04, 0x00, 0x00] => (Cell::SLEEP, 2, swapped(payload)),
        [0x05, 0x02, 0x00, 0x00] => (Cell::LOW_POWER, 1, payload.to_vec()),
        [0x0B, 0x01, 0x00, 0x00] => (Cell::DPI, 6, swapped(payload.get(..4).unwrap_or_default())),
        [0x0B, 0x04, 0x01, 0x00] => {
            let count = usize::from(payload.get(1).copied().unwrap_or_default());
            let mut stages = payload.get(..2).unwrap_or_default().to_vec();
            for slot in payload.get(2..).unwrap_or_default().chunks_exact(7).take(count) {
                stages.push(slot[0]);
                stages.extend(swapped(&slot[1..5]));
                stages.extend_from_slice(&[0, 0]);
            }
            (Cell::STAGES, STAGES_LEN, stages)
        }
        [0x10, 0x05, 0x01, 0x00] => (Cell::BRIGHTNESS, 1, payload.to_vec()),
        [0x10, 0x03, 0x01, WHEEL] => (Cell::EFFECT, 10, payload.to_vec()),
        [0x08, 0x04, 0x01, control] if payload.get(..3) == Some(&[0x01, control, 0x00]) => {
            (Cell::button(control), 10, payload[3..].to_vec())
        }
        _ => return NOT_SUPPORTED,
    };
    if payload.len() == length && mouse.store(cell, bytes) {
        DONE
    } else {
        FAILED
    }
}
