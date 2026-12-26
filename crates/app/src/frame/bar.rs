//! What the main window shows around the page: the bar, the list of screens, the strip above the page, and the card
//! over it.

use myelin_host::Connection;
use windows::Win32::Foundation::RECT;

use super::away::LOST;
use super::draw::{Canvas, Face, Kit, Side};
use super::keys::{self, Command};
use super::theme::Theme;
use super::ScreenId;
use crate::controls::node::{Acts, Id, Kind, Look, Node, Role, Tone, Value};
use crate::controls::note::{card, note, Told};
use crate::controls::sizes::LINE;
use crate::model::notices::{self, Help, Notice};
use crate::model::{words, Model};

/// In units: the bar with its line, the list with its line, a row of it, the strip.
pub const BAR: i32 = 41;
pub const LIST: i32 = 140;
const ROW: i32 = 28;
const STRIP: i32 = 40;

pub const REFRESH: Id = Id("bar.refresh", 0);
pub const FEATURES: Id = Id("bar.features", 0);
pub const MENU: Id = Id("bar.menu", 0);
pub const ROWS: &str = "screen";
pub const NOTE: &str = "note";
pub const UNDO: &str = "note.undo";
pub const AGAIN: &str = "note.again";
pub const CLOSE: &str = "note.close";

/// What belongs to a message: while the keyboard is there, its time stands still.
pub fn is_note(id: Id) -> bool {
    [NOTE, UNDO, AGAIN, CLOSE].contains(&id.0)
}

pub fn bar(kit: &Kit, width: i32, model: &Model, features: bool, menu: bool) -> Vec<Node> {
    let px = |units| kit.px(units);
    let mut nodes = Vec::new();
    let mut left = px(12);
    let mut add = |id: &'static str, text: &str, reserved: i32, look: Look| {
        let place = RECT { left, top: 0, right: left + reserved, bottom: px(BAR - 1) };
        left = place.right + px(20);
        nodes.push(Node::new(Id(id, 0), Role::Words, text, look, place));
    };
    let look =
        |text: &str, tone: Tone| Look::Words { lines: vec![text.into()], face: Face::Words, tone, side: Side::Left };
    // Each gets the room of its longest text, so nothing moves when it changes.
    if let Some(mouse) = model.name() {
        add("bar.mouse", mouse, kit.wide(mouse, Face::Words), look(mouse, Tone::Text));
    }
    let link = model.link();
    match model.connection() {
        Connection::Ready => {
            add("bar.link", link, kit.letters("USB receiver".len() as i32), look(link, Tone::Muted));
            if model.has_battery() {
                let battery = words::battery(model.battery());
                add("bar.battery", &battery, kit.letters("Battery unknown".len() as i32), look(&battery, Tone::Muted));
            }
        }
        Connection::Looking => add("bar.link", link, kit.wide(link, Face::Words), look(link, Tone::Muted)),
        _ => add("bar.link", link, px(24) + kit.wide(link, Face::Words), Look::Caution),
    }
    let buttons = [
        (REFRESH, Command::Refresh, '\u{E72C}', false),
        (FEATURES, Command::Features, '\u{E946}', features),
        (MENU, Command::Menu, '\u{E712}', menu),
    ];
    let mut left = width - px(6) - 3 * px(32) - 2 * px(2);
    for (id, command, sign, open) in buttons {
        let top = (px(BAR - 1) - px(30)) / 2;
        let place = RECT { left, top, right: left + px(32), bottom: top + px(30) };
        left = place.right + px(2);
        let usable = command != Command::Refresh || model.connection() == Connection::Ready;
        nodes.push(Node {
            tip: Some(keys::tip(command)),
            enabled: usable,
            stop: usable,
            // What opens a menu does it when it is pressed.
            acts: if command == Command::Menu { Acts::OnPress } else { Acts::OnRelease },
            ..Node::button(id, keys::name(command), Look::Sign { sign, open }, place)
        });
    }
    nodes
}

