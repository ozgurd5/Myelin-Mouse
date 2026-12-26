//! What tests pretend, as no other program can send the real thing or no test may change it: another scale, theme or
//! contrast, where the pointer is, what the mouse does. Only in builds made for tests.

use std::sync::{Mutex, PoisonError};

use myelin_core::feature::{SettingKind, Unit};
use myelin_core::features::{power, sensitivity};
use myelin_core::{Code, SettingSpec, Value};
use myelin_host::contract::{ValueRead, WriteEvent, WritePhase};
use myelin_host::{Connection, Event};
use windows::core::w;
use windows::Win32::Foundation::{LPARAM, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, SWP_SHOWWINDOW, WINDOWPOS, WM_DPICHANGED, WM_ENDSESSION, WM_SETTINGCHANGE, WS_POPUP,
};

use super::state::{Asker, Input, State, Which};
use super::{win, Frame, Later, Row};
use crate::controls::node::Id;
use crate::screens::trial::QUESTION;

/// How confirmations are, as a test says with `messages stay`, `go` or `still`, or from the start with the variable
/// `MYELIN_MESSAGES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Messages {
    /// They go by themselves, as everywhere.
    Go,
    /// They wait until they are closed.
    Stay,
    /// They go, in a Windows in which nothing is to move.
    Still,
}

static MESSAGES: Mutex<Option<Messages>> = Mutex::new(None);

impl Messages {
    fn named(name: &str) -> Option<Self> {
        [("go", Self::Go), ("stay", Self::Stay), ("still", Self::Still)]
            .into_iter()
            .find(|(n, _)| *n == name)
            .map(|m| m.1)
    }

    pub fn now() -> Self {
        let mut now = MESSAGES.lock().unwrap_or_else(PoisonError::into_inner);
        *now.get_or_insert_with(|| {
            std::env::var("MYELIN_MESSAGES").ok().and_then(|name| Self::named(&name)).unwrap_or(Self::Go)
        })
    }

    /// The answer to the word `messages`.
    pub fn told(name: &str) -> String {
        let Some(told) = Self::named(name.trim()) else { return format!("error: messages {name}") };
        *MESSAGES.lock().unwrap_or_else(PoisonError::into_inner) = Some(told);
        "ok".into()
    }
}

/// As if the mouse worker had told it. What it told of the mouse before is forgotten without one, so it is told again
/// with it, as the worker does.
fn connection(s: &mut State, now: Connection) {
    let mut events = vec![Event::Connection(now)];
    if matches!(now, Connection::Ready | Connection::Lost) && s.model.mouse().is_none() {
        let known = s.worker.as_ref().map(|worker| worker.snapshot());
        if let Some((known, mouse)) = known.and_then(|known| Some((known.clone(), known.mouse?))) {
            events.push(Event::Mouse(mouse));
            let values = known.values.into_iter();
            events.extend(values.map(|(setting, value)| Event::Value(ValueRead { setting, value })));
            events.extend(known.battery.map(Event::Battery));
        }
    }
    s.heard(&events);
}

