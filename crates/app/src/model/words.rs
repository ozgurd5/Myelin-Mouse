//! Every text that more than one part of the program says, as PRODUCT.md has it: values, why something failed, messages
//! and questions. What a setting is called stands in the mouse's file and in its feature.

use std::fmt::Write as _;
use std::time::Duration;

use myelin_core::feature::{Name, SettingKind, SettingSpec, Unit};
use myelin_core::features::sensitivity;
use myelin_core::value::{percent_of, Action, Dpi, Effect, Rgb, Stages};
use myelin_core::{Code, Value};
use myelin_host::contract::{MouseInfo, UndoPreview};
use myelin_host::system::APP_NAME;
use myelin_host::{Connection, Settings, System};

use super::stages::{self, Changed};
use super::{keys, lighting, Asks, Question};

/// The media and app codes with their names and what Windows does with each, in the order they are listed.
pub const MEDIA: [(u16, &str, &str); 11] = [
    (0x00CD, "Play / pause", "Pauses or resumes whatever is playing."),
    (0x00B5, "Next track", "Skips to the next track in the player Windows is controlling."),
    (0x00B6, "Previous track", "Goes back a track."),
    (0x00B7, "Stop", "Stops playback."),
    (0x00E9, "Volume up", "Raises the system volume."),
    (0x00EA, "Volume down", "Lowers the system volume."),
    (0x00E2, "Mute", "Mutes or unmutes the system volume."),
    (0x018A, "Mail", "Opens the app Windows uses for e-mail, which may be your browser."),
    (0x0223, "Browser home", "Opens your browser at its home page."),
    (0x0192, "Calculator", "Opens the Windows calculator."),
    (0x0221, "Search", "Opens Windows search."),
];

/// The mouse's own buttons, from 1.
pub const CLICKS: [&str; 5] = ["Left click", "Right click", "Middle click", "Back", "Forward"];

pub const UNKNOWN: &str = "Unknown";
pub const SET_BY_OTHERS: &str = "Set by other software";
/// Below an action or an effect that is set by other software.
pub const KEPT_AS_IT_IS: &str =
    "Set by other software. Myelin Mouse keeps it as it is, but can't recreate it once you replace it.";
pub const LOW_BATTERY: &str = "Low battery notification";
/// Beside a setting that is gray while the mouse is on Bluetooth.
pub const ONLY_RECEIVER: &str =
    "Only through the receiver. The mouse is on Bluetooth, which doesn't reach this setting.";
pub const START_WITH_WINDOWS: &str = "Start with Windows";

const STOPPED: &str = "The mouse stopped answering; it may be asleep. Move it, then try again.";
const NO_BACKUP: &str = "Couldn't save a backup, so nothing was changed.";
const SYNAPSE: &str = "Razer Synapse is running, so nothing was sent to the mouse. Close Synapse, then try again.";
const UNFORESEEN: &str = "Something went wrong; the details are in Diagnostics.";
pub const FORGOTTEN: &str = "Myelin Mouse no longer remembers the value from before.";
pub const NOT_SAVED: &str =
    "Couldn't change this setting of Myelin Mouse. Windows didn't let Myelin Mouse save it, so \
                             nothing was changed.";
pub const LEVELS: &str = "Choose a level from 10% to 50%.";
pub const PRECISION_NOT_CHANGED: &str = "Couldn't change Enhance pointer precision. Windows didn't take the change. \
                                         You can change it in Windows' mouse settings, under Pointer Options.";
pub const BATTERY_LOW: &str = "Mouse battery low";

/// Names and values in words. They need what the mouse's file says of its settings, and the layout of the keyboard.
pub struct Words<'a> {
    pub specs: &'a [SettingSpec],
    pub system: &'a dyn System,
}

