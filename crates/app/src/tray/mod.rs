//! What goes on without the window: the icon beside the clock with its tooltip and its menu, and the rows of the menu
//! behind the three dots that belong to it. The switches themselves, their questions and the notifications are the
//! model's.
//!
//! Nothing here looks again and again. The mouse and the settings come with [`changed`](Background::changed), and the
//! colors, the scale and the taskbar as messages of Windows to the hidden window.

mod icon;
mod look;

use myelin_host::settings::Change;
use myelin_host::tray_draw::{draw, Click, Shows, Style};
use myelin_host::{Event, Worker};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Shell::{NINF_KEY, NIN_SELECT};
use windows::Win32::UI::WindowsAndMessaging::{
    WM_APP, WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_MBUTTONUP, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE,
    WM_THEMECHANGED,
};

use crate::controls::node::{Action, Id};
use crate::frame::{win, Background, Feature, Later, Row};
use crate::model::{words, Model};
use icon::Icon;
use look::Taskbar;

const KEEP: Id = Id("tray.keep", 0);
const START: Id = Id("tray.start", 0);
const LOW: Id = Id("tray.low", 0);
const ICON: Id = Id("tray.icon", 0);
/// With the place of the choice in `Shows::ALL`.
const SHOWS: &str = "tray.shows";
const BATTERY: Id = Id("tray.battery", 0);
const OPEN: Id = Id("tray.open", 0);
const QUIT: Id = Id("tray.quit", 0);

const KEEP_IN_TRAY: &str = "Keep Myelin Mouse in the tray";
const TRAY_ICON: &str = "Tray icon";

/// The first message of the program to itself, once the window was opened: from then on the icon is there.
const BEGIN: u32 = WM_APP + 7;
/// The icon was chosen with the keyboard.
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;

/// Its rows in the list of everything the program does.
const FEATURES: [Feature; 4] = [
    Feature {
        name: KEEP_IN_TRAY,
        commands: &[],
        text:
            "Closing the window leaves the program beside the clock instead of ending it. Windows may put a new icon \
               in the hidden icons (^); drag it onto the taskbar to keep it in sight.",
    },
    Feature {
        name: "Icon beside the clock",
        commands: &[],
        text:
            "Its tooltip tells the battery and the active stage, or why the mouse can't be reached. A left click opens \
               the window. A right click opens a menu with the battery, Open Myelin Mouse and Quit.",
    },
    Feature {
        name: TRAY_ICON,
        commands: &[],
        text: "What the icon shows: the mouse, its battery, the battery as a number, the active stage, or two of them.",
    },
    Feature {
        name: words::START_WITH_WINDOWS,
        commands: &[],
        text: "Starts in the tray when you sign in, without opening the window. Needs the tray.",
    },
];

fn name_of(shows: Shows) -> &'static str {
    match shows {
        Shows::Mouse => "Mouse",
        Shows::Battery => "Battery",
        Shows::Number => "Battery number",
        Shows::MouseBattery => "Mouse and battery",
        Shows::Stage => "Active stage",
        Shows::StageBattery => "Stage and battery",
    }
}

/// The menu of the icon. Its first row is only to be read: the battery, or why the mouse cannot be reached. A mouse
/// without a battery has nothing to tell there.
fn menu(model: &Model) -> Vec<Row> {
    let told = match words::away(model.connection()) {
        Some(away) => Some(away.into()),
        None => model.has_battery().then(|| words::battery(model.battery())),
    };
    let told = told.map(|told| [Row { enabled: false, ..Row::new(BATTERY, told) }, Row::line()]);
    let rows = [Row::new(OPEN, "Open Myelin Mouse"), Row::new(QUIT, "Quit")];
    told.into_iter().flatten().chain(rows).collect()
}