fn own_settings(s: &mut State) {
    let Some(known) = s.worker.as_ref().map(|worker| worker.snapshot()) else { return };
    let Some(mut mouse) = known.mouse else { return };
    let range = |min, max, step, unit| SettingKind::Range { min, max, step, unit };
    let choice = |values: &[u32]| SettingKind::Choice { values: values.to_vec(), unit: Unit::Hz };
    let own = [
        ("tilt_wheel_speed", range(1, 10, 1, Unit::None), Some(Value::Number(5))),
        ("lift_height", SettingKind::Level { min: 1 }, None),
        ("channel", SettingKind::Switch, Some(Value::Switch(false))),
        ("performance.debounce", choice(&[2, 4, 8]), Some(Value::Number(4))),
        ("performance.filter", choice(&(1..=20).map(|n| n * 1000).collect::<Vec<_>>()), Some(Value::Number(3000))),
        ("buttons.wake_on_lift", SettingKind::Switch, Some(Value::Switch(true))),
        ("lighting.logo.brightness", SettingKind::Level { min: 0 }, Some(Value::Level(153))),
        ("power.wake_time", range(5, 120, 5, Unit::Seconds), Some(Value::Number(30))),
        ("power.charging_cycles", SettingKind::Readout { unit: Unit::None }, Some(Value::Number(112))),
    ];
    let mut values = known.values;
    for (id, kind, value) in own {
        let writable = !matches!(kind, SettingKind::Readout { .. });
        let id = id.to_owned();
        values.extend(value.map(|value| (id.clone(), value)));
        let name = myelin_core::feature::Name::plain(&id);
        mouse.settings.push(SettingSpec {
            id,
            name,
            kind,
            readable: true,
            writable,
            restorable: false,
            restore_order: 0,
        });
    }
    mouse.unreachable.push("channel".into());
    let values = values.into_iter().map(|(setting, value)| Event::Value(ValueRead { setting, value }));
    s.heard(&[Event::Mouse(mouse)].into_iter().chain(values).collect::<Vec<_>>());
}

/// A write of this setting that ended so.
fn written(s: &mut State, setting: &str, phase: impl FnOnce(Value) -> (Value, WritePhase)) {
    let Some(before) = s.model.value(setting).cloned() else { return };
    let (value, phase) = phase(before);
    s.heard(&[Event::Write(WriteEvent { ticket: 0, setting: setting.into(), value, undo: false, phase })]);
}

impl Frame {
    /// As if the mouse had settings of its own, one of each kind, one that is not read and one out of reach.
    pub fn show_own_settings(&self) {
        self.with(own_settings);
    }

    /// Windows is about to show the window behind another one. If a test wants it so, that one is gone by now.
    pub(super) fn about_to_show(&self, lp: LPARAM) {
        // SAFETY: with this message Windows gives a structure that lives until the answer, and that may be changed.
        let to = unsafe { &mut *(lp.0 as *mut WINDOWPOS) };
        if !to.flags.contains(SWP_SHOWWINDOW) || !self.behind_none.take() {
            return;
        }
        let other = win::New {
            class: w!("STATIC"),
            title: "",
            style: WS_POPUP,
            extra: Default::default(),
            place: Some(RECT::default()),
            parent: None,
            number: 0,
        };
        if let Some(other) = win::create(&other) {
            // SAFETY: only a number is passed.
            let _ = unsafe { DestroyWindow(other) };
            to.hwndInsertAfter = other;
        }
    }