impl Words<'_> {
    fn kind(&self, setting: &str) -> Option<&SettingKind> {
        self.specs.iter().find(|spec| spec.id == setting).map(|spec| &spec.kind)
    }

    /// The names come from the mouse's file and its features. One of a setting that this mouse does not have is its id.
    fn both_names(&self, setting: &str) -> Name {
        let spec = self.specs.iter().find(|spec| spec.id == setting);
        spec.map_or_else(|| Name::plain(setting), |spec| spec.name.clone())
    }

    /// "Sleep timer", "Top button": at the beginning of a sentence, or alone.
    pub fn name(&self, setting: &str) -> String {
        self.both_names(setting).first
    }

    /// "the sleep timer": in the middle of a sentence.
    pub fn inside(&self, setting: &str) -> String {
        self.both_names(setting).inside
    }

    /// Where on the mouse the control of this setting is, when its name does not say it: "Behind the wheel."
    pub fn place(&self, setting: &str) -> Option<&str> {
        match self.kind(setting) {
            Some(SettingKind::Action { control, .. }) => control.place.as_deref(),
            _ => None,
        }
    }

    fn all_inside<'b>(&self, settings: impl IntoIterator<Item = &'b str>) -> String {
        list(settings.into_iter().map(|setting| self.inside(setting)))
    }

    /// A value of this setting, the same wherever it is written.
    pub fn value(&self, setting: &str, value: &Value) -> String {
        match value {
            Value::Number(n) => {
                let unit = match self.kind(setting) {
                    Some(
                        SettingKind::Choice { unit, .. }
                        | SettingKind::Range { unit, .. }
                        | SettingKind::Readout { unit },
                    ) => *unit,
                    _ => Unit::None,
                };
                number(*n, unit)
            }
            Value::Level(level) => format!("{}%", percent_of(*level)),
            Value::Switch(on) => if *on { "On" } else { "Off" }.into(),
            Value::Dpi(one) => dpi(*one),
            Value::Stages(all) => {
                let values: Vec<String> = all.stages.iter().map(|&one| bare_dpi(one)).collect();
                format!("{} DPI", values.join(", "))
            }
            Value::Effect(held) => effect(held),
            Value::Action(held) => self.action(held),
            Value::Identity(identity) => identity.serial.clone(),
        }
    }

    /// Two values of a setting beside each other. Two lists of stages that only differ in the active one would read
    /// the same, so that one is named instead.
    pub fn pair(&self, setting: &str, one: &Value, other: &Value) -> (String, String) {
        if let (Value::Stages(a), Value::Stages(b)) = (one, other) {
            if let (true, Some(x), Some(y)) = (a.stages == b.stages && a.active != b.active, active(a), active(b)) {
                return (x, y);
            }
        }
        (self.value(setting, one), self.value(setting, other))
    }

    /// What a control does.
    pub fn action(&self, action: &Action) -> String {
        match action {
            Action::Nothing => "Nothing".into(),
            Action::Scroll => "Scroll".into(),
            Action::HyperShift => "HyperShift".into(),
            Action::Unknown { .. } => SET_BY_OTHERS.into(),
            Action::Key { modifiers, key } => keys::shortcut(*modifiers, *key, self.system),
            Action::Mouse { button } => {
                let name = usize::from(*button).checked_sub(1).and_then(|at| CLICKS.get(at));
                name.map_or_else(|| button.to_string(), |name| (*name).into())
            }
            Action::Media { usage } => {
                let name = MEDIA.iter().find(|(code, ..)| code == usage);
                name.map_or_else(|| format!("0x{usage:04X}"), |(_, name, _)| (*name).into())
            }
        }
    }

    /// The time on a clock here: "14:02".
    pub fn clock(&self, at_ms: u64) -> String {
        let (hour, minute, _) = self.system.local_time(at_ms);
        format!("{hour:02}:{minute:02}")
    }

    /// What a confirmed change is told with, and the stage it was about.
    pub fn confirmed(&self, setting: &str, before: Option<&Value>, after: &Value, undo: bool) -> (String, Option<u8>) {
        if let (Some(Value::Stages(before)), Value::Stages(after)) = (before, after) {
            let to = if undo { "back" } else { "set" };
            return match stages::changed(before, after) {
                Changed::Value(n, one) => (format!("Stage {n} {to} to {}", dpi(one)), Some(n)),
                Changed::Active(n, one) => (format!("Stage {n} is active, {}", dpi(one)), Some(n)),
                // An Undo that takes a stage away again or brings it back is no new change of the person's.
                _ if undo => ("Sensitivity stages put back".into(), None),
                Changed::Added(n, one) => (format!("Stage {n} added, {}", dpi(one)), Some(n)),
                Changed::Removed(n) => (format!("Stage {n} removed"), None),
                Changed::Many => ("Sensitivity stages changed".into(), None),
            };
        }
        let to = if undo { "back" } else { "set" };
        (format!("{} {to} to {}", self.name(setting), self.value(setting, after)), None)
    }

    /// Why a value was not written, in a sentence that ends what "Couldn't change ..." begins. `held` is what the mouse
    /// holds, where that is known.
    pub fn why_not(&self, setting: &str, code: Code, wanted: &Value, held: Option<&Value>) -> String {
        let in_part = held == Some(wanted);
        let (actual, wanted) = match held {
            Some(held) => self.pair(setting, held, wanted),
            None => (UNKNOWN.into(), self.value(setting, wanted)),
        };
        match code {
            // A write that sets something else too can fail in that part alone.
            Code::Busy if in_part => "The mouse was busy and took only part of the change.".into(),
            Code::Refused | Code::Busy => format!("The mouse refused {wanted}."),
            Code::OutOfRange => format!("The mouse doesn't take {wanted}."),
            Code::ReadbackDiffers => {
                format!("The mouse holds {actual} instead of {wanted}. It may not support that value.")
            }
            _ => why_nothing(code).into(),
        }
    }

    pub fn not_changed(&self, setting: &str, why: &str) -> String {
        format!("Couldn't change {}. {why}", self.inside(setting))
    }

    /// What Bluetooth made the mouse lose, and whether it is back.
    pub fn lost(&self, settings: &[&str], put_back: bool) -> String {
        // The stages are one setting, but their name is of many.
        let them = if matches!(settings, [one] if *one != sensitivity::STAGES) { "it" } else { "them" };
        let names = settings.iter().map(|setting| {
            let name = self.inside(setting);
            name.strip_prefix("the ").map_or_else(|| name.clone(), str::to_owned)
        });
        let end = if put_back { "; Myelin Mouse put" } else { ", and Myelin Mouse couldn't put" };
        format!("The mouse lost its {} as it fell asleep on Bluetooth{end} {them} back.", list(names))
    }

    pub fn not_reached<'b>(&self, settings: impl IntoIterator<Item = &'b str>) -> String {
        format!("The mouse is on Bluetooth, which doesn't reach {}.", self.all_inside(settings))
    }

    /// `settings` is empty when nothing could even begin.
    pub fn not_put_back(&self, settings: &[&str], reasons: &[String]) -> String {
        let what = if settings.is_empty() { "the settings".into() } else { self.all_inside(settings.iter().copied()) };
        format!("Couldn't put back {what}. {}", reasons.join(" "))
    }

    pub fn undo_all_question(&self, ahead: &UndoPreview, time: &str) -> Question {
        let n = ahead.changes.len();
        let mut text = if n == 1 {
            format!("Puts 1 setting back to how it was at {time}.\n")
        } else {
            format!("Puts {n} settings back to how they were at {time}.\n")
        };
        for change in &ahead.changes {
            let setting = &change.setting;
            let (now, then) = match &change.now {
                Some(now) => self.pair(setting, now, &change.then),
                None => (UNKNOWN.into(), self.value(setting, &change.then)),
            };
            let _ = write!(text, "\n{}: {now} → {then}", self.name(setting));
        }
        Question { asks: Asks::UndoAll, title: "Undo all changes?".into(), text, button: "Undo all changes".into() }
    }

    /// When the battery was read, and how long these words stay true; `None` for good. A clock set back meanwhile makes
    /// it no older than now.
    pub fn read_when(&self, at_ms: u64, now_ms: u64) -> (String, Option<Duration>) {
        const MINUTE: u64 = 60_000;
        let minutes = now_ms.saturating_sub(at_ms) / MINUTE;
        let words = match minutes {
            0 => "Read just now".into(),
            1 => "Read 1 minute ago".into(),
            2..60 => format!("Read {minutes} minutes ago"),
            _ => return (format!("Read at {}", self.clock(at_ms)), None),
        };
        (words, Some(Duration::from_millis(at_ms + (minutes + 1) * MINUTE - now_ms)))
    }
}

