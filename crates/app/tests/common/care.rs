//! The care around a trial that changes a mouse: what it holds is read and kept in a file, and goes back afterwards,
//! however the trial ends.
//!
//! The mouse is reached through the host's own [`Connect`], so the recorded mouse and a real one go through the same
//! lines. Between the two halves the mouse belongs to the program alone.

use std::any::Any;
use std::fmt::Write as _;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{fs, thread};

use myelin_core::features::power;
use myelin_core::{backup, Error, Registry, Session, Value};
use myelin_host::Connect;

/// The longest the mouse can wait before it sleeps. It does so once nobody has moved it that long, whatever a program
/// asks of it, and a trial takes minutes.
const LONGEST_SLEEP: u32 = 900;

/// The backup that everything goes back from. `tools/check.ps1` looks for it too.
const KEPT: &str = "as it was.json";

/// What is said when it sleeps and is needed.
const WAKE_IT: &str = "The mouse sleeps. NOW: move it until this goes on.";
/// So many times the patience for a mouse that somebody has been asked to wake.
const TO_WAKE_IT: u32 = 4;

/// Between one try to reach the mouse and the next.
const AGAIN: Duration = Duration::from_millis(500);

type Values = Vec<(String, Value)>;

/// Runs a trial with the mouse in its hands, and gives back all that is wrong: that the trial failed, that it left a
/// setting changed, or that the mouse could not be put back.
///
/// The backup lies in `folder`, a new one, from before the first write until everything is back. `say` is told before
/// that write where it lies and which command puts it back, so that nothing is lost when this program is ended in its
/// middle, and to wake the mouse when it sleeps and is needed. `patience`: how long to wait for a mouse that does not
/// answer. The trial must end by itself, also when its
/// program hangs: `App::end_after` sees to that.
pub fn with_care(
    mouse: &mut dyn Connect,
    folder: &Path,
    patience: Duration,
    say: impl Fn(&str),
    trial: impl FnOnce(),
) -> Result<(), Vec<String>> {
    let patience = Patience { longest: patience, begun: Instant::now(), asked: false, say: &say };
    let (kept, was) = keep(mouse, folder, patience.anew()).map_err(|why| vec![why])?;
    // With the folder: without it the command line keeps its own backup in the person's folder, and makes that.
    let (file, beside) = (kept.display(), folder.display());
    let how = format!("cargo run -p myelin-cli -- restore \"{file}\" --backups \"{beside}\"");
    say(&format!("If this is cut off, this puts the mouse back: {how}"));
    let mut faults = Vec::new();
    let began = make_ready(mouse, &kept, patience.anew()).map_err(|why| faults.push(why)).ok();
    if began.is_some() {
        if let Err(why) = catch_unwind(AssertUnwindSafe(trial)) {
            faults.push(format!("the trial failed: {}", reason(&*why)));
        }
    }
    let back = put_back(mouse, &kept, began, &was, patience.anew(), &mut faults);
    if let Err(why) = back.and_then(|()| fs::remove_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))) {
        faults.push(format!("THE MOUSE IS NOT AS IT WAS: {why}. Wake it, then put it back with: {how}"));
    }
    if faults.is_empty() {
        Ok(())
    } else {
        Err(faults)
    }
}

/// How long to wait for a mouse that does not answer; longer once somebody was asked to wake it.
struct Patience<'a> {
    longest: Duration,
    begun: Instant,
    asked: bool,
    say: &'a dyn Fn(&str),
}

impl Patience<'_> {
    /// From now on, as at the beginning.
    fn anew(&self) -> Self {
        Self { begun: Instant::now(), asked: false, ..*self }
    }

    /// Whether to try again, after a pause.
    fn goes_on(&mut self, sleeps: bool) -> bool {
        if sleeps && !self.asked {
            self.asked = true;
            self.longest *= TO_WAKE_IT;
            (self.say)(WAKE_IT);
        }
        let goes_on = self.begun.elapsed() < self.longest;
        if goes_on {
            thread::sleep(AGAIN);
        }
        goes_on
    }
}

/// Reads everything and saves it. Nothing is changed yet.
fn keep(mouse: &mut dyn Connect, folder: &Path, patience: Patience) -> Result<(PathBuf, Values), String> {
    let mut session = connect(mouse, patience)?;
    let was = read(&mut session)?;
    session.set_backup_dir(folder);
    let (_, saved) = session.backup().map_err(|e| format!("no backup: {e}"))?;
    // Its folder has the serial number of the mouse for a name, and what is told here is read by others.
    let kept = folder.join(KEPT);
    fs::rename(&saved, &kept).map_err(|e| format!("no backup: {}: {e}", kept.display()))?;
    Ok((kept, was))
}