    /// The words are the same in `tests/common`.
    pub(super) fn pretend(&self, what: usize, value: isize) -> isize {
        match what {
            // A screen of another scale, for every window.
            1 => {
                let before = self.dpi.get() as i32;
                let windows = self.read(|s| [s.window(Which::Main), s.window(Which::Features)]).unwrap_or_default();
                for window in windows.into_iter().flatten() {
                    let mut r = win::place_of(window);
                    let larger = |size: i32| (size * value as i32 + before / 2) / before;
                    (r.right, r.bottom) = (r.left + larger(r.right - r.left), r.top + larger(r.bottom - r.top));
                    let both = value as usize & 0xFFFF;
                    win::send(window, WM_DPICHANGED, both << 16 | both, &raw const r as isize);
                }
            }
            3 => {
                let now = [
                    Connection::Looking,
                    Connection::Ready,
                    Connection::NoMouse,
                    Connection::Asleep,
                    Connection::SynapseRunning,
                    Connection::Lost,
                ][value as usize % 6];
                self.with(|s| connection(s, now));
            }
            // The pointer: x and y in the window that `value` names in its highest part.
            5 => {
                let which = if value >> 32 == 0 { Which::Main } else { Which::Page };
                let p = POINT { x: i32::from(value as i16), y: i32::from((value >> 16) as i16) };
                self.with(|s| s.pretended_pointer = true);
                self.input(Input::Moved(which, p.x, p.y));
            }
            // The active stage was changed to 800 DPI.
            6 => {
                self.with(|s| {
                    written(s, sensitivity::STAGES, |before| {
                        let mut after = before.clone();
                        if let Value::Stages(stages) = &mut after {
                            let active = usize::from(stages.active).saturating_sub(1);
                            stages.stages[active] = myelin_core::value::Dpi { x: 800, y: 800 };
                        }
                        (after.clone(), WritePhase::Confirmed { before: Some(before), after })
                    });
                });
            }
            // The mouse did not answer when the sleep timer was changed; or, counted from 1, one of "Also on this mouse".
            7 => {
                self.with(|s| {
                    let nth = (value as usize).checked_sub(1);
                    let own = nth.and_then(|nth| Some(s.model.also_on(s.now).get(nth)?.id.clone()));
                    written(s, own.as_deref().unwrap_or(power::SLEEP), |before| {
                        let failed = WritePhase::Failed { code: Code::Asleep, detail: String::new(), value_now: None };
                        (before, failed)
                    });
                });
            }
            8 => self.input(Input::Acted(Which::Page, QUESTION)),
            // Windows sends something in the middle of a change: a real call, while everything is held.
            10 => {
                self.forced.set(Some(value != 0));
                let hidden = self.hidden.get();
                let during = self.with(|s| {
                    let before = s.theme;
                    win::send(hidden, WM_SETTINGCHANGE, 0, 0);
                    win::send(hidden, win::registered("TaskbarCreated"), 0, 0);
                    if let Some(window) = s.window(Which::Main) {
                        let r = win::place_of(window);
                        // It sends its messages before it returns.
                        win::move_to(window, RECT { right: r.right + 20, ..r });
                    }
                    win::draw_now(hidden);
                    s.theme == before
                });
                return isize::from(during == Some(true));
            }
            // The tray wants its menu there on the screen.
            15 => {
                self.with(|s| {
                    let mut rows = vec![Row::new(Id("tray.open", 0), "Open Myelin Mouse")];
                    rows.extend(s.background.iter().flat_map(|background| background.menu_rows(&s.model)));
                    let mut later = Later::default();
                    later.menu(rows, value as i16 as i32, (value >> 16) as i32);
                    s.wanted(Asker::Background, later);
                });
            }
            // The computer is shut down in the middle of a change.
            16 => {
                let hidden = self.hidden.get();
                self.with(|_| win::send(hidden, WM_ENDSESSION, 1, 0));
            }
            // What still waits to be dealt with, in Windows' own marks; 0 for nothing.
            17 => {
                use windows::Win32::UI::WindowsAndMessaging::{GetQueueStatus, QS_INPUT, QS_PAINT, QS_POSTMESSAGE};
                // SAFETY: only a number is passed.
                return (unsafe { GetQueueStatus(QS_INPUT | QS_PAINT | QS_POSTMESSAGE) } >> 16) as isize;
            }
            // The keyboard goes to the control of the page with this number, as if a screen reader had asked.
            18 => {
                let id = self.read(|s| {
                    let page = s.surface(Which::Page)?;
                    page.nodes.iter().map(|n| n.id).find(|&id| super::speak::number_of(id) as isize == value)
                });
                self.input(Input::Focus(Which::Page, id.flatten()));
            }
            // Another mouse, which has nothing for the screen with this number.
            19 => {
                self.with(|s| {
                    s.without = super::ScreenId::ALL.get(value as usize).copied();
                    s.lay_out();
                });
            }
            20 => self.show_own_settings(),
            // How often the tray was given this message.
            21 => return self.read(|s| s.given.get(&(value as u32)).copied()).flatten().unwrap_or(0),
            // Another program closes its menu while the window is being shown.
            22 => self.behind_none.set(true),
            // The pointer left the window with its parts, or with 1 the page.
            23 => self.with(|s| s.gone(if value == 0 { Which::Main } else { Which::Page })).unwrap_or_default(),
            _ => return -1,
        }
        0
    }
}
