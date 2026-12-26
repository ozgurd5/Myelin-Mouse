//! The mouse's Bluetooth channel (PROTOCOL.md, the Bluetooth channel): Razer's own Bluetooth LE service, which takes a
//! 4-byte key and a payload instead of the 90-byte report.
//!
//! It is a [`Transport`](crate::transport::Transport) like the receiver's: it takes the same requests, translates each
//! command it knows into its Bluetooth key and payload, and gives the answer back as the receiver would, so features,
//! the retry policy, the log and the write guard work unchanged. Only commands verified on this channel are
//! translated; any other answers "not supported" without anything being sent, the device mode write among them.
//!
//! This module holds the translation, which every platform can test; `windows` holds the link to the service.

#[cfg(windows)]
pub mod windows;

use crate::command::{Command, VARSTORE};
use crate::features::{buttons, identity, lighting, power, sensitivity};

/// A request on the Bluetooth channel: its key and payload, and how its answer becomes the receiver's arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub key: [u8; 4],
    pub payload: Vec<u8>,
    pub answer: Answer,
}

/// What the payload of an answer carries, so it can be laid out as the receiver's arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Nothing: the answer to a write.
    Nothing,
    /// The payload as it is (the serial, the device mode).
    Same,
    /// One byte, 0–255, that the receiver gives second.
    Battery,
    /// A u16 little-endian that the receiver gives big-endian.
    Seconds,
    /// One byte that the receiver gives first.
    Level,
    /// The brightness byte, that the receiver gives after the store and the LED.
    Brightness,
    /// The effect's ten bytes, that the receiver gives after the store and the LED.
    Effect,
    /// `[x, y]` little-endian, then two bytes, that the receiver gives big-endian after the store.
    Dpi,
    /// `[active, count]` then seven bytes per stage, little-endian; the receiver's are big-endian after the store.
    Stages,
    /// `[control, layer]` then two 7-byte actions interleaved byte by byte, the default layer's first; the receiver
    /// gives `[profile, control, layer]` and the default layer's action.
    Button,
}

/// The DPI stages read; also read before a stages write, which carries every stage slot (PROTOCOL.md).
pub const STAGES_READ: [u8; 4] = [0x0B, 0x84, 0x01, 0x00];
pub const STAGES_WRITE: [u8; 4] = [0x0B, 0x04, 0x01, 0x00];
/// Stage slots in a stages write, whatever the count.
const SLOTS: usize = 5;
const STAGE_LEN: usize = 7;
/// The stages write: `[active, count]`, every slot, then a final byte.
const STAGES_WRITE_LEN: usize = 2 + SLOTS * STAGE_LEN + 1;
/// The wheel's LED, the only one this channel is known to reach.
const WHEEL: u8 = 0x01;
/// The only button profile and layer this channel is known to reach: profile 1, the default layer.
const PROFILE: u8 = 0x01;
const DEFAULT_LAYER: u8 = 0x00;
/// A button action, and the effect payload, on this channel: always this many bytes.
const BUTTON_WRITE_LEN: usize = 10;
const EFFECT_LEN: usize = 10;

const fn read(key: [u8; 4], answer: Answer) -> Option<Request> {
    Some(Request { key, payload: Vec::new(), answer })
}

fn write(key: [u8; 4], payload: Vec<u8>) -> Option<Request> {
    Some(Request { key, payload, answer: Answer::Nothing })
}

