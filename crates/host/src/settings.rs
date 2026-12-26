//! The app's own settings, in a small text file that a person can read (`settings.ini`): lines `name = value`, sorted,
//! with words for choices. Nothing here is written to the mouse.
//!
//! What the file holds and the app does not know stays in it. A value that makes no sense is the default. A file that
//! is there and cannot be read whole is never written over.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io;
use std::path::PathBuf;

use crate::files;
use crate::system::{run_command, System};
use crate::tray_draw::Shows;

/// The levels the low battery notification can be set to, in percent; a second one always comes at 5%.
pub const LOW_AT: std::ops::RangeInclusive<u8> = 10..=50;
/// A settings file larger than this is none.
const LARGEST: usize = 1024 * 1024;

const TRAY: &str = "keep_in_tray";
const LOW_BATTERY: &str = "low_battery";
const LOW_BATTERY_AT: &str = "low_battery_at";
const START_WITH_WINDOWS: &str = "start_with_windows";
const ICON_SHOWS: &str = "tray_icon";
const PLACE: &str = "last_place";
const MAXIMIZED: &str = "last_maximized";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Keep Myelin Mouse in the tray: what everything in the background needs. Off, closing the window ends the app.
    pub tray: bool,
    /// One notification at `low_battery_at` percent, one more at 5%. Needs the tray.
    pub low_battery: bool,
    pub low_battery_at: u8,
    /// Start with Windows, in the tray, without a window. Needs the tray.
    pub start_with_windows: bool,
    pub icon_shows: Shows,
    /// Where the window was when it was last closed.
    pub place: Option<Place>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tray: false,
            low_battery: false,
            low_battery_at: 15,
            start_with_windows: false,
            icon_shows: Shows::Mouse,
            place: None,
        }
    }
}

/// A window's place: its outer rectangle when it is not maximized, in pixels, and whether it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

impl Place {
    /// Whether a window here would show enough of its title bar, its top edge, on one of the monitors given as left,
    /// top, width and height, so that it can be seen and dragged.
    #[must_use]
    pub fn visible_on(&self, monitors: &[[i32; 4]]) -> bool {
        const ENOUGH: i64 = 100;
        /// The title bar's height without scaling, and how much of it must be on the monitor.
        const TITLE_BAR: i64 = 32;
        const ENOUGH_HIGH: i64 = 16;
        let [x, y, width] = [self.left, self.top, self.width].map(i64::from);
        monitors.iter().map(|monitor| monitor.map(i64::from)).any(|[left, top, w, h]| {
            let wide = (x + width).min(left + w) - x.max(left);
            let high = (y + TITLE_BAR).min(top + h) - y.max(top);
            wide >= ENOUGH && high >= ENOUGH_HIGH
        })
    }
}

/// One setting that a person changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Off also switches off what needs the tray.
    Tray(bool),
    LowBattery(bool),
    LowBatteryAt(u8),
    StartWithWindows(bool),
    IconShows(Shows),
}

/// Why a setting stayed as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotChanged {
    /// It needs the tray, which is off.
    NeedsTray,
    /// Not a value it can have.
    OutOfRange,
    /// Windows did not take the entry that starts the app at sign-in.
    Windows(String),
    /// The settings file could not be written, or not be read, and so was not written over.
    Disk(String),
}

impl Settings {
    /// These settings with one of them changed.
    fn with(&self, change: Change) -> Result<Self, NotChanged> {
        let mut next = self.clone();
        match change {
            Change::Tray(on) => next.tray = on,
            Change::LowBattery(true) | Change::StartWithWindows(true) if !self.tray => {
                return Err(NotChanged::NeedsTray);
            }
            Change::LowBattery(on) => next.low_battery = on,
            Change::StartWithWindows(on) => next.start_with_windows = on,
            Change::LowBatteryAt(at) if LOW_AT.contains(&at) => next.low_battery_at = at,
            Change::LowBatteryAt(_) => return Err(NotChanged::OutOfRange),
            Change::IconShows(shows) => next.icon_shows = shows,
        }
        Ok(next.checked())
    }