pub fn list(kit: &Kit, height: i32, screens: impl Iterator<Item = ScreenId>, now: ScreenId) -> Vec<Node> {
    const HOLDER: Id = Id("screens", 0);
    let px = |units| kit.px(units);
    let (top, right) = (px(BAR), px(LIST - 1));
    let all = RECT { left: 0, top, right, bottom: height };
    let mut nodes = vec![Node::new(HOLDER, Role::List, "Screens", Look::Nothing, all)];
    for (i, id) in screens.enumerate() {
        let top = top + px(6) + i as i32 * px(ROW);
        let place = RECT { left: 0, top, right, bottom: top + px(ROW) };
        nodes.push(Node {
            parent: Some(HOLDER),
            role: Role::Row,
            value: Value::Chosen(id == now),
            // As in every list, a press chooses, and Tab stops once.
            acts: Acts::OnPress,
            stop: id == now,
            ..Node::button(Id(ROWS, id as u16), id.name(), Look::Row { sign: id.sign() }, place)
        });
    }
    nodes
}

/// Lays out what a message says and can do.
fn told<T>(notice: &Notice, lay: impl FnOnce(&Told) -> T) -> T {
    let kind = match notice.kind {
        notices::Kind::Done => Kind::Done,
        notices::Kind::Row => Kind::Row,
        notices::Kind::Failed => Kind::Failed,
    };
    let help = notice.help().map(|help| match help {
        Help::Undo => (Id(UNDO, notice.id), "Undo"),
        Help::TryAgain => (Id(AGAIN, notice.id), "Try again"),
    });
    let (id, close) = (Id(NOTE, notice.id), Some(Id(CLOSE, notice.id)));
    lay(&Told { id, kind, text: &notice.text, buttons: help.as_slice(), close })
}

/// The last confirmation, over the lower right corner of the page, and the place it covers. It stands in the left one
/// when `in_use` says so of its place at the right.
pub fn confirmed(
    kit: &Kit,
    (room, notice): (RECT, &Notice),
    in_use: impl FnOnce(&RECT) -> bool,
) -> (Vec<Node>, RECT, bool) {
    let lay = |at_left: bool| {
        let mut nodes = Vec::new();
        let place = told(notice, |told| card(kit, &mut nodes, room, at_left, told));
        (nodes, place, at_left)
    };
    let right = lay(false);
    if in_use(&right.1) {
        lay(true)
    } else {
        right
    }
}

/// The strip above the page: the sentence of the screen, a row for each message that stays, and one when the mouse
/// stopped answering.
/// Gives its height too.
pub fn strip(kit: &Kit, width: i32, sentence: &str, notices: &[Notice], lost: bool) -> (Vec<Node>, i32) {
    let px = |units| kit.px(units);
    let left = px(LIST);
    let mut nodes = Vec::new();
    let top = px(BAR);
    let (first, end) = (left + px(20), width - px(12));
    let lines = kit.wrapped(sentence, end - first, Face::Words);
    let high = px(STRIP).max(lines.len() as i32 * px(LINE) + px(17));
    let place = RECT { left: first, top, right: end, bottom: top + high };
    if !sentence.is_empty() {
        let look = Look::Words { lines, face: Face::Words, tone: Tone::Muted, side: Side::Left };
        nodes.push(Node::new(Id("sentence", 0), Role::Words, sentence, look, place));
    }
    let mut top = place.bottom;
    for notice in notices.iter().filter(|n| n.kind != notices::Kind::Done) {
        top = told(notice, |told| note(kit, &mut nodes, (left, top, width), told));
    }
    if lost {
        let told = Told { id: Id("lost", 0), kind: Kind::Caution, text: LOST, buttons: &[], close: None };
        top = note(kit, &mut nodes, (left, top, width), &told);
    }
    (nodes, top - px(BAR))
}

/// The grounds under all of it.
pub fn grounds(c: &Canvas, t: &Theme, width: i32, height: i32) {
    let px = |units| c.kit.px(units);
    let whole = RECT { left: 0, top: 0, right: width, bottom: height };
    c.fill(whole, t.back);
    c.fill(RECT { bottom: px(BAR - 1), ..whole }, t.bar);
    c.fill(RECT { top: px(BAR - 1), bottom: px(BAR), ..whole }, t.line);
    c.fill(RECT { left: px(LIST - 1), top: px(BAR), right: px(LIST), ..whole }, t.line);
}