/// The Bluetooth request for a receiver command, or `None` when the channel has no verified equivalent. A stages
/// write is not translated here: it needs the stages read first ([`stages_payload`]).
#[must_use]
pub fn translate(command: Command, args: &[u8]) -> Option<Request> {
    let arg = |i: usize| args.get(i).copied().unwrap_or(0);
    let is = |other: Command| command.same_as(other);
    if is(power::BATTERY_READ) {
        read([0x05, 0x81, 0x00, 0x01], Answer::Battery)
    } else if is(power::SLEEP_READ) {
        read([0x05, 0x84, 0x00, 0x00], Answer::Seconds)
    } else if is(power::SLEEP_WRITE) {
        write([0x05, 0x04, 0x00, 0x00], vec![arg(1), arg(0)])
    } else if is(power::LOW_POWER_READ) {
        read([0x05, 0x82, 0x00, 0x00], Answer::Level)
    } else if is(power::LOW_POWER_WRITE) {
        write([0x05, 0x02, 0x00, 0x00], vec![arg(0)])
    } else if is(sensitivity::DPI_READ) && arg(0) == VARSTORE {
        read([0x0B, 0x81, 0x00, 0x00], Answer::Dpi)
    } else if is(sensitivity::DPI_WRITE) && arg(0) == VARSTORE {
        write([0x0B, 0x01, 0x00, 0x00], vec![arg(2), arg(1), arg(4), arg(3), 0x00, 0x00])
    } else if is(sensitivity::STAGES_READ) && arg(0) == VARSTORE {
        read(STAGES_READ, Answer::Stages)
    } else if is(lighting::BRIGHTNESS_READ) && arg(0) == VARSTORE && arg(1) == WHEEL {
        read([0x10, 0x85, 0x01, 0x01], Answer::Brightness)
    } else if is(lighting::BRIGHTNESS_WRITE) && arg(0) == VARSTORE && arg(1) == WHEEL {
        write([0x10, 0x05, 0x01, 0x00], vec![arg(2)])
    } else if is(lighting::EFFECT_READ) && arg(0) == VARSTORE && arg(1) == WHEEL {
        read([0x10, 0x83, VARSTORE, WHEEL], Answer::Effect)
    } else if is(lighting::EFFECT) && arg(0) == VARSTORE && arg(1) == WHEEL {
        // The receiver's effect bytes after the store and the LED, ten of them (the rest of a report is zeros).
        write([0x10, 0x03, VARSTORE, WHEEL], (2..2 + EFFECT_LEN).map(arg).collect())
    } else if is(buttons::READ) && arg(0) == PROFILE && arg(2) == DEFAULT_LAYER {
        read([0x08, 0x84, 0x00, arg(1)], Answer::Button)
    } else if is(buttons::WRITE) && arg(0) == PROFILE && arg(2) == DEFAULT_LAYER {
        // The receiver's arguments as they are, `[profile, control, layer, type, length, params…]`, ten bytes.
        write([0x08, 0x04, PROFILE, arg(1)], (0..BUTTON_WRITE_LEN).map(arg).collect())
    } else if is(identity::FIRMWARE) {
        read([0x00, 0x81, 0x00, 0x00], Answer::Same)
    } else if is(identity::SERIAL) {
        read([0x01, 0x83, 0x00, 0x00], Answer::Same)
    } else if is(identity::MODE_READ) {
        read([0x01, 0x82, 0x00, 0x00], Answer::Same)
    } else {
        None
    }
}

/// Whether a receiver command is a stages write, which [`stages_payload`] builds.
#[must_use]
pub fn is_stages_write(command: Command, args: &[u8]) -> bool {
    command.same_as(sensitivity::STAGES_WRITE) && args.first() == Some(&VARSTORE)
}