    /// Without the tray, nothing that needs it.
    fn checked(mut self) -> Self {
        self.low_battery &= self.tray;
        self.start_with_windows &= self.tray;
        self
    }

    fn from_lines(lines: &Lines) -> Self {
        let default = Self::default();
        let text = |name: &str| lines.named.get(name).map(String::as_str);
        let switch = |name: &str| text(name) == Some("yes");
        let place = text(PLACE).and_then(|place| {
            let numbers: Vec<i32> = place.split_whitespace().map_while(|n| n.parse().ok()).collect();
            let [left, top, width, height] = numbers[..] else { return None };
            let fits = |n: i32| (1..32768).contains(&n);
            let whole = place.split_whitespace().count() == 4 && fits(width) && fits(height);
            whole.then(|| Place { left, top, width, height, maximized: switch(MAXIMIZED) })
        });
        Self {
            tray: switch(TRAY),
            low_battery: switch(LOW_BATTERY),
            low_battery_at: text(LOW_BATTERY_AT)
                .and_then(|at| at.parse().ok())
                .filter(|at| LOW_AT.contains(at))
                .unwrap_or(default.low_battery_at),
            start_with_windows: switch(START_WITH_WINDOWS),
            icon_shows: text(ICON_SHOWS).and_then(Shows::parse).unwrap_or(default.icon_shows),
            place,
        }
        .checked()
    }

    fn to_lines(&self) -> BTreeMap<&'static str, String> {
        let word = |on: bool| if on { "yes" } else { "no" }.to_owned();
        let mut lines = BTreeMap::from([
            (TRAY, word(self.tray)),
            (LOW_BATTERY, word(self.low_battery)),
            (LOW_BATTERY_AT, self.low_battery_at.to_string()),
            (START_WITH_WINDOWS, word(self.start_with_windows)),
            (ICON_SHOWS, self.icon_shows.name().to_owned()),
        ]);
        if let Some(Place { left, top, width, height, maximized }) = self.place {
            lines.insert(PLACE, format!("{left} {top} {width} {height}"));
            lines.insert(MAXIMIZED, word(maximized));
        }
        lines
    }
}

/// The lines of the file, known to the app or not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Lines {
    named: BTreeMap<String, String>,
    /// Lines that are no `name = value`, such as a person's remark; they stay, at the top.
    others: Vec<String>,
}

impl Lines {
    /// `None` when these bytes are no text file as this one is written: a zero byte is UTF-16, as Windows PowerShell
    /// writes with `>`.
    fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > LARGEST || bytes.contains(&0) {
            return None;
        }
        let text = std::str::from_utf8(bytes).ok()?;
        let mut lines = Self::default();
        // Notepad and PowerShell may put a mark before the first line.
        for line in text.trim_start_matches('\u{FEFF}').lines().filter(|line| !line.trim().is_empty()) {
            match line.split_once('=').map(|(name, value)| (name.trim(), value.trim())) {
                Some((name, value)) if !name.is_empty() => {
                    lines.named.insert(name.to_owned(), value.to_owned());
                }
                _ => lines.others.push(line.trim_end().to_owned()),
            }
        }
        Some(lines)
    }

    fn to_text(&self) -> String {
        let mut text = String::new();
        for line in &self.others {
            let _ = write!(text, "{line}\r\n");
        }
        for (name, value) in &self.named {
            let _ = write!(text, "{name} = {value}\r\n");
        }
        text
    }
}

/// The settings and their file.
#[derive(Debug)]
pub struct Store {
    path: PathBuf,
    settings: Settings,
    /// What the file held when it was last read or written; `None` when it is there and could not be read whole.
    file: Option<Lines>,
    /// The window's place is not in the file yet.
    waiting: bool,
}

impl Store {
    /// Reads the file. With none, or while it cannot be read, the settings are the defaults.
    #[must_use]
    pub fn open(path: PathBuf) -> Self {
        let mut store = Self { path, settings: Settings::default(), file: None, waiting: false };
        let _ = store.load();
        store
    }

