//! What the recorded mouse holds, in a file: a trial runs one program after another, each with a recorded mouse of its
//! own, and what one wrote must be there for the next. One line for each value, named and written as the steering words
//! `hold` and `holds` do: `07/83 012C`, `02/8C:04 0A0200EA000000`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use super::memory::Cell;
use crate::files;
use crate::steer::{bytes_of, command_of, hex};

pub(super) type Cells = BTreeMap<Cell, Vec<u8>>;

/// The cells in the file, or `None` when there is none yet. It must hold what `known` does, each value once and as long
/// as it has to be: half a mouse would make a trial compare what it should not.
pub(super) fn read(path: &Path, known: &Cells) -> Result<Option<Cells>, String> {
    let failed = |why: String| format!("{}: {why}", path.display());
    let Some(bytes) = files::read(path).map_err(|error| failed(error.to_string()))? else { return Ok(None) };
    let text = String::from_utf8(bytes).map_err(|_| failed("not a text file".into()))?;
    let mut cells = Cells::new();
    for line in text.lines() {
        let (cell, bytes) = cell_of(line).ok_or_else(|| failed(format!("not understood: {line}")))?;
        if !known.get(&cell).is_some_and(|held| fits(cell, held, &bytes)) {
            return Err(failed(format!("not a value of this mouse: {line}")));
        }
        if cells.insert(cell, bytes).is_some() {
            return Err(failed(format!("told twice: {line}")));
        }
    }
    if let Some(cell) = known.keys().find(|cell| !cells.contains_key(cell)) {
        return Err(failed(format!("{cell} is missing")));
    }
    Ok(Some(cells))
}

pub(super) fn write(path: &Path, cells: &Cells) -> Result<(), String> {
    let mut text = String::new();
    for (cell, bytes) in cells {
        let _ = writeln!(text, "{cell} {}", hex(bytes));
    }
    files::write(path, text.as_bytes()).map_err(|error| format!("{}: {error}", path.display()))
}

fn cell_of(line: &str) -> Option<(Cell, Vec<u8>)> {
    let (name, bytes) = line.split_once(' ')?;
    let (command, of) = match name.split_once(':') {
        Some((command, of)) => (command, u8::from_str_radix(of, 16).ok()?),
        None => (name, 0),
    };
    Some((Cell::at(command_of(command)?, of), bytes_of(&[bytes])?))
}

/// Every value has its length; the stages have one for each number of them, which is their second byte.
fn fits(cell: Cell, held: &[u8], bytes: &[u8]) -> bool {
    if cell == Cell::STAGES {
        return matches!(bytes, [_, count @ 1..=5, stages @ ..] if stages.len() == usize::from(*count) * 7);
    }
    bytes.len() == held.len()
}
