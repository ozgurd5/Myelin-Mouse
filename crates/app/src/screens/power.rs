//! Power: the battery, when the mouse sleeps and saves, and the notification when the battery gets low.

use std::time::UNIX_EPOCH;

use myelin_core::feature::SettingKind;
use myelin_core::features::power::{BATTERY, LOW_POWER, SLEEP};
use myelin_core::value::percent_of;
use myelin_core::Value;
use myelin_host::settings::Change;
use myelin_host::{Event, Worker};

use crate::controls::node::{Action, Id, Tone, What};
use crate::controls::range::Range;
use crate::controls::ui::{RangeRow, Ui};
use crate::frame::{Feature, Later, Screen, ScreenId};
use crate::model::notices::About;
use crate::model::numbers::{lowest_percent, number};
use crate::model::{words, Model};

const SLEEP_AFTER: Id = Id("sleep", 0);
const LOW_FROM: Id = Id("low_power", 0);
const NOTIFY: Id = Id("notify", 0);
const NOTIFY_AT: Id = Id("notify_at", 0);

const SLEEP_MEANS: &str =
    "How long the mouse waits without moving before it sleeps to save battery. Any movement or click wakes it.";
const LOW_MEANS: &str = "Below this battery level the mouse switches to its low power mode.";
const NOTIFY_MEANS: &str = "A Windows notification when the battery gets low. Needs Myelin Mouse to stay in the tray.";
const NEEDS_TRAY: &str = "Needs Myelin Mouse in the tray, which is off. Switching this on asks to turn it on.";

#[derive(Default)]
pub struct Power;

/// A slider with its box for a setting of the mouse. `held` is what it shows; `None` while that is not known.
fn range(model: &Model, ui: &mut Ui, setting: &str, held: Option<f64>, row: RangeRow) {
    let row = RangeRow { writing: model.writing(setting).is_some(), usable: model.is_usable(setting), ..row };
    ui.range(if held.is_some() {
        row
    } else {
        // No number stands there that nobody has read.
        let range =
            Range::even((row.range.low, row.range.high), row.range.step, row.range.low, |_| words::UNKNOWN.into());
        RangeRow { limits: words::UNKNOWN, boxed: |_| String::new(), range, ..row }
    });
    if !model.reaches(setting) {
        ui.words(words::ONLY_RECEIVER, Tone::Muted);
    }
}

/// A level that the mouse keeps in 256 steps, shown in percent.
pub(super) fn percent(model: &Model, ui: &mut Ui, setting: &str, (id, name, means): (Id, &str, &str)) {
    let Some(&SettingKind::Level { min }) = model.kind(setting) else { return };
    let held = match model.shown(setting) {
        Some(&Value::Level(level)) => Some(f64::from(percent_of(level))),
        _ => None,
    };
    let low = f64::from(lowest_percent(min));
    let row = RangeRow {
        id,
        name,
        explained: Some(means),
        limits: &format!("{low}% to 100%"),
        range: Range::even((low, 100.0), 1.0, held.unwrap_or(low), |percent| format!("{percent}%")),
        boxed: |percent| percent.to_string(),
        unit: "%",
        writing: false,
        usable: true,
    };
    range(model, ui, setting, held, row);
}

/// Writes what somebody did with the slider or its box. What is no number writes nothing.
pub(super) fn set(model: &mut Model, worker: &Worker, setting: &str, what: &What) {
    let value = match what {
        What::Slid(to) => model.typed(setting, &to.to_string()),
        What::Typed(text) => model.typed(setting, text),
        _ => None,
    };
    if let Some(value) = value {
        model.write(worker, setting, value);
    }
}

/// The time in the box, in minutes with two places at most: "4.83".
fn minutes(at: f64) -> String {
    ((at * 100.0).round() / 100.0).to_string()
}