/// The rows of the menu behind the three dots. What tells of a battery is not offered for a mouse that has none; the
/// icon then shows what is left of the choice, and that is the one ticked.
fn rows(model: &Model) -> Vec<Row> {
    let (settings, battery) = (model.settings(), model.has_battery());
    let shown = look::known(settings.icon_shows, battery, true);
    let choices = (0..)
        .zip(Shows::ALL)
        .filter(|&(_, shows)| look::known(shows, battery, true) == shows)
        .map(|(at, shows)| Row { ticked: shows == shown, ..Row::new(Id(SHOWS, at), name_of(shows)) });
    let mut rows = vec![
        Row { ticked: settings.tray, ..Row::new(KEEP, KEEP_IN_TRAY) },
        Row { ticked: settings.start_with_windows, ..Row::new(START, words::START_WITH_WINDOWS) },
    ];
    if battery {
        rows.push(Row { ticked: settings.low_battery, ..Row::new(LOW, words::LOW_BATTERY) });
    }
    rows.push(Row { rows: choices.collect(), ..Row::new(ICON, TRAY_ICON) });
    rows
}

/// The icon was used. `event` is what was done with it, and the place on the screen is that of the pointer, or of
/// the icon when it was the keyboard.
fn used(event: u32, (x, y): (i32, i32), model: &Model, later: &mut Later) {
    let style = Style::usual();
    let click = match event {
        NIN_SELECT | NIN_KEYSELECT => style.left_click,
        WM_MBUTTONUP => style.middle_click,
        WM_CONTEXTMENU => return later.menu(menu(model), x, y),
        _ => return,
    };
    match click {
        Click::Open => later.open_window(),
        Click::Nothing => {}
    }
}

pub struct Tray {
    /// The hidden window, which hears of the icon.
    window: HWND,
    /// `None` while the tray is off.
    shown: Option<(Icon, Taskbar)>,
    new_taskbar: u32,
}

impl Tray {
    /// The icon comes with the first messages, so that the window does not wait for the taskbar.
    pub fn new(window: HWND) -> Self {
        win::post(window, BEGIN, 0, 0);
        Self { window, shown: None, new_taskbar: icon::new_taskbar(window) }
    }

    fn show(&mut self, model: &Model) {
        if let Some((icon, taskbar)) = &mut self.shown {
            let look = look::look(model, *taskbar, Style::usual());
            icon.show(draw(&look), look.size, model.tooltip());
        }
    }
}

impl Background for Tray {
    fn event(&mut self, _: &Event, _: &Model, _: &mut Later) {}

    fn message(&mut self, message: u32, wp: WPARAM, lp: LPARAM, model: &Model, later: &mut Later) -> Option<LRESULT> {
        let system = model.system();
        match message {
            icon::USED => {
                let place = (i32::from(wp.0 as i16), i32::from((wp.0 >> 16) as i16));
                used(lp.0 as u32 & 0xFFFF, place, model, later);
            }
            BEGIN => self.changed(model),
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
                if let Some((_, taskbar)) = &mut self.shown {
                    taskbar.colors_changed(system);
                }
                self.show(model);
            }
            WM_DPICHANGED => {
                if let Some((_, taskbar)) = &mut self.shown {
                    taskbar.scaled(wp.0 as u32 & 0xFFFF);
                }
                self.show(model);
            }
            WM_DISPLAYCHANGE => {
                if let Some((_, taskbar)) = &mut self.shown {
                    *taskbar = Taskbar::now(system);
                }
                self.show(model);
            }
            _ if message == self.new_taskbar => {
                if let Some((icon, taskbar)) = &mut self.shown {
                    *taskbar = Taskbar::now(system);
                    let look = look::look(model, *taskbar, Style::usual());
                    icon.renew(draw(&look), look.size, model.tooltip());
                }
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn changed(&mut self, model: &Model) {
        if model.settings().tray {
            self.shown.get_or_insert_with(|| (Icon::new(self.window), Taskbar::now(model.system())));
            self.show(model);
        } else {
            self.shown = None;
        }
    }

    fn menu_rows(&self, model: &Model) -> Vec<Row> {
        rows(model)
    }

    fn action(&mut self, action: Action, model: &mut Model, _: &Worker, later: &mut Later) {
        let settings = model.settings();
        let change = match action.id {
            KEEP => Change::Tray(!settings.tray),
            START => Change::StartWithWindows(!settings.start_with_windows),
            LOW => Change::LowBattery(!settings.low_battery),
            Id(SHOWS, at) => match Shows::ALL.get(usize::from(at)) {
                Some(&shows) if shows != settings.icon_shows => Change::IconShows(shows),
                _ => return,
            },
            OPEN => return later.open_window(),
            QUIT => return later.quit(),
            _ => return,
        };
        if let Some(question) = model.change(change) {
            later.ask_model(question);
        }
    }

    fn stays(&self, model: &Model) -> bool {
        model.settings().tray
    }

    fn features(&self) -> &'static [Feature] {
        &FEATURES
    }
}

// The model needs a Windows it can ask.
#[cfg(all(test, feature = "recorded"))]
mod tests {
    use std::sync::Arc;