    #[must_use]
    pub const fn settings(&self) -> &Settings {
        &self.settings
    }

    fn read(&self) -> Result<Lines, NotChanged> {
        match files::read(&self.path) {
            Ok(None) => Ok(Lines::default()),
            Ok(Some(bytes)) => {
                Lines::parse(&bytes).ok_or_else(|| NotChanged::Disk("the settings file is not a text file".into()))
            }
            Err(error) => Err(disk(&error)),
        }
    }

    fn load(&mut self) -> Result<(), NotChanged> {
        let lines = self.read()?;
        self.settings = Settings::from_lines(&lines);
        self.file = Some(lines);
        Ok(())
    }

    /// A file that could not be read before is read now, before anything is based on what it was thought to hold. The
    /// window's place is kept: it is newer.
    fn know_the_file(&mut self) -> Result<(), NotChanged> {
        if self.file.is_none() {
            let place = self.settings.place;
            self.load()?;
            if self.waiting {
                self.settings.place = place;
            }
        }
        Ok(())
    }

    /// Changes a setting and saves it at once. When Windows or the disk refuses, everything stays as it was, and the
    /// answer says why.
    pub fn change(&mut self, change: Change, system: &dyn System) -> Result<(), NotChanged> {
        self.know_the_file()?;
        let next = self.settings.with(change)?;
        let starts = self.settings.start_with_windows;
        // Windows first, so the setting never claims what Windows does not hold.
        if next.start_with_windows != starts {
            start_with_windows(next.start_with_windows, system)?;
        }
        if let Err(error) = self.save(&next) {
            if next.start_with_windows != starts {
                let _ = start_with_windows(starts, system);
            }
            return Err(error);
        }
        if self.settings.tray && !next.tray {
            system.forget_notifier();
        }
        self.settings = next;
        Ok(())
    }

    /// Notes where the window is. It is saved with the next change, or by [`save_waiting`](Self::save_waiting).
    pub fn remember_place(&mut self, place: Place) {
        if self.settings.place != Some(place) {
            self.settings.place = Some(place);
            self.waiting = true;
        }
    }

    /// Saves what is only noted. Returns false when that is not possible now; it then waits for the next time.
    pub fn save_waiting(&mut self) -> bool {
        if self.waiting && self.know_the_file().is_ok() {
            let settings = self.settings.clone();
            let _ = self.save(&settings);
        }
        !self.waiting
    }

    /// Makes Windows hold what the settings say about starting with it, wherever this program now is. While the
    /// settings are not known nothing is touched.
    pub fn agree_with_windows(&self, system: &dyn System) -> Result<(), NotChanged> {
        if self.file.is_none() {
            return Ok(());
        }
        start_with_windows(self.settings.start_with_windows, system)
    }

    /// Writes these settings into the file as it is now: only the lines that differ from what was last read, so that a
    /// change somebody else made meanwhile stays.
    fn save(&mut self, settings: &Settings) -> Result<(), NotChanged> {
        let mut lines = self.read()?;
        let known = self.file.take().unwrap_or_default();
        for (name, value) in settings.to_lines() {
            if known.named.get(name) != Some(&value) || !lines.named.contains_key(name) {
                lines.named.insert(name.to_owned(), value);
            }
        }
        let written = files::write(&self.path, lines.to_text().as_bytes());
        if let Err(error) = written {
            self.file = Some(known);
            return Err(disk(&error));
        }
        self.file = Some(lines);
        self.waiting = false;
        Ok(())
    }
}

fn disk(error: &io::Error) -> NotChanged {
    NotChanged::Disk(error.to_string())
}

/// Writes or removes the entry that starts the app in the tray when the person signs in.
fn start_with_windows(on: bool, system: &dyn System) -> Result<(), NotChanged> {
    let command = match (on, run_command()) {
        (true, None) => return Err(NotChanged::Windows("this program's own path is unknown".into())),
        (true, command) => command,
        (false, _) => None,
    };
    if system.run_entry() == command {
        return Ok(());
    }
    system.set_run_entry(command.as_deref()).map_err(NotChanged::Windows)
}