/// The payload of a stages write, from the receiver's arguments (`[store, active, count]`, then seven bytes per stage,
/// big-endian) and the stages read just before it. Every slot is written: the stages given; then each slot past them
/// as the mouse holds it, or, when the mouse does not report that slot (it reports only as many as it holds), the last
/// stage given, so no slot ever holds 0 DPI; then the last slot's final byte as read, or 0, and a final 0 (PROTOCOL.md).
/// `None` when the read does not look like the mouse's stages: a write is never built from a malformed read.
#[must_use]
pub fn stages_payload(args: &[u8], read: &[u8]) -> Option<Vec<u8>> {
    let (active, count) = (*args.get(1)?, usize::from(*args.get(2)?));
    if count == 0 || count > SLOTS || active == 0 || usize::from(active) > count || args.len() < 3 + count * STAGE_LEN {
        return None;
    }
    // The read: `[active, held]`, then the held slots, seven bytes each; the last one may come a byte short.
    let held = usize::from(*read.get(1)?);
    if held == 0 || held > SLOTS || read.len() + 1 < 2 + held * STAGE_LEN {
        return None;
    }
    if (0..held).any(|slot| usize::from(read[2 + slot * STAGE_LEN]) != slot + 1) {
        return None;
    }
    let stage = |i: usize| &args[3 + i * STAGE_LEN..3 + (i + 1) * STAGE_LEN];
    // X and Y little-endian, from the receiver's big-endian stage.
    let le = |s: &[u8]| [s[2], s[1], s[4], s[3]];
    let mut out = vec![0u8; STAGES_WRITE_LEN];
    out[0] = active;
    out[1] = count as u8;
    for slot in 0..SLOTS {
        let at = 2 + slot * STAGE_LEN;
        out[at] = slot as u8 + 1;
        if slot < count {
            out[at + 1..at + 5].copy_from_slice(&le(stage(slot)));
        } else if slot < held {
            let end = (at + STAGE_LEN).min(read.len());
            out[at..end].copy_from_slice(&read[at..end]);
        } else {
            out[at + 1..at + 5].copy_from_slice(&le(stage(count - 1)));
        }
    }
    if held == SLOTS {
        if let Some(&last) = read.get(2 + SLOTS * STAGE_LEN - 1) {
            out[2 + SLOTS * STAGE_LEN - 1] = last;
        }
    }
    Some(out)
}

