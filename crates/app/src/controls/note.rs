//! A message: in a row of its own above the page, in a page, or as a card over it.

use windows::Win32::Foundation::RECT;

use super::node::{Id, Kind, Look, Node, Role};
use super::sizes::{CONTROL, GAP, LINE, PADDING, SIGN, TIME_LINE};
use crate::frame::draw::{Face, Kit};

pub struct Told<'t> {
    pub id: Id,
    pub kind: Kind,
    pub text: &'t str,
    pub buttons: &'t [(Id, &'t str)],
    /// Its cross.
    pub close: Option<Id>,
}

/// The height of a row, and that of a card without the line of its time. A card is no wider than this.
const ROW: i32 = 45;
const CARD: i32 = 40;
const WIDEST: i32 = 520;
/// Free before the words of a card, and between them and what is behind them.
const BEFORE: i32 = 14;

/// Lays a confirmation out in the lower right corner of this place, or in the left one. It is as wide as its words.
pub fn card(kit: &Kit, nodes: &mut Vec<Node>, room: RECT, at_left: bool, told: &Told) -> RECT {
    let px = |units| kit.px(units);
    let of_button = |label: &str| kit.wide(label, Face::Words) + 2 * px(PADDING);
    let behind = told.buttons.iter().map(|(_, label)| of_button(label) + px(GAP)).sum::<i32>()
        + told.close.map_or(px(BEFORE - GAP), |_| px(SIGN.0 + 5));
    let widest = px(WIDEST).min(room.right - room.left);
    let lines = kit.wrapped(told.text, widest - px(BEFORE + BEFORE) - behind, Face::Words);
    let words = lines.iter().map(|line| kit.wide(line, Face::Words)).max().unwrap_or(0);
    let wide = px(BEFORE + BEFORE) + words + behind;
    let above = px(CARD).max(lines.len() as i32 * px(LINE) + px(20));
    let high = above + px(TIME_LINE + 1);
    let left = if at_left { room.left } else { (room.right - wide).max(room.left) };
    let top = (room.bottom - high).max(room.top);
    let place = RECT { left, top, right: left + wide, bottom: top + high };
    let look = Look::Note { lines, kind: told.kind };
    nodes.push(Node::new(told.id, Role::Note { urgent: false }, told.text, look, place));
    let mut from = left + px(BEFORE + BEFORE) + words;
    let mut next = |wide: i32, high: i32| {
        let top = top + (above - px(high)) / 2;
        let at = RECT { left: from, top, right: from + wide, bottom: top + px(high) };
        from = at.right + px(GAP);
        at
    };
    for (id, label) in told.buttons {
        let at = next(of_button(label), CONTROL);
        nodes.push(Node { parent: Some(told.id), ..Node::button(*id, *label, Look::Press, at) });
    }
    if let Some(id) = told.close {
        nodes.push(closes(told.id, id, next(px(SIGN.0), SIGN.1)));
    }
    place
}

fn closes(of: Id, id: Id, at: RECT) -> Node {
    Node { parent: Some(of), ..Node::button(id, "Close", Look::Sign { sign: '\u{E711}', open: false }, at) }
}

/// Lays a row out between `left` and `right`, and gives where it ends.
pub fn note(kit: &Kit, nodes: &mut Vec<Node>, (left, top, right): (i32, i32, i32), told: &Told) -> i32 {
    let px = |units| kit.px(units);
    let mut edge = right - px(5);
    let cross = told.close.map(|id| {
        edge -= px(SIGN.0);
        let place = (edge, edge + px(SIGN.0));
        edge -= px(GAP);
        (id, place)
    });
    // From the last one to the first.
    let mut buttons = Vec::new();
    for (id, label) in told.buttons.iter().rev() {
        let wide = kit.wide(label, Face::Words) + 2 * px(PADDING);
        buttons.push((*id, *label, (edge - wide, edge)));
        edge -= wide + px(GAP);
    }
    // Behind the sign.
    let words = left + px(44);
    let lines = kit.wrapped(told.text, edge - words, Face::Words);
    let text = lines.len() as i32 * px(LINE);
    let high = px(ROW).max(text + px(23));
    let place = RECT { left, top, right, bottom: top + high };
    let role = Role::Note { urgent: told.kind == Kind::Failed };
    nodes.push(Node::new(told.id, role, told.text, Look::Note { lines, kind: told.kind }, place));
    // Beside the first line, of which there may be several.
    let beside = |(from, to): (i32, i32), units: i32, down: i32| RECT {
        left: from,
        top: top + px(down),
        right: to,
        bottom: top + px(down) + px(units),
    };
    for (id, label, at) in buttons.into_iter().rev() {
        nodes.push(Node { parent: Some(told.id), ..Node::button(id, label, Look::Press, beside(at, CONTROL, 8)) });
    }
    if let Some((id, at)) = cross {
        nodes.push(closes(told.id, id, beside(at, SIGN.1, 6)));
    }
    place.bottom
}