fn battery(model: &Model, ui: &mut Ui, now_ms: u64) {
    if model.kind(BATTERY).is_none() {
        return;
    }
    ui.heading("Battery");
    let read = model.battery_read(now_ms);
    if let Some((_, Some(left))) = read {
        ui.again_after(left);
    }
    ui.line(28, |line| {
        let (Some(percent), Some((read, _))) = (model.battery(), read) else {
            return line.words(words::UNKNOWN, Tone::Muted);
        };
        line.big(&format!("{percent}%"), Tone::Text);
        line.gap(14);
        line.battery(percent);
        line.gap(14);
        if model.battery_is_low() {
            line.mark('\u{E7BA}', Tone::Notice);
            line.gap(8);
            line.words("Low", Tone::Text);
            line.gap(14);
        }
        line.words(&read, Tone::Muted);
    });
}

fn sleep(model: &Model, ui: &mut Ui) {
    let Some(&SettingKind::Range { min, max, step, .. }) = model.kind(SLEEP) else { return };
    let held = match model.shown(SLEEP) {
        Some(&Value::Number(seconds)) => Some(seconds),
        _ => None,
    };
    // The knob and the box tell only nearly what lies between two steps.
    let between = held.filter(|seconds| seconds.abs_diff(min) % step.max(1) != 0);
    let [low, high, step] = [min, max, step].map(|seconds| f64::from(seconds) / 60.0);
    let limits = between.map_or_else(
        || format!("{} to {} minutes", minutes(low), minutes(high)),
        |seconds| format!("now {}", words::duration(seconds)),
    );
    let held = held.map(|seconds| f64::from(seconds) / 60.0);
    let row = RangeRow {
        id: SLEEP_AFTER,
        name: "Sleep after",
        explained: Some(SLEEP_MEANS),
        limits: &limits,
        range: Range::even((low, high), step, held.unwrap_or(low), |at| words::duration((at * 60.0).round() as u32)),
        boxed: minutes,
        unit: "min",
        writing: false,
        usable: true,
    };
    range(model, ui, SLEEP, held, row);
}

fn notification(model: &Model, ui: &mut Ui) {
    // It tells of a battery, and this mouse has none.
    if !model.has_battery() {
        return;
    }
    let settings = model.settings();
    ui.heading("Notification");
    ui.line(32, |line| {
        line.check(NOTIFY, words::LOW_BATTERY, settings.low_battery);
        line.gap(8);
        line.help(words::LOW_BATTERY, NOTIFY_MEANS);
    });
    ui.line(28, |line| {
        line.words("Notify me at", if settings.low_battery { Tone::Text } else { Tone::Off });
        line.gap(12);
        let at = line.number(NOTIFY_AT, "Notify me at, %", settings.low_battery_at.to_string(), 56);
        if !settings.low_battery {
            at.usable(false).helped("Low battery notification is off.");
        }
        line.gap(12);
        line.words("%", Tone::Muted);
        line.gap(12);
        line.words("You'll get a second one at 5%.", Tone::Muted);
    });
    if !settings.tray {
        ui.gap(8);
        ui.words(NEEDS_TRAY, Tone::Muted);
    }
}

fn lay_out(model: &Model, ui: &mut Ui, now_ms: u64) {
    let sleeps = model.kind(SLEEP).is_some() || model.kind(LOW_POWER).is_some();
    ui.sentence(match (model.has_battery(), sleeps) {
        (true, true) => "Battery and sleep. The mouse keeps these itself.",
        (false, _) => "Sleep. The mouse keeps this itself.",
        (true, false) => "The battery of the mouse.",
    });
    battery(model, ui, now_ms);
    if sleeps {
        ui.heading("Sleep");
        sleep(model, ui);
        percent(model, ui, LOW_POWER, (LOW_FROM, "Low power mode from", LOW_MEANS));
    }
    notification(model, ui);
}

impl Screen for Power {
    fn id(&self) -> ScreenId {
        ScreenId::Power
    }

    fn layout(&mut self, model: &Model, ui: &mut Ui) {
        lay_out(model, ui, UNIX_EPOCH.elapsed().map_or(0, |since| since.as_millis() as u64));
    }

    fn action(&mut self, action: Action, model: &mut Model, worker: &Worker, later: &mut Later) {
        match (action.id, action.what) {
            (SLEEP_AFTER, what) => set(model, worker, SLEEP, &what),
            (LOW_FROM, what) => set(model, worker, LOW_POWER, &what),
            (NOTIFY, What::Pressed) => {
                if let Some(question) = model.change(Change::LowBattery(!model.settings().low_battery)) {
                    later.ask_model(question);
                }
            }
            (NOTIFY_AT, What::Typed(text)) => {
                // What is no whole number is no level either.
                let percent = number(&text, "%").filter(|percent| percent.fract() == 0.0).unwrap_or(0.0);
                model.change(Change::LowBatteryAt(percent as u8));
            }
            _ => {}
        }
    }