// The messages come from the model, and that needs a Windows it can ask.
#[cfg(all(test, feature = "recorded"))]
mod tests {
    use myelin_core::Code;
    use myelin_host::contract::{RepairEvent, UndoFailure, WriteEvent, WritePhase};
    use myelin_host::{Event, Snapshot, Store};

    use super::*;

    /// A model with a confirmation, a failure of two lines and one of one line.
    fn told() -> Model {
        let nothing = Snapshot {
            connection: Connection::Ready,
            mouse: None,
            values: Default::default(),
            battery: None,
            lighting: Default::default(),
            supported: Vec::new(),
        };
        let store = Store::open("no such folder/settings.ini".into());
        let windows = std::sync::Arc::new(myelin_host::system::pretended::Pretended::default());
        let mut model = Model::new(nothing, store, windows);
        let lost = |setting: &str| UndoFailure { setting: setting.into(), code: Code::Asleep, detail: String::new() };
        let failed = ["power.sleep_after", "power.low_power", "buttons.top", "buttons.left", "report_rate"];
        model.apply(&Event::Repaired(RepairEvent { restored: Vec::new(), failed: failed.map(lost).to_vec() }));
        let (off, on) = (myelin_core::Value::Switch(false), myelin_core::Value::Switch(true));
        for (setting, phase) in [
            ("one", WritePhase::Failed { code: Code::BackupFailed, detail: String::new(), value_now: None }),
            ("other", WritePhase::Confirmed { before: Some(off), after: on.clone() }),
        ] {
            let (setting, value) = (setting.into(), on.clone());
            model.apply(&Event::Write(WriteEvent { ticket: 1, setting, value, undo: false, phase }));
        }
        model
    }

    #[test]
    fn the_battery_is_named_when_it_was_not_read_but_not_where_there_is_none() {
        use myelin_core::feature::{Name, SettingKind, SettingSpec, Unit};
        use myelin_host::contract::MouseInfo;

        let kit = Kit::new(96, "Consolas");
        let mut model = told();
        let spec = SettingSpec {
            id: myelin_core::features::power::BATTERY.into(),
            name: Name::plain("Battery"),
            kind: SettingKind::Readout { unit: Unit::Percent },
            readable: true,
            writable: false,
            restorable: false,
            restore_order: 0,
        };
        for (settings, says) in [(vec![spec], Some("Battery unknown")), (Vec::new(), None)] {
            model.apply(&Event::Mouse(MouseInfo {
                name: "A mouse".into(),
                vendor_id: 0,
                product_id: 0,
                connection: "receiver".into(),
                drawing: None,
                settings,
                unreachable: Vec::new(),
            }));
            let nodes = bar(&kit, 1064, &model, false, false);
            let battery = nodes.iter().find(|node| node.id == Id("bar.battery", 0));
            assert_eq!(battery.map(|node| node.name.as_str()), says);
        }
    }