/// Why nothing was written, whatever the value.
pub fn why_nothing(code: Code) -> &'static str {
    match code {
        Code::NoMouse | Code::Asleep | Code::Lost | Code::Io => STOPPED,
        Code::Synapse => SYNAPSE,
        Code::BackupFailed => NO_BACKUP,
        _ => UNFORESEEN,
    }
}

/// "a", "a and b", "a, b and c".
pub fn list(names: impl IntoIterator<Item = String>) -> String {
    let mut names: Vec<String> = names.into_iter().collect();
    match names.pop() {
        Some(last) if names.is_empty() => last,
        Some(last) => format!("{} and {last}", names.join(", ")),
        None => String::new(),
    }
}

fn number(n: u32, unit: Unit) -> String {
    match unit {
        Unit::Dpi => format!("{n} DPI"),
        Unit::Hz => format!("{n} Hz"),
        Unit::Percent => format!("{n}%"),
        Unit::Seconds => duration(n),
        Unit::None => n.to_string(),
    }
}

/// "5 min", "4 min 50 s", "45 s".
pub fn duration(seconds: u32) -> String {
    match (seconds / 60, seconds % 60) {
        (0, s @ 1..) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s} s"),
    }
}

fn bare_dpi(dpi: Dpi) -> String {
    if dpi.x == dpi.y {
        dpi.x.to_string()
    } else {
        format!("{} × {}", dpi.x, dpi.y)
    }
}

