//! What the recorded mouse holds, and what goes wrong with it.

use std::collections::VecDeque;
use std::fmt;
use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use myelin_core::command::Command;
use myelin_core::features::{buttons, identity, lighting, power, report_rate, sensitivity};

use super::kept::{self, Cells};
use super::Lost;

/// One value in the mouse: the read command that gives it, and which control or light it is of (0 where there is only
/// one). Its bytes are those of PROTOCOL.md after the store, the control and the light.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cell {
    class: u8,
    read: u8,
    of: u8,
}

impl Cell {
    pub const SLEEP: Self = Self::at(power::SLEEP_READ, 0);
    pub const LOW_POWER: Self = Self::at(power::LOW_POWER_READ, 0);
    pub const RATE: Self = Self::at(report_rate::READ, 0);
    pub const DPI: Self = Self::at(sensitivity::DPI_READ, 0);
    pub const STAGES: Self = Self::at(sensitivity::STAGES_READ, 0);
    pub const BRIGHTNESS: Self = Self::at(lighting::BRIGHTNESS_READ, WHEEL);
    pub const EFFECT: Self = Self::at(lighting::EFFECT_READ, WHEEL);
    pub const SERIAL: Self = Self::at(identity::SERIAL, 0);

    /// What the control with this code does.
    #[must_use]
    pub const fn button(code: u8) -> Self {
        Self::at(buttons::READ, code)
    }

    /// The cell a command reads or writes: a write's id is its read's without bit 7.
    pub(crate) const fn at(command: Command, of: u8) -> Self {
        Self { class: command.class, read: command.id | 0x80, of }
    }
}

/// As the steering words name it.
impl fmt::Display for Cell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02X}/{:02X}", self.class, self.read)?;
        if self.of != 0 {
            write!(f, ":{:02X}", self.of)?;
        }
        Ok(())
    }
}

/// The wheel's light.
pub(super) const WHEEL: u8 = 0x01;
/// An effect's bytes after the store and the light.
pub(super) const EFFECT_LEN: usize = 10;

pub(super) struct Memory {
    cells: Cells,
    /// Where the cells are kept for the next program.
    kept: Option<PathBuf>,
    /// The levels the next battery reads give; the last one stays.
    pub battery: VecDeque<u8>,
}

