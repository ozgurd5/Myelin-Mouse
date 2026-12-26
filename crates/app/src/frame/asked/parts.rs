//! Every part of a window, in JSON.

use serde_json::{json, Map, Value as Json};
use windows::Win32::Foundation::RECT;

use super::{corners, name_of};
use crate::controls::node::{Kind, Look, Node, Role, Value};
use crate::frame::state::{State, Which};
use crate::frame::{speak, win, Field};

pub fn parts(s: &State, windows: &[Which], fields: &[Field]) -> Json {
    let all = windows.iter().filter_map(|&which| Some((which, s.window(which)?, s.surface(which)?)));
    all.flat_map(|(which, window, surface)| {
        surface.nodes.iter().map(move |node| {
            let r = node.place;
            let corner = win::on_screen(window, r.left, r.top - surface.down);
            let place = RECT {
                left: corner.x,
                top: corner.y,
                right: corner.x + r.right - r.left,
                bottom: corner.y + r.bottom - r.top,
            };
            let mut told = part(s, which, node);
            told.insert("place".into(), json!(corners(place)));
            told.insert(
                "in_sight".into(),
                json!(which == Which::Main || speak::holds_some(node, surface.down, surface.seen)),
            );
            // Where what is typed into it can be read.
            let field = fields.iter().find(|field| which == Which::Page && field.id == node.id);
            told.insert("field".into(), json!(field.map(|field| field.window.0 as usize)));
            Json::Object(told)
        })
    })
    .collect()
}

/// Everything of a node but its place. What does not apply is `null`.
fn part(s: &State, which: Which, node: &Node) -> Map<String, Json> {
    let role = match node.role {
        Role::Words => "words",
        Role::Heading => "heading",
        Role::Button => "button",
        Role::Link => "link",
        Role::Check => "check",
        Role::List => "list",
        Role::Row => "row",
        Role::Option => "option",
        Role::Group => "group",
        Role::Choice => "choice",
        Role::Drop => "drop",
        Role::Slider => "slider",
        Role::Field => "field",
        Role::Recorder => "recorder",
        Role::Picture => "picture",
        Role::Note { .. } => "note",
        Role::Status => "status",
        Role::Shade => "shade",
    };
    let slider = match &node.value {
        Value::Range(range) => s.number(which, node.id).map(|(at, _)| {
            json!({ "at": at, "low": range.low, "high": range.high, "step": range.step, "large": range.large() })
        }),
        _ => None,
    };
    let value = match &node.value {
        Value::Words(words) => Some(words.clone()),
        Value::Range(_) => s.number(which, node.id).map(|(_, words)| words),
        _ => None,
    };
    let is = |chosen: &Value, other: &Value| match &node.value {
        value if value == chosen => Some(true),
        value if value == other => Some(false),
        _ => None,
    };
    let kind = match &node.look {
        Look::Note { kind, .. } => Some(match kind {
            Kind::Done => "done",
            Kind::Row => "row",
            Kind::Failed => "failed",
            Kind::Caution => "caution",
        }),
        _ => None,
    };
    let told = json!({
        "window": name_of(which),
        "id": speak::automation_id(node.id),
        "parent": node.parent.map(speak::automation_id),
        "key": speak::number_of(node.id),
        "role": role,
        "type": speak::control_type(node).0,
        "told": node.role != Role::Shade,
        "name": node.name,
        "value": value,
        "number": slider,
        "chosen": is(&Value::Chosen(true), &Value::Chosen(false)),
        "ticked": is(&Value::Ticked(true), &Value::Ticked(false)),
        "open": is(&Value::Open(true), &Value::Open(false)),
        "enabled": node.enabled,
        "stop": node.stop,
        "keyboard": s.focus == (which, node.id),
        "tip": node.tip,
        "help": node.help,
        "kind": kind,
    });
    match told {
        Json::Object(told) => told,
        _ => Map::new(),
    }
}