/// "1600 DPI", "800 × 400 DPI".
pub fn dpi(dpi: Dpi) -> String {
    format!("{} DPI", bare_dpi(dpi))
}

/// "Stage 3, 1600 DPI".
pub fn stage(n: u8, value: Dpi) -> String {
    format!("Stage {n}, {}", dpi(value))
}

fn active(stages: &Stages) -> Option<String> {
    Some(stage(stages.active, stages.active_dpi()?))
}

/// The bytes of an action set by other software: "0E 03 68". `None` for any other.
pub fn bytes(action: &Action) -> Option<String> {
    let Action::Unknown { raw } = action else { return None };
    Some(raw.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" "))
}

/// "Static, #44D62C", "Reactive, #44D62C, speed 3", "Spectrum".
pub fn effect(effect: &Effect) -> String {
    let Some(kind) = lighting::Kind::of(effect) else { return SET_BY_OTHERS.into() };
    let mut text = kind.name().to_owned();
    if let Some(color) = lighting::color_of(effect) {
        text += ", ";
        text += &hex(color);
    }
    if let Effect::Reactive { speed, .. } = effect {
        let _ = write!(text, ", speed {speed}");
    }
    text
}

/// "#44D62C".
pub fn hex(colour: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", colour.r, colour.g, colour.b)
}

/// The model without its maker's name.
pub fn short_name(mouse: &MouseInfo) -> &str {
    mouse.name.strip_prefix("Razer ").unwrap_or(&mouse.name)
}

pub fn title(mouse: Option<&MouseInfo>) -> String {
    mouse.map_or_else(|| APP_NAME.into(), |mouse| format!("{} - {APP_NAME}", short_name(mouse)))
}