/// Writes every value that is there already, which shows that each can go back, and lets the mouse stay awake. Gives
/// what it holds as the trial begins.
fn make_ready(mouse: &mut dyn Connect, kept: &Path, patience: Patience) -> Result<Values, String> {
    let mut session = connect(mouse, patience)?;
    session.set_backup_dir(folder_of(kept));
    restore(&mut session, kept, false)?;
    if session.reaches(power::SLEEP) {
        let longest = Value::Number(LONGEST_SLEEP);
        session.write(power::SLEEP, &longest).map_err(|e| format!("the sleep timer: {e}"))?;
    }
    read(&mut session)
}

/// Finds what the trial left changed, and puts everything back. It is tried again as long as there is patience: before
/// its first write a session reads everything, so one value that cannot be read holds up all of them.
fn put_back(
    mouse: &mut dyn Connect,
    kept: &Path,
    mut began: Option<Values>,
    was: &Values,
    mut patience: Patience,
    faults: &mut Vec<String>,
) -> Result<(), String> {
    loop {
        let (sleeps, why) = match mouse.connect(&Registry::standard()) {
            Ok(session) => match try_to_put_back(session, kept, &mut began, was, faults) {
                Ok(()) => return Ok(()),
                Err(why) => (false, why),
            },
            Err(error) => (matches!(error, Error::Asleep), format!("the mouse does not answer: {error}")),
        };
        if !patience.goes_on(sleeps) {
            return Err(why);
        }
    }
}

fn try_to_put_back(
    mut session: Session,
    kept: &Path,
    began: &mut Option<Values>,
    was: &Values,
    faults: &mut Vec<String>,
) -> Result<(), String> {
    session.set_backup_dir(folder_of(kept));
    let now = read(&mut session)?;
    if let Some(left) = began.take().map(|began| differences(&began, &now)).filter(|left| !left.is_empty()) {
        faults.push(format!("the trial left the mouse changed: {left}"));
    }
    restore(&mut session, kept, true)?;
    let left = differences(was, &read(&mut session)?);
    if left.is_empty() {
        Ok(())
    } else {
        Err(left)
    }
}

/// Backups that a session takes by itself go beside the one that is kept.
fn folder_of(kept: &Path) -> PathBuf {
    kept.parent().unwrap_or(kept).to_owned()
}

/// Windows does not open the mouse for some seconds after another program let it go, and a mouse may have to be woken.
fn connect(mouse: &mut dyn Connect, mut patience: Patience) -> Result<Session, String> {
    loop {
        match mouse.connect(&Registry::standard()) {
            Ok(session) => return Ok(session),
            Err(error) if !patience.goes_on(matches!(error, Error::Asleep)) => {
                return Err(format!("the mouse does not answer: {error}"));
            }
            Err(_) => {}
        }
    }
}

fn read(session: &mut Session) -> Result<Values, String> {
    session
        .read_all()
        .into_iter()
        .map(|(id, value)| Ok((id.clone(), value.map_err(|e| format!("{id}: {e}"))?)))
        .collect()
}

fn restore(session: &mut Session, kept: &Path, only_changed: bool) -> Result<(), String> {
    let backup = backup::load(kept).map_err(|e| format!("{}: {e}", kept.display()))?;
    let results = session.restore(&backup, only_changed).map_err(|e| e.to_string())?;
    let failed: Vec<String> = results.into_iter().filter_map(|(id, r)| Some(format!("{id}: {}", r.err()?))).collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}

/// What is not the same; the battery is not the trial's doing.
fn differences(before: &Values, after: &Values) -> String {
    let mut text = String::new();
    for (id, was) in before.iter().filter(|(id, _)| id != power::BATTERY) {
        let is = after.iter().find(|(other, _)| other == id).map(|(_, value)| value);
        if is != Some(was) {
            let is = is.map_or("not there".into(), said);
            let _ = write!(text, "{}{id} was {} and is {is}", if text.is_empty() { "" } else { "; " }, said(was));
        }
    }
    text
}

fn said(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

fn reason(panic: &(dyn Any + Send)) -> &str {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    text.or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("it stopped")
}