/// The answer's payload laid out as the receiver's arguments.
#[must_use]
pub fn receiver_args(answer: Answer, payload: &[u8]) -> Vec<u8> {
    let at = |i: usize| payload.get(i).copied().unwrap_or(0);
    match answer {
        Answer::Nothing => Vec::new(),
        Answer::Same => payload.to_vec(),
        Answer::Battery => vec![0x00, at(0)],
        Answer::Seconds => vec![at(1), at(0)],
        Answer::Level => vec![at(0)],
        Answer::Brightness => vec![VARSTORE, WHEEL, at(0)],
        Answer::Effect => [VARSTORE, WHEEL].into_iter().chain((0..EFFECT_LEN).map(at)).collect(),
        Answer::Dpi => vec![VARSTORE, at(1), at(0), at(3), at(2), 0x00, 0x00],
        Answer::Button => {
            let mut out = vec![PROFILE, at(0), at(1)];
            out.extend((0..7).map(|i| at(2 + 2 * i)));
            out
        }
        Answer::Stages => {
            let count = usize::from(at(1));
            let mut out = vec![VARSTORE, at(0), at(1)];
            for stage in 0..count.min(SLOTS) {
                let b = 2 + stage * STAGE_LEN;
                out.extend_from_slice(&[at(b), at(b + 2), at(b + 1), at(b + 4), at(b + 3), 0x00, 0x00]);
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stages read on the mouse: stage 3 of 5 active, 400, 800, 1600, 3200 and 6400 DPI.
    const READ: [u8; 36] = [
        0x03, 0x05, 0x01, 0x90, 0x01, 0x90, 0x01, 0x00, 0x00, 0x02, 0x20, 0x03, 0x20, 0x03, 0x00, 0x00, 0x03, 0x40,
        0x06, 0x40, 0x06, 0x00, 0x00, 0x04, 0x80, 0x0C, 0x80, 0x0C, 0x00, 0x00, 0x05, 0x00, 0x19, 0x00, 0x19, 0x00,
    ];

    fn receiver_stages(active: u8, dpis: &[u16]) -> Vec<u8> {
        let mut args = vec![VARSTORE, active, dpis.len() as u8];
        for (i, dpi) in dpis.iter().enumerate() {
            let [h, l] = dpi.to_be_bytes();
            args.extend_from_slice(&[i as u8 + 1, h, l, h, l, 0, 0]);
        }
        args
    }

    #[test]
    fn the_stages_read_becomes_the_receiver_s_layout() {
        assert_eq!(receiver_args(Answer::Stages, &READ), receiver_stages(3, &[400, 800, 1600, 3200, 6400]));
    }

    #[test]
    fn writing_back_the_stages_read_gives_the_write_proved_on_the_mouse() {
        let payload = stages_payload(&receiver_stages(3, &[400, 800, 1600, 3200, 6400]), &READ).expect("valid");
        let mut proved = READ.to_vec();
        proved.extend_from_slice(&[0x00, 0x00]);
        assert_eq!(payload, proved, "the 38 bytes written back to the mouse");
    }

    #[test]
    fn fewer_stages_keep_the_slots_past_them_as_the_mouse_holds_them() {
        let payload = stages_payload(&receiver_stages(1, &[500, 900]), &READ).expect("valid");
        assert_eq!(&payload[..2], &[0x01, 0x02]);
        assert_eq!(&payload[2..9], &[0x01, 0xF4, 0x01, 0xF4, 0x01, 0x00, 0x00]);
        assert_eq!(&payload[9..16], &[0x02, 0x84, 0x03, 0x84, 0x03, 0x00, 0x00]);
        assert_eq!(&payload[16..36], &READ[16..36]);
        assert_eq!(payload.len(), 38);
    }

    #[test]
    fn going_back_to_five_stages_from_four_needs_no_fifth_slot_from_the_mouse() {
        // Holding four stages, the mouse reports four slots, the last a byte short (found on the mouse).
        let mut four = READ[..29].to_vec();
        four[1] = 4;
        let payload = stages_payload(&receiver_stages(3, &[400, 800, 1600, 3200, 6400]), &four).expect("valid");
        let mut proved = READ.to_vec();
        proved.extend_from_slice(&[0x00, 0x00]);
        assert_eq!(payload, proved);
        // Four of five, from four: the fifth slot takes the last stage given, never 0 DPI.
        let payload = stages_payload(&receiver_stages(2, &[400, 800, 1600, 3200]), &four).expect("valid");
        assert_eq!(&payload[30..37], &[0x05, 0x80, 0x0C, 0x80, 0x0C, 0x00, 0x00]);
    }

    #[test]
    fn a_stages_write_is_never_built_from_a_malformed_read() {
        let args = receiver_stages(1, &[500]);
        assert!(stages_payload(&args, &READ[..20]).is_none(), "too short");
        let mut zeros = READ;
        zeros[2] = 0;
        assert!(stages_payload(&args, &zeros).is_none(), "a slot id that is not its number");
        assert!(stages_payload(&receiver_stages(1, &[1; 6]), &READ).is_none(), "six stages");
        assert!(stages_payload(&receiver_stages(3, &[500]), &READ).is_none(), "stage 3 of 1 active");
    }

    #[test]
    fn numbers_change_byte_order_both_ways() {
        let sleep = translate(power::SLEEP_WRITE, &[0x01, 0x2C]).expect("sleep");
        assert_eq!((sleep.key, sleep.payload), ([0x05, 0x04, 0x00, 0x00], vec![0x2C, 0x01]));
        assert_eq!(receiver_args(Answer::Seconds, &[0x2C, 0x01]), vec![0x01, 0x2C]);
        let dpi = translate(sensitivity::DPI_WRITE, &[VARSTORE, 0x06, 0x40, 0x06, 0x40, 0, 0]).expect("dpi");
        assert_eq!(dpi.payload, vec![0x40, 0x06, 0x40, 0x06, 0x00, 0x00], "as read back on the mouse");
        assert_eq!(receiver_args(Answer::Dpi, &dpi.payload), vec![VARSTORE, 0x06, 0x40, 0x06, 0x40, 0, 0]);
        assert_eq!(receiver_args(Answer::Battery, &[0x66]), vec![0x00, 0x66]);
    }

    #[test]
    fn button_reads_take_the_default_layer_s_bytes() {
        // Read on the mouse: the thumb's back button is Volume down, the top button Play/pause.
        let back = [0x04, 0x00, 0x0A, 0x00, 0x02, 0x00, 0x00, 0x00, 0xEA, 0, 0, 0, 0, 0, 0, 0];
        let top = [0x60, 0x00, 0x0A, 0x06, 0x02, 0x01, 0x00, 0x06, 0xCD, 0, 0, 0, 0, 0, 0, 0];
        let left = [0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0, 0, 0, 0, 0, 0, 0, 0];
        // As the receiver read them the same night.
        assert_eq!(receiver_args(Answer::Button, &back), vec![0x01, 0x04, 0x00, 0x0A, 0x02, 0x00, 0xEA, 0, 0, 0]);
        assert_eq!(receiver_args(Answer::Button, &top), vec![0x01, 0x60, 0x00, 0x0A, 0x02, 0x00, 0xCD, 0, 0, 0]);
        assert_eq!(receiver_args(Answer::Button, &left), vec![0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0, 0, 0, 0]);
        let read = translate(buttons::READ, &[PROFILE, 0x04, DEFAULT_LAYER]).expect("a read");
        assert_eq!(read.key, [0x08, 0x84, 0x00, 0x04]);
    }

    #[test]
    fn button_and_effect_writes_carry_the_receiver_s_bytes() {
        // A report always carries 80 argument bytes, zeros past the command's own.
        let full = |bytes: &[u8]| {
            let mut args = bytes.to_vec();
            args.resize(80, 0);
            args
        };
        let args = [0x01, 0x04, 0x00, 0x0A, 0x02, 0x00, 0xEA, 0x00, 0x00, 0x00];
        let write = translate(buttons::WRITE, &full(&args)).expect("a write");
        assert_eq!((write.key, write.payload), ([0x08, 0x04, 0x01, 0x04], args.to_vec()), "as written back");
        let spectrum = translate(lighting::EFFECT, &full(&[VARSTORE, WHEEL, 0x03])).expect("an effect");
        assert_eq!((spectrum.key, spectrum.payload), ([0x10, 0x03, 0x01, 0x01], vec![0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        let effect = translate(lighting::EFFECT_READ, &full(&[VARSTORE, WHEEL])).expect("a read");
        assert_eq!((effect.key, effect.payload.len()), ([0x10, 0x83, 0x01, 0x01], 0));
        let answered = receiver_args(effect.answer, &[0x04, 0x01, 0x28, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(answered, vec![VARSTORE, WHEEL, 0x04, 0x01, 0x28, 0, 0, 0, 0, 0, 0, 0]);
        let firmware = translate(identity::FIRMWARE, &[]).expect("firmware");
        assert_eq!(firmware.key, [0x00, 0x81, 0x00, 0x00]);
    }

    #[test]
    fn only_verified_commands_are_translated_and_never_the_device_mode() {
        assert!(translate(identity::MODE_WRITE, &[0x03, 0x00]).is_none());
        assert!(translate(lighting::EFFECT, &[VARSTORE, 0x02, 0x03]).is_none(), "another LED");
        assert!(translate(buttons::READ, &[PROFILE, 0x04, 0x01]).is_none(), "the HyperShift layer");
        assert!(translate(buttons::WRITE, &[PROFILE, 0x04, 0x01, 0x01, 0x01, 0x04, 0, 0, 0, 0]).is_none());
        assert!(translate(lighting::BRIGHTNESS_WRITE, &[VARSTORE, 0x02, 0xFF]).is_none(), "another LED");
        assert!(translate(sensitivity::STAGES_WRITE, &[VARSTORE, 1, 1]).is_none(), "built from a read instead");
        for request in [translate(power::SLEEP_READ, &[]), translate(sensitivity::STAGES_READ, &[VARSTORE])] {
            assert!(request.expect("a read").key[1] & 0x80 != 0, "a read's key has bit 7 of its second byte set");
        }
    }
}