/// How the mouse is connected.
pub fn link(mouse: &MouseInfo) -> &str {
    match mouse.connection.as_str() {
        "receiver" => "USB receiver",
        "cable" => "USB cable",
        "bluetooth" => "Bluetooth",
        other => other,
    }
}

/// Why there is nothing to say of the mouse, in the words of the bar; `None` while it answers.
pub fn away(connection: Connection) -> Option<&'static str> {
    match connection {
        Connection::Ready => None,
        Connection::Looking => Some("Looking for the mouse..."),
        Connection::NoMouse => Some("No mouse"),
        Connection::Asleep => Some("Mouse asleep"),
        Connection::SynapseRunning => Some("Synapse running"),
        Connection::Lost => Some("Not answering"),
    }
}

pub fn battery(percent: Option<u8>) -> String {
    percent.map_or_else(|| "Battery unknown".into(), |percent| format!("Battery {percent}%"))
}

/// What the tray's icon says when it is pointed at. What was not read is left out.
pub fn tooltip(connection: Connection, percent: Option<u8>, stages: Option<&Stages>) -> String {
    let mut parts = vec![APP_NAME.to_owned()];
    if let Some(away) = away(connection) {
        parts.push(away.into());
    } else {
        parts.extend(percent.map(|percent| battery(Some(percent))));
        parts.extend(stages.and_then(active));
    }
    parts.join(" · ")
}

/// The body of the low battery notification.
pub fn battery_low(mouse: &str, percent: u8, last: bool) -> String {
    let what = if last { "It will switch off soon." } else { "Replace or recharge its battery soon." };
    format!("{mouse}: {percent}% left. {what}")
}

pub fn precision_is(on: bool) -> String {
    format!("Enhance pointer precision is {} in Windows", if on { "on" } else { "off" })
}

pub fn undone_all(time: &str) -> String {
    format!("Every setting is back as it was at {time}")
}

/// What Undo all changes would do, beside its button. `None`: this mouse was not changed.
pub fn undo_all(ahead: Option<(usize, &str)>) -> String {
    match ahead {
        None => "Myelin Mouse has not changed this mouse since it opened.".into(),
        Some((0, time)) => format!("Every setting is as it was at {time}."),
        Some((1, time)) => {
            format!("Puts every setting back to how it was at {time}. 1 setting has changed since.")
        }
        Some((n, time)) => {
            format!("Puts every setting back to how it was at {time}. {n} settings have changed since.")
        }
    }
}

pub fn not_a_stage(at: Dpi) -> String {
    format!("The mouse is set to {}, which isn't one of its stages.", dpi(at))
}

pub fn not_the_active_stage(at: Dpi, active: u8) -> String {
    format!("The mouse is set to {}, but stage {active} is active.", dpi(at))
}

pub fn tray_needed(asks: Asks, feature: &str) -> Question {
    let text = format!("{feature} needs Myelin Mouse to stay in the tray after you close the window.");
    Question { asks, title: "Keep Myelin Mouse in the tray?".into(), text, button: "Keep in tray".into() }
}

/// `None` when nothing that is on needs the tray.
pub fn tray_goes(settings: &Settings) -> Option<Question> {
    let text = match (settings.low_battery, settings.start_with_windows) {
        (false, false) => return None,
        (true, true) => {
            format!("{LOW_BATTERY} and {START_WITH_WINDOWS} need Myelin Mouse in the tray, so they switch off with it.")
        }
        (low, _) => {
            let feature = if low { LOW_BATTERY } else { START_WITH_WINDOWS };
            format!("{feature} needs Myelin Mouse in the tray, so it switches off with it.")
        }
    };
    let (title, button) = ("Switch off what needs the tray?".into(), "Switch them off".into());
    Some(Question { asks: Asks::TrayGoes, title, text, button })
}