    use myelin_core::feature::{Name, SettingKind, SettingSpec, Unit};
    use myelin_core::features::{identity, power};
    use myelin_host::contract::{Battery, Connection, MouseInfo, Snapshot};
    use myelin_host::settings::Store;
    use myelin_host::system::pretended::Pretended;

    use super::*;

    /// A mouse that answers and has only these settings, and a person who chose that the icon shows this.
    fn model(settings: &[&str], shows: Shows) -> Model {
        let spec = |id: &&str| SettingSpec {
            id: (*id).into(),
            name: Name::plain(*id),
            kind: SettingKind::Readout { unit: Unit::None },
            readable: true,
            writable: false,
            restorable: false,
            restore_order: 0,
        };
        let mouse = MouseInfo {
            name: "A mouse".into(),
            vendor_id: 0,
            product_id: 0,
            connection: "cable".into(),
            drawing: None,
            settings: settings.iter().map(spec).collect(),
            unreachable: Vec::new(),
        };
        let snapshot = Snapshot {
            connection: Connection::Ready,
            mouse: Some(mouse),
            values: Default::default(),
            battery: None,
            lighting: Default::default(),
            supported: Vec::new(),
        };
        let file = std::env::temp_dir().join(format!("myelin-tray-{}-{}.ini", std::process::id(), settings.len()));
        let text = format!("keep_in_tray = yes\nlow_battery = yes\ntray_icon = {}\n", shows.name());
        std::fs::write(&file, text).expect("written");
        let store = Store::open(file.clone());
        std::fs::remove_file(&file).expect("it was read");
        Model::new(snapshot, store, Arc::new(Pretended::default()))
    }

    fn texts(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|row| row.text.as_str()).collect()
    }

    #[test]
    fn what_tells_of_a_battery_is_left_out_for_a_mouse_without_one() {
        let without = model(&[identity::SETTING], Shows::StageBattery);
        assert_eq!(texts(&menu(&without)), ["Open Myelin Mouse", "Quit"]);
        let all = rows(&without);
        assert_eq!(texts(&all), [KEEP_IN_TRAY, words::START_WITH_WINDOWS, TRAY_ICON]);
        let choices = &all[2].rows;
        assert_eq!(texts(choices), ["Mouse", "Active stage"]);
        assert_eq!([choices[0].ticked, choices[1].ticked], [false, true], "what is left of stage and battery");
        for choice in choices {
            let Some(Id(SHOWS, at)) = choice.id else { panic!("a choice") };
            assert_eq!(name_of(Shows::ALL[usize::from(at)]), choice.text, "it still chooses what it says");
        }
        assert_eq!(without.settings().icon_shows, Shows::StageBattery, "kept for a mouse that has one");
    }

    #[test]
    fn a_battery_that_was_not_read_yet_is_unknown() {
        let mut with = model(&[identity::SETTING, power::BATTERY], Shows::Battery);
        assert_eq!(texts(&menu(&with)), ["Battery unknown", "", "Open Myelin Mouse", "Quit"]);
        let all = rows(&with);
        assert_eq!((texts(&all)[2], all[3].rows.len()), (words::LOW_BATTERY, 6));
        assert!(all[2].ticked && all[3].rows[1].ticked);
        with.apply(&Event::Battery(Battery { percent: 41, at_ms: 0 }));
        assert_eq!(texts(&menu(&with))[0], "Battery 41%");
        with.apply(&Event::Connection(Connection::NoMouse));
        assert_eq!(texts(&menu(&with))[0], "No mouse");
    }
}
