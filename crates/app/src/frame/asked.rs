//! What a test may ask the program about itself, through the pipe of the host's `steer`. Only in builds made for tests.
//!
//! | Words | Answer, in JSON |
//! |---|---|
//! | `parts`, `parts features` | every node of the main window with its page, or of Features, as a screen reader is told it |
//! | `state` | what is open, where the keyboard is, the messages, and what the program thinks the mouse holds |
//! | `tables` | the colors, the commands with their keys, the rows of Features, the sizes |
//! | `keys`, `keys 16 65`, `keys real` | `ok`. From now on no key is held, only these, or those of the real keyboard again |
//! | `messages stay`, `messages go`, `messages still` | `ok`. The next confirmations wait until they are closed, go by themselves, or go in a Windows without movement |
//!
//! A build that has only the fault switch, and with it the real mouse, answers `parts`, `state` and `keys`.
//!
//! `state` tells when to go on and why something failed. What a person sees is shown by `parts` or by a picture.

mod parts;
#[cfg(feature = "recorded")]
mod tables;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use myelin_core::Value;
use myelin_host::{steer, Connection};
use serde_json::{json, Value as Json};
use windows::Win32::Foundation::{HWND, RECT};

use super::state::{State, Which};
use super::theme::Theme;
use super::{hidden, speak, win, Frame};
use crate::model::notices::{self, Help};

/// The hidden window, once it is there.
static WINDOW: AtomicUsize = AtomicUsize::new(0);
/// So long the program may be busy, or not have begun.
const PATIENCE: Duration = Duration::from_secs(10);

/// What a message of a test brings along, and where the answer goes.
pub struct Asked {
    word: &'static str,
    rest: String,
    answer: Option<String>,
}

/// From now on it can be asked. Whoever asks before the windows are there waits for them.
pub fn listen() {
    for word in [
        "parts",
        "state",
        #[cfg(feature = "recorded")]
        "tables",
    ] {
        steer::also(word, move |rest| ask(word, rest));
    }
    #[cfg(feature = "recorded")]
    steer::also("messages", super::pretend::Messages::told);
    steer::also("keys", |rest| {
        let keys: Result<Vec<u16>, _> = rest.split_whitespace().map(str::parse).collect();
        match keys {
            Ok(keys) => win::hold(Some(keys)),
            Err(_) if rest.trim() == "real" => win::hold(None),
            Err(why) => return format!("error: keys {rest}: {why}"),
        }
        "ok".into()
    });
}

pub fn listen_in(window: HWND) {
    WINDOW.store(window.0 as usize, Ordering::Release);
}

