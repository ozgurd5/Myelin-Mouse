//! Which sort of program a file is. Every build lies at the same path, whatever it was built with, and one without the
//! recorded mouse reaches the real one and changes the person's own Windows. So a file is read before it is started.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::Read as _;
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Stands in every program that has the recorded mouse, and so cannot reach another one.
const RECORDED: &[u8] = b"MYELIN-RECORDED-MOUSE";

/// Stands in every program whose Windows is pretended where a trial would change it.
const TRIAL: &[u8] = b"MYELIN-DEV-FAULTS";

/// Files that were looked at. They stay open, and nobody can write over them or put another in their place before the
/// tests end: what is started is what was read.
static KEPT: Mutex<BTreeMap<PathBuf, File>> = Mutex::new(BTreeMap::new());

pub fn holds(bytes: &[u8], what: &[u8]) -> bool {
    bytes.windows(what.len()).any(|part| part == what)
}

/// Opens a file so that others can only read it, and reads it.
fn read_and_hold(file: &Path) -> std::io::Result<(File, Vec<u8>)> {
    const ONLY_READ: u32 = 1;
    let mut open = OpenOptions::new().read(true).share_mode(ONLY_READ).open(file)?;
    let mut bytes = Vec::new();
    open.read_to_end(&mut bytes)?;
    Ok((open, bytes))
}

/// Why this file must not be started, or the file, held.
pub fn recorded(file: &Path) -> Result<File, String> {
    let (open, bytes) = read_and_hold(file).map_err(|e| format!("{}: {e}", file.display()))?;
    if holds(&bytes, RECORDED) {
        return Ok(open);
    }
    Err(format!(
        "{} was built without the feature `recorded`: it would reach the real mouse and this computer's settings. It was \
         not started",
        file.display()
    ))
}

/// The file, held, when it is a build for the trial on a real mouse: it reaches the mouse, and not the person's own
/// Windows.
#[cfg(not(feature = "recorded"))]
pub fn for_a_trial(file: &Path) -> Result<File, String> {
    let (open, bytes) = read_and_hold(file).map_err(|e| format!("{}: {e}", file.display()))?;
    if holds(&bytes, TRIAL) && !holds(&bytes, RECORDED) {
        return Ok(open);
    }
    Err(format!("{} is no build for the trial: it needs the feature `dev-faults` alone", file.display()))
}

/// Goes on only with a program that has the recorded mouse, and keeps that file as it is until the tests end.
pub fn keep(file: &Path) {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if !kept.contains_key(file) {
        let open = recorded(file).unwrap_or_else(|why| panic!("{why}"));
        kept.insert(file.to_owned(), open);
    }
}

/// Lets go of what lies in this folder, so that it can be removed.
pub fn let_go(folder: &Path) {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner).retain(|file, _| !file.starts_with(folder));
}