    fn event(&mut self, _: &Event, _: &Model) {}

    fn control(&mut self, about: &About) -> Option<Id> {
        match about.setting.as_str() {
            SLEEP => Some(SLEEP_AFTER),
            LOW_POWER => Some(LOW_FROM),
            _ => None,
        }
    }

    fn features(&self) -> &'static [Feature] {
        &[
            Feature {
                name: "Sleep after",
                commands: &[],
                text: "How long the mouse waits before it sleeps: 1 to 15 minutes.",
            },
            Feature {
                name: "Low power mode from",
                commands: &[],
                text: "Below this battery level the mouse switches to its low power mode.",
            },
            Feature {
                name: "Low battery notification",
                commands: &[],
                text: "A Windows notification at the level you choose, and one more at 5%. Needs the tray.",
            },
        ]
    }
}

/// The pages of a mouse made by hand, for what the recorded one cannot be.
#[cfg(all(test, feature = "recorded"))]
pub(super) mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use myelin_core::feature::{Name, SettingSpec, Unit};
    use myelin_host::contract::{Battery, Connection, MouseInfo, Snapshot};
    use myelin_host::settings::Store;
    use myelin_host::system::pretended::Pretended;

    use super::*;
    use crate::controls::node::Node;
    use crate::controls::ui::{AtHand, Page};
    use crate::frame::draw::Kit;

    /// Everything known of a mouse with these settings, of which it holds the values. It does not reach those of `far`.
    pub(in crate::screens) fn snapshot(settings: Vec<(&str, SettingKind, Value)>, far: &[&str]) -> Snapshot {
        let spec = |(id, kind, _): &(&str, SettingKind, Value)| SettingSpec {
            id: (*id).into(),
            name: Name::plain(*id),
            kind: kind.clone(),
            readable: true,
            writable: true,
            restorable: true,
            restore_order: 0,
        };
        let mouse = MouseInfo {
            name: "A mouse".into(),
            vendor_id: 0,
            product_id: 0,
            connection: "bluetooth".into(),
            drawing: None,
            settings: settings.iter().map(spec).collect(),
            unreachable: far.iter().map(|id| (*id).into()).collect(),
        };
        Snapshot {
            connection: Connection::Ready,
            mouse: Some(mouse),
            values: settings.into_iter().map(|(id, _, value)| (id.to_owned(), value)).collect(),
            battery: None,
            lighting: Default::default(),
            supported: Vec::new(),
        }
    }

    pub(in crate::screens) fn model(snapshot: Snapshot) -> Model {
        // No such file: the settings are the defaults.
        Model::new(snapshot, Store::open(PathBuf::from("no such folder/settings.ini")), Arc::new(Pretended::default()))
    }

    /// What stands on a page of the smallest window.
    pub(in crate::screens) fn page(lay: impl FnOnce(&mut Ui)) -> Vec<Node> {
        whole(lay).nodes
    }

    /// The same with the sentence above it.
    pub(in crate::screens) fn whole(lay: impl FnOnce(&mut Ui)) -> Page {
        let kit = Kit::new(96, "Consolas");
        let mut ui = Ui::new(&kit, 20, 775, AtHand::default());
        lay(&mut ui);
        ui.done()
    }

    /// How often this is said there.
    pub(in crate::screens) fn times(page: &[Node], words: &str) -> usize {
        page.iter().filter(|node| node.name == words).count()
    }

    #[test]
    fn the_notification_is_offered_only_for_a_mouse_with_a_battery() {
        let sleep =
            || (SLEEP, SettingKind::Range { min: 60, max: 900, step: 30, unit: Unit::Seconds }, Value::Number(300));
        let without = page(|ui| lay_out(&model(snapshot(vec![sleep()], &[])), ui, 0));
        assert_eq!((times(&without, "Sleep"), times(&without, "Notification")), (1, 0));
        assert!(!without.iter().any(|node| node.name.contains("otify me") || node.name.contains("otification")));
        let battery = (BATTERY, SettingKind::Readout { unit: Unit::Percent }, Value::Number(41));
        let with = page(|ui| lay_out(&model(snapshot(vec![battery, sleep()], &[])), ui, 0));
        assert_eq!(times(&with, "Notification"), 1);
    }

    #[test]
    fn the_page_begins_with_what_the_mouse_has() {
        let battery = || (BATTERY, SettingKind::Readout { unit: Unit::Percent }, Value::Number(41));
        let sleep =
            || (SLEEP, SettingKind::Range { min: 60, max: 900, step: 30, unit: Unit::Seconds }, Value::Number(300));
        for (has, says) in [
            (vec![battery(), sleep()], "Battery and sleep. The mouse keeps these itself."),
            (vec![sleep()], "Sleep. The mouse keeps this itself."),
            (vec![battery()], "The battery of the mouse."),
        ] {
            assert_eq!(whole(|ui| lay_out(&model(snapshot(has, &[])), ui, 0)).sentence, says);
        }
    }

    #[test]
    fn a_page_left_open_tells_how_old_the_battery_reading_is() {
        const MINUTE: u64 = 60_000;
        const READ: u64 = 20_000 * 24 * 60 * MINUTE;
        let readout = SettingKind::Readout { unit: Unit::Percent };
        let mut known = snapshot(vec![(BATTERY, readout, Value::Number(41))], &[]);
        let unread = page(|ui| lay_out(&model(known.clone()), ui, READ));
        assert_eq!(times(&unread, words::UNKNOWN), 1);
        assert!(!unread.iter().any(|node| node.name.starts_with("Read")));
        assert_eq!(times(&unread, "Sleep"), 0, "this mouse has nothing there");

        known.battery = Some(Battery { percent: 41, at_ms: READ });
        let model = model(known);
        for (later, told) in [
            (0, "Read just now"),
            (MINUTE - 1, "Read just now"),
            (MINUTE, "Read 1 minute ago"),
            (3 * MINUTE, "Read 3 minutes ago"),
            (59 * MINUTE, "Read 59 minutes ago"),
        ] {
            let page = page(|ui| lay_out(&model, ui, READ + later));
            assert_eq!((times(&page, "41%"), times(&page, told)), (1, 1), "{told}");
        }
        let page = page(|ui| lay_out(&model, ui, READ + 60 * MINUTE));
        assert!(page.iter().any(|node| node.name.starts_with("Read at ")));
    }

    #[test]
    fn only_a_time_between_two_steps_is_told_exactly() {
        let sleep = SettingKind::Range { min: 60, max: 900, step: 20, unit: Unit::Seconds };
        for seconds in 60..=900 {
            let model = model(snapshot(vec![(SLEEP, sleep.clone(), Value::Number(seconds))], &[]));
            let page = page(|ui| lay_out(&model, ui, 0));
            let exactly = times(&page, &format!("now {}", words::duration(seconds)));
            let step = seconds % 20 == 0;
            assert_eq!((times(&page, "1 to 15 minutes"), exactly), if step { (1, 0) } else { (0, 1) }, "{seconds} s");
        }
    }

    #[test]
    fn a_setting_that_is_not_reached_is_grey_and_says_why() {
        let sleep = SettingKind::Range { min: 60, max: 900, step: 30, unit: Unit::Seconds };
        let low = SettingKind::Level { min: 3 };
        let settings = vec![(SLEEP, sleep, Value::Number(300)), (LOW_POWER, low, Value::Level(13))];
        for (far, says) in [(&[][..], 0), (&[SLEEP], 1), (&[SLEEP, LOW_POWER], 2)] {
            let model = model(snapshot(settings.clone(), far));
            let page = page(|ui| lay_out(&model, ui, 0));
            assert_eq!(times(&page, words::ONLY_RECEIVER), says);
            for (setting, id) in [(SLEEP, SLEEP_AFTER), (LOW_POWER, LOW_FROM)] {
                let slider = page.iter().find(|node| node.id == id).expect("it is there");
                assert_eq!(slider.enabled, !far.contains(&setting), "{setting}");
            }
        }
    }
}