/// The nodes belong to the thread of the windows, so it is asked with a message.
fn ask(word: &'static str, rest: &str) -> String {
    const SILENT: &str = "error: the program does not answer";
    let end = Instant::now() + PATIENCE;
    let mut asked = Box::new(Asked { word, rest: rest.to_owned(), answer: None });
    while Instant::now() < end {
        let window = HWND(WINDOW.load(Ordering::Acquire) as *mut _);
        if !window.is_invalid() {
            let to = Box::into_raw(asked);
            if !win::send_within(window, hidden::ASKED, 0, to as isize, end.saturating_duration_since(Instant::now())) {
                // The windows may still come to it, and write there. So it is never given back.
                return SILENT.into();
            }
            // SAFETY: it was made a box above, and with the answer the windows are done with it.
            asked = unsafe { Box::from_raw(to) };
        }
        // In the middle of a change nothing can be read.
        if let Some(answer) = asked.answer.take() {
            return answer;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    SILENT.into()
}

impl Frame {
    pub(super) fn asked(&self, asked: &mut Asked) {
        let Ok(fields) = self.fields.try_borrow() else {
            return;
        };
        asked.answer = self.read(|s| match (asked.word, asked.rest.trim()) {
            ("state", "") => state(s, self.dpi.get(), self.family).to_string(),
            ("parts", "") => parts::parts(s, &[Which::Main, Which::Page], &fields).to_string(),
            ("parts", "features") => parts::parts(s, &[Which::Features], &[]).to_string(),
            #[cfg(feature = "recorded")]
            ("tables", "") => tables::tables(s).to_string(),
            (word, rest) => format!("error: not understood: {word} {rest}"),
        });
    }
}

/// The last times that the keyboard went somewhere else, and what sent it there.
#[cfg(feature = "recorded")]
fn moves(s: &State) -> &[String] {
    &s.moves[s.moves.len().saturating_sub(12)..]
}

#[cfg(not(feature = "recorded"))]
fn moves(_: &State) -> &[String] {
    &[]
}

const fn name_of(which: Which) -> &'static str {
    match which {
        Which::Main => "main",
        Which::Page => "page",
        Which::Features => "features",
    }
}

/// `left, top, right, bottom` on the screen.
fn corners(r: RECT) -> [i32; 4] {
    [r.left, r.top, r.right, r.bottom]
}

fn state(s: &State, dpi: u32, family: &str) -> Json {
    let model = &s.model;
    let messages: Vec<Json> = model
        .notices()
        .iter()
        .map(|notice| {
            json!({
                "id": notice.id,
                "kind": match notice.kind {
                    notices::Kind::Done => "done",
                    notices::Kind::Row => "row",
                    notices::Kind::Failed => "failed",
                },
                "text": notice.text,
                "button": notice.help().map(|help| match help {
                    Help::Undo => "Undo",
                    Help::TryAgain => "Try again",
                }),
                "setting": notice.about().map(|about| &about.setting),
                "stage": notice.about().and_then(|about| about.stage),
            })
        })
        .collect();
    let snapshot = model.snapshot();
    // Not who the mouse is: a failed trial on somebody's mouse would print its serial number.
    let holds: BTreeMap<&String, _> =
        snapshot.values.iter().filter(|(_, value)| !matches!(value, Value::Identity(_))).collect();
    let settings = model.settings();
    let writing: BTreeMap<&String, _> =
        snapshot.values.keys().filter_map(|setting| Some((setting, model.writing(setting)?))).collect();
    let (which, id) = s.focus;
    let node = s.node(which, id);
    let page = s.window(Which::Page).zip(s.surface(Which::Page));
    json!({
        "open": s.main.is_some(),
        "screen": s.now.name(),
        "features": s.features.is_some(),
        "menu": s.menu.map(speak::automation_id),
        "asking": s.asking,
        "explained": s.explained.map(speak::automation_id),
        "keyboard": {
            "window": name_of(which),
            "id": speak::automation_id(id),
            "name": node.map(|node| &node.name),
            // It is shown only to somebody who uses it.
            "shown": s.by_keyboard,
        },
        "moved": moves(s),
        "page": page.map(|(window, page)| json!({
            "place": corners(win::place_of(window)),
            "high": page.high,
            "seen": page.seen,
            "down": page.down,
        })),
        "theme": theme_of(&s.theme),
        "dark_menus": super::win::MENUS_ARE_DARK.load(Ordering::Relaxed),
        "dpi": dpi,
        "font": family,
        "messages": messages,
        "time_left": s.time_left(),
        // The window that tells when the pointer leaves it.
        "tracking": s.tracking.map(name_of),
        "connection": match model.connection() {
            Connection::Looking => "looking",
            Connection::Ready => "ready",
            Connection::NoMouse => "no mouse",
            Connection::Asleep => "asleep",
            Connection::SynapseRunning => "synapse",
            Connection::Lost => "lost",
        },
        "read": s.has_first_values(),
        "mouse": model.mouse().map(|mouse| json!({
            "name": mouse.name,
            "over": mouse.connection,
            "unreachable": mouse.unreachable,
        })),
        "holds": holds,
        "writing": writing,
        "battery": model.battery(),
        "undo_all": model.undo_all_question().map(|question| question.text),
        "settings": {
            "tray": settings.tray,
            "low_battery": settings.low_battery,
            "low_battery_at": settings.low_battery_at,
            "start_with_windows": settings.start_with_windows,
            "icon_shows": settings.icon_shows.name(),
        },
        "pointer_precision": model.pointer_precision(),
        "tooltip": model.tooltip(),
    })
}

fn theme_of(theme: &Theme) -> &'static str {
    match theme {
        Theme { contrast: true, .. } => "contrast",
        Theme { dark: true, .. } => "dark",
        _ => "light",
    }
}
