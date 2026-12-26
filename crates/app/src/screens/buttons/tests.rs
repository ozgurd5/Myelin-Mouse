//! The page with a mouse that no file here describes: the drawing, the controls and what they can be given come from
//! its file alone.

use std::collections::BTreeMap;
use std::sync::Arc;

use myelin_core::feature::{Control, Name, SettingKind};
use myelin_core::SettingSpec;
use myelin_host::contract::MouseInfo;
use myelin_host::system::pretended::Pretended;
use myelin_host::{Connection, Snapshot, Store};

use super::*;
use crate::controls::node::{Look, Node, Role, Value as Shown};
use crate::controls::ui::{AtHand, Page};
use crate::frame::draw::Kit;

/// Two buttons, the second one so wide.
fn drawing(wide: u32) -> String {
    format!(
        r#"<svg viewBox="0 0 300 200"><rect id="body" x="100" y="0" width="80" height="180"/>
        <rect id="main" x="110" y="10" width="20" height="40" data-anchor-x="120" data-anchor-y="20" data-label-y="10"
        data-side="left"/><rect id="fire" x="140" y="10" width="{wide}" height="40" data-anchor-x="150"
        data-anchor-y="20" data-label-y="10" data-side="right"/></svg>"#
    )
}

fn button(id: &str, code: u8, locked: bool, actions: &[&str]) -> SettingSpec {
    let (name, inside, place) = (id.into(), id.into(), None);
    let control = Control { id: id.into(), code, name, inside, place, locked, wheel: None, hypershift: false };
    let actions = actions.iter().map(|action| (*action).into()).collect();
    let kind = SettingKind::Action { control, actions, media: vec![0x00E2, 0x00CD] };
    let (id, name) = (format!("buttons.{id}"), Name::plain(id));
    SettingSpec { id, name, kind, readable: true, writable: true, restorable: true, restore_order: 1 }
}

fn model(wide: u32, unreachable: &[&str]) -> Model {
    let settings = vec![button("main", 1, true, &["mouse"]), button("fire", 7, false, &["media", "nothing"])];
    let action = |usage| Value::Action(Action::Media { usage });
    let mouse = MouseInfo {
        name: "Invented".into(),
        vendor_id: 1,
        product_id: 2,
        connection: "bluetooth".into(),
        drawing: Some(drawing(wide)),
        settings,
        unreachable: unreachable.iter().map(|setting| (*setting).into()).collect(),
    };
    let snapshot = Snapshot {
        connection: Connection::Ready,
        mouse: Some(mouse),
        values: BTreeMap::from([
            ("buttons.main".into(), Value::Action(Action::Mouse { button: 1 })),
            ("buttons.fire".into(), action(0x00E2)),
        ]),
        battery: None,
        lighting: Default::default(),
        supported: Vec::new(),
    };
    // Nothing is changed in the program's own settings, so this file never comes to be.
    let store = Store::open(std::env::temp_dir().join("myelin-no-such-folder").join("settings.ini"));
    Model::new(snapshot, store, Arc::new(Pretended::default()))
}

fn laid(screen: &mut Buttons, model: &Model) -> Page {
    let kit = Kit::new(96, "Consolas");
    let mut ui = Ui::new(&kit, 20, 895, AtHand::default());
    screen.layout(model, &mut ui);
    ui.done()
}

fn names(page: &Page, role: Role) -> Vec<&str> {
    page.nodes.iter().filter(|node| node.role == role).map(|node| node.name.as_str()).collect()
}

fn part(page: &Page, number: u16) -> &Node {
    let id = Id(CONTROL, number).part();
    page.nodes.iter().find(|node| node.id == id).expect("a part of the drawing")
}

#[test]
fn another_mouse_has_its_own_drawing_and_controls() {
    let mut screen = Buttons::default();
    let page = laid(&mut screen, &model(20, &[]));
    assert_eq!(names(&page, Role::Row), ["main: Left click", "fire: Mute"]);
    assert_eq!(names(&page, Role::Heading), ["fire"], "the first that can be changed");
    assert_eq!(names(&page, Role::Option), ["Media and apps", "Nothing"]);
    assert_eq!(names(&page, Role::Choice), ["Play / pause", "Mute"], "only what it can send");
    assert!(!names(&page, Role::Words).contains(&words::ONLY_RECEIVER));
    assert!(matches!(part(&page, 0).look, Look::Part { locked: true, .. }));
    let wide = part(&page, 1).place.right - part(&page, 1).place.left;
    // The next one that is plugged in has another file.
    let page = laid(&mut screen, &model(30, &[]));
    assert_eq!(part(&page, 1).place.right - part(&page, 1).place.left, wide + 10);
}

#[test]
fn what_this_connection_does_not_reach_is_grey_and_says_why() {
    let page = laid(&mut Buttons::default(), &model(20, &["buttons.fire"]));
    assert!(names(&page, Role::Words).contains(&words::ONLY_RECEIVER));
    let choices = page.nodes.iter().filter(|node| matches!(node.role, Role::Option | Role::Choice));
    let choices: Vec<&Node> = choices.collect();
    assert_eq!(choices.len(), 4);
    assert!(choices.iter().all(|node| !node.enabled), "{choices:#?}");
    assert!(
        choices.iter().any(|node| node.name == "Mute" && node.value == Shown::Chosen(true)),
        "it can still be read"
    );
}