    /// The places of the design, in a window 1064 wide inside.
    #[test]
    fn the_parts_stand_where_the_design_has_them() {
        let kit = Kit::new(96, "Consolas");
        let at = |nodes: &[Node], id: Id| {
            let r = nodes.iter().find(|n| n.id == id).expect("it is there").place;
            (r.left, r.top, r.right - r.left, r.bottom - r.top)
        };
        let rows = list(&kit, 721, [ScreenId::Overview, ScreenId::Performance].into_iter(), ScreenId::Overview);
        assert_eq!(at(&rows, Id(ROWS, ScreenId::Overview as u16)), (0, 47, 139, 28));
        assert_eq!(at(&rows, Id(ROWS, ScreenId::Performance as u16)), (0, 75, 139, 28));

        let (nodes, high) = strip(&kit, 1064, "", told().notices(), false);
        let undo = kit.wide("Undo", Face::Words) + 20;
        let again = kit.wide("Try again", Face::Words) + 20;
        assert_eq!(at(&nodes, Id(NOTE, 1)), (140, 81, 924, 59), "two lines, below the sentence");
        assert_eq!(at(&nodes, Id(CLOSE, 1)), (1027, 87, 32, 30));
        assert_eq!(at(&nodes, Id(NOTE, 2)), (140, 140, 924, 45));
        assert_eq!(at(&nodes, Id(AGAIN, 2)), (1019 - again, 148, again, 28));
        assert_eq!(high, 185 - 41, "the page begins below them");
        assert!(!nodes.iter().any(|n| n.id == Id(NOTE, 3)), "the confirmation is no row");

        // Its card, in the corner of the page.
        let model = told();
        let done = model.notices().iter().find(|n| n.kind == notices::Kind::Done).expect("the confirmation");
        let room = RECT { left: 160, top: 81, right: 1035, bottom: 709 };
        let words = kit.wide(&done.text, Face::Words);
        let wide = 14 + words + 14 + undo + 8 + 32 + 5;
        for (in_use, left) in [(false, 1035 - wide), (true, 160)] {
            let (nodes, place, aside) = confirmed(&kit, (room, done), |_| in_use);
            assert_eq!((at(&nodes, Id(NOTE, 3)), aside), ((left, 665, wide, 44), in_use));
            assert_eq!(at(&nodes, Id(UNDO, 3)), (left + 14 + words + 14, 671, undo, 28));
            assert_eq!(at(&nodes, Id(CLOSE, 3)), (left + wide - 37, 670, 32, 30));
            assert_eq!((place.left, place.bottom), (left, 709));
        }
        // Long words take several lines, and it never leaves its place.
        let mut long = done.clone();
        long.text = "Every setting ".repeat(12).trim_end().into();
        for right in [1035, 460] {
            let (nodes, place, _) = confirmed(&kit, (RECT { right, ..room }, &long), |_| false);
            let Look::Note { lines, .. } = &nodes[0].look else { panic!("{:?}", nodes[0].look) };
            assert!(lines.len() > 2 && place.left >= 160 && place.right == right && place.right - place.left <= 520);
            assert_eq!(place.bottom - place.top, lines.len() as i32 * 18 + 24);
            assert!(nodes.iter().all(|n| n.place.left >= place.left && n.place.right <= place.right));
        }
    }

    #[test]
    fn a_sentence_without_room_for_one_line_takes_two() {
        let kit = Kit::new(96, "Consolas");
        let sentence = "What the mouse says about itself, and what Myelin Mouse has done.";
        let of = |width: i32| {
            let (nodes, high) = strip(&kit, width, sentence, &[], false);
            let node = nodes.into_iter().next().expect("the sentence");
            assert_eq!(node.name, sentence);
            let Look::Words { lines, .. } = node.look else { panic!("{:?}", node.look) };
            assert!(lines.iter().all(|line| kit.wide(line, Face::Words) <= width - 172), "{lines:?}");
            (lines.len(), node.place.bottom - node.place.top, high)
        };
        let one = kit.wide(sentence, Face::Words) + 172;
        assert_eq!(of(one), (1, 40, 40));
        assert_eq!(of(one - 1), (2, 53, 53), "the page begins below both");
        // A confirmation neither moves the page nor takes the place of the sentence.
        let mut model = told();
        while let Some(id) = model.notices().iter().find(|n| n.kind != notices::Kind::Done).map(|n| n.id) {
            model.close(id);
        }
        assert_eq!(model.notices().len(), 1);
        assert_eq!(strip(&kit, one - 1, sentence, model.notices(), false).1, 53, "a confirmation moves nothing");
        assert_eq!(strip(&kit, one, sentence, model.notices(), false).1, 40);
    }

    #[test]
    fn what_was_put_back_stays_and_is_no_failure() {
        let mut model = told();
        let restored = vec!["buttons.top".to_owned()];
        model.apply(&Event::Repaired(RepairEvent { restored, failed: Vec::new() }));
        let (nodes, _) = strip(&Kit::new(96, "Consolas"), 1064, "", model.notices(), false);
        let row = nodes.iter().find(|n| n.id == Id(NOTE, 4)).expect("its row");
        assert!(matches!(row.look, Look::Note { kind: Kind::Row, .. }), "{row:?}");
        assert_eq!(row.role, Role::Note { urgent: false });
        assert!(nodes.iter().any(|n| n.id == Id(CLOSE, 4)));
        assert!(!nodes.iter().any(|n| n.id == Id(UNDO, 4) || n.id == Id(AGAIN, 4)), "nothing to do about it");
        assert!(model.notices().iter().any(|n| n.id == 3), "the confirmation is still there");
    }
}