impl Memory {
    /// The mouse at the start of a test: the values PROTOCOL.md and its tests name, stage 3 of five active. *Made up:*
    /// the serial number, and which button holds which of the media keys the mouse ships with.
    pub fn shipped() -> Self {
        let mut serial = b"RECORDED0001".to_vec();
        serial.resize(usize::from(identity::SERIAL.size), 0);
        let mut stages = vec![3, 5];
        for (n, dpi) in [(1, 400u16), (2, 800), (3, 1600), (4, 3200), (5, 6400)] {
            let [high, low] = dpi.to_be_bytes();
            stages.extend_from_slice(&[n, high, low, high, low, 0, 0]);
        }
        let mut cells = Cells::from([
            (Cell::at(identity::FIRMWARE, 0), vec![1, 0]),
            (Cell::SERIAL, serial),
            (Cell::at(identity::MODE_READ, 0), vec![0, 0]),
            (Cell::RATE, vec![0x01]),
            (Cell::DPI, vec![0x06, 0x40, 0x06, 0x40]),
            (Cell::STAGES, stages),
            (Cell::SLEEP, vec![0x01, 0x2C]),
            (Cell::LOW_POWER, vec![0x0D]),
            (Cell::BRIGHTNESS, vec![0xFF]),
            (Cell::EFFECT, vec![0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        ]);
        cells.extend(shipped_buttons());
        Self { cells, kept: None, battery: VecDeque::from([0x69]) }
    }

    /// Takes the cells from this file, if it is there, and keeps every change in it from now on. When it cannot be read
    /// or written, nothing changes, and the answer says why.
    pub fn keep_in(&mut self, path: PathBuf) -> Result<(), String> {
        match kept::read(&path, &self.cells)? {
            Some(cells) => self.cells = cells,
            None => kept::write(&path, &self.cells)?,
        }
        self.kept = Some(path);
        Ok(())
    }

    /// Before the mouse answers: whoever hears that a value was stored finds it in the file.
    fn changed(&self) {
        if let Some(Err(why)) = self.kept.as_ref().map(|path| kept::write(path, &self.cells)) {
            end_the_program(&format!("the recorded mouse cannot keep what it holds: {why}"));
        }
    }

    /// Puts a group of settings back to the factory's: the brightness 85 and the low power level 77 as seen on the
    /// mouse.
    /// *Made up:* that the factory's effect is spectrum.
    pub fn lose(&mut self, lost: Lost) {
        match lost {
            Lost::Buttons => {
                self.cells.extend(shipped_buttons());
                self.cells.insert(Cell::BRIGHTNESS, vec![85]);
                self.cells.insert(Cell::EFFECT, vec![0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            }
            Lost::LowPower => {
                self.cells.insert(Cell::LOW_POWER, vec![77]);
            }
        }
        self.changed();
    }

    pub fn get(&self, cell: Cell) -> Option<&[u8]> {
        self.cells.get(&cell).map(Vec::as_slice)
    }

    /// Stores bytes in a cell the mouse has; false for one it has not.
    pub fn put(&mut self, cell: Cell, bytes: &[u8]) -> bool {
        let known = self.cells.get_mut(&cell).map(|held| *held = bytes.to_vec()).is_some();
        if known {
            self.changed();
        }
        known
    }

    pub fn next_battery(&mut self) -> u8 {
        if self.battery.len() > 1 {
            self.battery.pop_front().unwrap_or_default()
        } else {
            self.battery.front().copied().unwrap_or_default()
        }
    }
}

/// A trial that went on after this would compare with a mouse that is not the one it wrote to. A panic would only end
/// the thread that speaks with the mouse.
#[allow(clippy::print_stderr)]
fn end_the_program(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(101)
}

/// What goes wrong, until it is used up. How long a real mouse stays busy is not known; here it is a number of answers.
#[derive(Default)]
pub(super) struct Trouble {
    pub busy_reads: u32,
    pub busy_writes: u32,
    pub busy_kept: bool,
    pub refused: Vec<Command>,
    pub instead: Option<(Cell, Vec<u8>)>,
    /// So many writes of this command are answered busy and not kept.
    pub drops: Option<(Command, u32)>,
    /// When the last write was stored; from when to when after it the mouse is busy, and whether a write is kept then.
    pub stored: Option<Instant>,
    pub storing: Option<(Range<Duration>, bool)>,
}

impl Trouble {
    pub fn refuses(&self, command: Command) -> bool {
        self.refused.iter().any(|c| c.same_as(command))
    }

    pub fn take_busy_read(&mut self) -> bool {
        take_one(&mut self.busy_reads) || self.is_storing().is_some()
    }

    /// Whether this write is answered busy; if so, whether it is kept.
    pub fn take_busy_write(&mut self, command: Command) -> Option<bool> {
        if self.drops.as_mut().is_some_and(|(its, left)| its.same_as(command) && take_one(left)) {
            return Some(false);
        }
        take_one(&mut self.busy_writes).then_some(self.busy_kept).or_else(|| self.is_storing())
    }

    /// A write is stored. One that came while it was busy does not begin another while.
    pub fn stores(&mut self) {
        if self.is_storing().is_none() {
            self.stored = Some(Instant::now());
        }
    }

    fn is_storing(&self) -> Option<bool> {
        let (when, kept) = self.storing.as_ref()?;
        when.contains(&self.stored?.elapsed()).then_some(*kept)
    }
}

fn take_one(left: &mut u32) -> bool {
    let any = *left > 0;
    *left = left.saturating_sub(1);
    any
}

/// What each control does when the mouse ships: type, length and parameters. The wheel's directions scroll by holding
/// their own number as a mouse button.
fn shipped_buttons() -> impl Iterator<Item = (Cell, Vec<u8>)> {
    [
        (0x01, [0x01, 1, 1, 0, 0, 0, 0]),
        (0x02, [0x01, 1, 2, 0, 0, 0, 0]),
        (0x03, [0x01, 1, 3, 0, 0, 0, 0]),
        (0x04, [0x0A, 2, 0x00, 0xEA, 0, 0, 0]),
        (0x05, [0x0A, 2, 0x00, 0xE9, 0, 0, 0]),
        (0x09, [0x01, 1, 0x09, 0, 0, 0, 0]),
        (0x0A, [0x01, 1, 0x0A, 0, 0, 0, 0]),
        (0x39, [0x0A, 2, 0x00, 0xE2, 0, 0, 0]),
        (0x60, [0x0A, 2, 0x00, 0xCD, 0, 0, 0]),
    ]
    .into_iter()
    .map(|(control, action)| (Cell::button(control), action.to_vec()))
}
