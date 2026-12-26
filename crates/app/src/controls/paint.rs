//! How a node looks, in every state it can be in.

use windows::Win32::Foundation::RECT;

use super::node::{Id, Kind, Look, Node, Role, Tone, Value};
use super::sizes::*;
use super::surface::Surface;
use crate::frame::curves::Shape;
use crate::frame::draw::{Canvas, Face, Side};
use crate::frame::theme::{Theme, WHEEL as WHEEL_GROUND, WHEEL_EDGE};

/// How far the frame of the keyboard reaches out of a control, at most.
pub const OUTSIDE: i32 = 4;

const TICK: char = '\u{E73E}';
/// Red, yellow, green, cyan, blue, magenta and red again.
const HUES: [u32; 7] = [0xFF0000, 0xFFFF00, 0x00FF00, 0x00FFFF, 0x0000FF, 0xFF00FF, 0xFF0000];

/// `focus`: what has the keyboard, and whether that is shown. A field shows it always.
pub fn nodes(c: &Canvas, theme: &Theme, surface: &Surface, focus: Option<(Id, bool)>) {
    let chosen = theme.on_chosen();
    let out = c.kit.px(OUTSIDE);
    let near = |r: &RECT| {
        let part = &c.part;
        r.bottom + out >= part.top
            && r.top - out <= part.bottom
            && r.right + out >= part.left
            && r.left - out <= part.right
    };
    for node in surface.nodes.iter().filter(|n| near(&n.place)) {
        let down = surface.pressed == Some(node.id) && surface.over;
        // A part of the drawing and its label are pointed at together.
        let hot = surface.hot == Some(node.id.whole()) && (surface.pressed.is_none() || down);
        let drag = surface.drag.filter(|(id, _)| *id == node.id).map(|(_, at)| at);
        let state = State {
            down: down && node.enabled,
            hot: hot && node.enabled,
            drag,
            typing: focus.is_some_and(|(id, _)| id == node.id),
            time: surface.time,
        };
        one(c, if node.on_chosen { &chosen } else { theme }, theme, node, state);
    }
    // Above the neighbors.
    let shown = focus.filter(|(_, shown)| *shown).and_then(|(id, _)| surface.node(id));
    if let Some(node) = shown.filter(|n| near(&n.place)) {
        let drag = surface.drag.filter(|(id, _)| *id == node.id).map(|(_, at)| at);
        ring(c, if node.on_chosen { &chosen } else { theme }, node, drag);
    }
}

struct State {
    down: bool,
    hot: bool,
    drag: Option<f64>,
    typing: bool,
    time: Option<f32>,
}

/// So far outside of it on every side.
fn outside(r: RECT, by: i32) -> RECT {
    RECT { left: r.left - by, top: r.top - by, right: r.right + by, bottom: r.bottom + by }
}

/// So large, at the left, in the middle of the height.
fn at_left(c: &Canvas, r: RECT, (wide, high): (i32, i32)) -> RECT {
    let high = c.kit.px(high);
    let top = r.top + (r.bottom - r.top - high) / 2;
    RECT { left: r.left, top, right: r.left + c.kit.px(wide), bottom: top + high }
}

fn round(r: RECT, radius: f32) -> Shape {
    let (wide, high) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    Shape::rounded(r.left as f32, r.top as f32, wide, high, radius)
}

/// An arrow so high, in the middle of this place: down, or to the right. Of Windows' own sign in this size only a shade
/// would be left on a light ground.
fn arrow(c: &Canvas, r: RECT, units: f32, down: bool, color: u32) {
    let px = |units: f32| units * c.kit.dpi as f32 / 96.0;
    let (x, y) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    let (long, short) = (px(units) * 0.45, px(units) * 0.225);
    let points = if down {
        [(x - long, y - short), (x, y + short), (x + long, y - short)]
    } else {
        [(x - short, y - long), (x + short, y), (x - short, y + long)]
    };
    c.shapes(&[(Shape::line(&points, px(1.5)), color)]);
}

/// A line through these points, in units from the left and the middle of this place, for signs of which Windows' own in
/// this size would be only a shade.
fn drawn(c: &Canvas, r: RECT, points: &[(f32, f32)], wide: f32, color: u32) {
    let px = |units: f32| units * c.kit.dpi as f32 / 96.0;
    let (left, middle) = (r.left as f32, (r.top + r.bottom) as f32 / 2.0);
    let points: Vec<_> = points.iter().map(|(x, y)| (left + px(*x), middle + px(*y))).collect();
    c.shapes(&[(Shape::line(&points, px(wide)), color)]);
}

/// In a square as large as a box.
fn tick(c: &Canvas, r: RECT, color: u32) {
    drawn(c, r, &[(3.5, 0.0), (6.75, 3.25), (12.5, -3.5)], 1.75, color);
}

/// 10 wide.
fn lock(c: &Canvas, r: RECT, color: u32) {
    drawn(c, r, &[(2.5, -1.0), (2.5, -3.5), (3.5, -5.0), (6.5, -5.0), (7.5, -3.5), (7.5, -1.0)], 1.25, color);
    let top = (r.top + r.bottom) / 2 - c.kit.px(1);
    c.edge(RECT { left: r.left, top, right: r.left + c.kit.px(10), bottom: top + c.kit.px(7) }, c.kit.px(1), color);
}

/// An area with an edge inside of it, both with round corners.
fn rounded(c: &Canvas, r: RECT, radius: f32, ground: u32, wide: i32, edge: u32) {
    let inner = outside(r, -c.kit.px(wide));
    c.shapes(&[(round(r, radius), edge), (round(inner, radius - c.kit.px(wide) as f32), ground)]);
}

/// The middle of the knob, and the line it is on.
fn knob(c: &Canvas, node: &Node, drag: Option<f64>) -> Option<(i32, i32, (i32, i32))> {
    let Value::Range(range) = &node.value else { return None };
    let (from, to) = node.track(c.kit.px(KNOB.0));
    let x = from + (f64::from(to - from) * range.part(drag.unwrap_or(range.at))).round() as i32;
    Some((x, (node.place.top + node.place.bottom) / 2, (from, to)))
}

/// The knob of a slider, or a frame that lies so far around it.
fn knob_at(c: &Canvas, x: i32, y: i32, around: i32) -> RECT {
    let (half, high) = (c.kit.px(KNOB.0 + around), c.kit.px(KNOB.1 + around));
    RECT { left: x - half, top: y - high, right: x + half, bottom: y + high }
}

/// Where the keyboard is.
fn ring(c: &Canvas, t: &Theme, node: &Node, drag: Option<f64>) {
    let px = |units: i32| c.kit.px(units);
    let (r, wide, out) = (node.place, px(RING.0), px(RING.0 + RING.1));
    let circle = |r: RECT| {
        let r = outside(r, out);
        let middle = outside(r, -wide / 2);
        c.shapes(&[(round(middle, (middle.right - middle.left) as f32 / 2.0).outline(wide as f32), t.accent)]);
    };
    match &node.look {
        // A field shows it by its edge.
        Look::Field { .. } | Look::Recorder { .. } => {}
        Look::Row { .. } | Look::Cells(_) => {
            let chosen = node.value == Value::Chosen(true);
            // High contrast has no strip, and the frame would be lost in the ground.
            let r = if chosen && t.contrast { outside(r, -px(2)) } else { r };
            c.edge(r, wide, if chosen { t.chosen_accent } else { t.accent });
        }
        Look::Slider | Look::Hue => {
            if let Some((x, y, _)) = knob(c, node, drag) {
                c.edge(knob_at(c, x, y, 4), wide, t.accent);
            }
        }
        Look::Check => c.edge(outside(at_left(c, r, (BOX, BOX)), out), wide, t.accent),
        Look::Radio => circle(at_left(c, r, (BOX, BOX))),
        Look::Help(_) => circle(help_circle(c, r)),
        // The heading that it opens begins right beside it.
        Look::Chevron => c.edge(r, wide, t.accent),
        _ => {
            // What begins where the page does has no room above it.
            let r = outside(r, out);
            c.edge(RECT { top: r.top.max(0), ..r }, wide, t.accent);
        }
    }
}

fn help_circle(c: &Canvas, r: RECT) -> RECT {
    let circle = at_left(c, r, (HELP, HELP));
    let by = (r.right - r.left - (circle.right - circle.left)) / 2;
    RECT { left: circle.left + by, right: circle.right + by, ..circle }
}

/// `base`: the colors beside a chosen row, which a field keeps on it.
fn one(c: &Canvas, t: &Theme, base: &Theme, node: &Node, s: State) {
    let px = |units: i32| c.kit.px(units);
    let (r, usable) = (node.place, node.looks_usable());
    let chosen = node.value == Value::Chosen(true);
    let by = |tone: Tone| match tone {
        Tone::Text => t.text,
        Tone::Muted => t.muted,
        Tone::Heading => t.heading,
        Tone::Notice => t.notice,
        Tone::Off => t.off,
    };
    // Ground, edge and words of a button that is a word.
    let (ground, edge, words) = match (usable, s.down, s.hot) {
        (false, ..) => (t.bar, t.off, t.off),
        (_, true, _) => (t.on, t.on_edge, t.on_text),
        (_, _, true) => (t.hot, t.hot_edge, t.hot_text),
        _ => (t.bar, t.frame, t.text),
    };
    let label = RECT { left: r.left + px(BOX + GAP), ..r };
    match &node.look {
        Look::Nothing => {}
        Look::Fill(ink) => c.fill(r, t.ink(*ink)),
        Look::Strip if t.contrast => {}
        Look::Strip => c.fill(r, t.accent),
        Look::Shapes(shapes) => {
            let shapes: Vec<_> = shapes.iter().map(|(shape, ink)| (shape.clone(), t.ink(*ink))).collect();
            c.shapes(&shapes);
        }
        Look::Words { lines, face, tone, side } => in_lines(c, lines, r, *side, *face, by(*tone)),
        Look::Mark(sign, face, tone) => c.sign_of(*sign, r, *face, by(*tone)),
        Look::Caution => {
            c.sign('\u{E7BA}', RECT { right: r.left + px(BOX), ..r }, t.notice);
            c.words(&node.name, label, Side::Left, Face::Words, t.notice);
        }
        Look::Sign { sign, open } => {
            if s.down || *open {
                c.fill(r, t.on);
            } else if s.hot {
                c.fill(r, t.hot);
            }
            c.sign(*sign, r, if *open && usable { t.chosen_accent } else { words });
        }
        Look::Chevron => {
            if s.down || s.hot {
                c.fill(r, ground);
            }
            arrow(c, r, 12.0, node.value == Value::Open(true), words);
        }
        Look::Press => {
            c.fill(r, ground);
            c.edge(r, px(1), edge);
            c.words(&node.name, r, Side::Middle, Face::Words, words);
        }
        Look::Link => {
            let color = match (usable, s.down, s.hot) {
                (false, ..) => t.off,
                (_, true, _) => t.text,
                (_, _, true) => t.heading,
                _ => t.accent,
            };
            c.words(&node.name, r, Side::Left, Face::Words, color);
            arrow(c, RECT { left: r.right - px(10), ..r }, 10.0, false, color);
        }
        Look::Drop => {
            c.fill(r, ground);
            c.edge(r, px(1), edge);
            c.words(
                &node.name,
                RECT { left: r.left + px(10), right: r.right - px(26), ..r },
                Side::Left,
                Face::Words,
                words,
            );
            arrow(c, RECT { left: r.right - px(18), right: r.right - px(8), ..r }, 10.0, true, words);
        }
        Look::Row { sign } => {
            let color = row_ground(c, t, r, chosen, &s, usable);
            c.sign(*sign, RECT { left: r.left + px(12), right: r.left + px(12 + BOX), ..r }, color);
            c.words(&node.name, RECT { left: r.left + px(38), ..r }, Side::Left, Face::Words, color);
        }
        Look::Cells(cells) => {
            let color = row_ground(c, t, r, chosen, &s, usable);
            let plain = !chosen && !s.hot && usable;
            for (n, (left, text, tone)) in cells.iter().enumerate() {
                let right = cells.get(n + 1).map_or(r.right - px(4), |(next, ..)| r.left + px(next - 4));
                let color = if plain { by(*tone) } else { color };
                c.words(text, RECT { left: r.left + px(*left), right, ..r }, Side::Left, Face::Words, color);
            }
        }
        Look::Check => {
            let square = at_left(c, r, (BOX, BOX));
            let ticked = node.value == Value::Ticked(true);
            if ticked && usable {
                c.fill(square, t.accent);
                tick(c, square, t.back);
            } else {
                c.fill(
                    square,
                    if s.down {
                        t.on
                    } else if usable {
                        t.field
                    } else {
                        t.back
                    },
                );
                c.edge(
                    square,
                    px(1),
                    if !usable {
                        t.off
                    } else if s.down || s.hot {
                        t.text
                    } else {
                        t.frame
                    },
                );
                if ticked {
                    tick(c, square, t.off);
                }
            }
            c.words(&node.name, label, Side::Left, Face::Words, if usable { t.text } else { t.off });
        }
        Look::Radio => {
            let circle = at_left(c, r, (BOX, BOX));
            let ground = if s.down {
                t.on
            } else if usable {
                t.field
            } else {
                t.back
            };
            let edge = match (usable, chosen) {
                (false, _) => t.off,
                (_, true) if !node.on_chosen => t.accent,
                _ if s.down || s.hot => t.text,
                _ => t.frame,
            };
            rounded(c, circle, px(BOX) as f32 / 2.0, ground, 1, edge);
            if chosen {
                let dot = outside(circle, -px(4));
                // It lies on the ground of the circle, not on that of a chosen row.
                let color = match (usable, s.down) {
                    (false, _) => t.off,
                    (_, true) => base.chosen_accent,
                    _ => base.accent,
                };
                c.shapes(&[(round(dot, (dot.right - dot.left) as f32 / 2.0), color)]);
            }
            c.words(&node.name, label, Side::Left, Face::Words, if usable { t.text } else { t.off });
        }
        Look::Choice(lines) => {
            let (ground, over) = match (usable, s.down, s.hot, chosen) {
                (false, ..) => (t.bar, Some(t.off)),
                (_, true, ..) => (t.on, Some(t.on_text)),
                (_, _, true, _) => (t.hot, Some(t.hot_text)),
                (.., true) => (t.selection, Some(t.chosen_text)),
                _ => (t.bar, None),
            };
            c.fill(r, ground);
            c.edge(r, px(1), if usable { t.frame } else { t.off });
            if chosen {
                let color = if !usable {
                    t.off
                } else if s.down || s.hot {
                    over.unwrap_or(t.accent)
                } else {
                    t.chosen_accent
                };
                c.fill(RECT { top: r.bottom - px(STRIP), ..r }, color);
            }
            let high = px(LINE);
            let top = (r.top + r.bottom - high * lines.len() as i32) / 2;
            for (n, (text, tone)) in lines.iter().enumerate() {
                let top = top + n as i32 * high;
                let line = RECT { top, bottom: top + high, ..r };
                c.words(text, line, Side::Middle, Face::Words, over.unwrap_or_else(|| by(*tone)));
            }
        }
        Look::Swatch(rgb) => {
            c.fill(r, *rgb);
            c.edge(r, px(1), if s.hot || s.down { t.text } else { t.frame });
            if chosen {
                c.edge(outside(r, px(RING.0 + RING.1)), px(RING.0), t.text);
                // Whichever of the two is seen better on it.
                let bright = 299 * ((rgb >> 16) & 255) + 587 * ((rgb >> 8) & 255) + 114 * (rgb & 255) > 110_000;
                c.sign(TICK, r, if bright { 0x000000 } else { 0xFFFFFF });
            }
        }
        Look::Slider => {
            let Some((x, middle, (from, to))) = knob(c, node, s.drag) else { return };
            let line = RECT { left: from, top: middle - px(RAIL / 2), right: to, bottom: middle + px(RAIL / 2) };
            let (rest, reached, knob) = match (usable, s.down || s.drag.is_some(), s.hot) {
                (false, ..) => (t.off, t.off, t.off),
                (_, true, _) => (t.rail, t.accent, t.text),
                (_, _, true) if !node.on_chosen => (t.rail, t.accent, t.heading),
                _ => (t.rail, t.accent, t.accent),
            };
            c.fill(line, rest);
            c.fill(RECT { right: x, ..line }, reached);
            c.fill(knob_at(c, x, middle, 0), knob);
        }
        Look::Hue => {
            let Some((x, middle, (from, to))) = knob(c, node, s.drag) else { return };
            let line =
                RECT { left: from, top: middle - px(HUE_RAIL / 2), right: to, bottom: middle + px(HUE_RAIL / 2) };
            c.blend(&round(line, 0.0), &HUES, false);
            c.fill(knob_at(c, x, middle, 0), if usable { t.text } else { t.off });
            c.edge(knob_at(c, x, middle, 0), px(1), t.back);
        }
        Look::Field { number } => {
            if usable {
                c.fill(r, t.field);
            }
            field_edge(c, t, node, &s);
            if let (Value::Words(text), false) = (&node.value, node.enabled) {
                let inner = RECT { left: r.left + px(8), right: r.right - px(8), ..r };
                let side = if *number { Side::Right } else { Side::Left };
                c.words(text, inner, side, Face::Words, if usable { base.text } else { t.off });
            }
        }
        Look::Recorder { lines, waits } => {
            if usable {
                c.fill(r, t.field);
            }
            field_edge(c, t, node, &s);
            let inner = RECT { left: r.left + px(8), right: r.right - px(8), ..r };
            let color = match (usable, waits) {
                (false, _) => t.off,
                (_, true) => t.muted,
                _ => t.text,
            };
            in_lines(c, lines, inner, Side::Left, Face::Words, color);
        }
        Look::Part { shape, changed, locked } => {
            let (ground, line, wide) = if chosen {
                (t.selection, t.accent, 2.0)
            } else if s.hot {
                (t.hot, t.hot_edge, 1.5)
            } else if *changed {
                (t.bar, t.text, 1.5)
            } else {
                (t.bar, if *locked { t.off } else { t.frame }, 1.5)
            };
            let scale = c.kit.dpi as f32 / 96.0;
            let edge = if *changed {
                shape.dashes(wide * scale, (3.0 * scale, 2.5 * scale))
            } else {
                shape.outline(wide * scale)
            };
            c.shapes(&[(shape.clone(), ground), (edge, line)]);
        }
        Look::Label { name, lines, tone, side, locked } => {
            let (first, second) = if chosen {
                c.fill(r, t.selection);
                if !t.contrast {
                    // Outside of it, on the side away from the mouse.
                    let (left, right) = if *side == Side::Right {
                        (r.left - px(STRIP), r.left)
                    } else {
                        (r.right, r.right + px(STRIP))
                    };
                    c.fill(RECT { left, right, ..r }, t.chosen_accent);
                }
                (t.chosen_text, t.chosen_text)
            } else if s.hot {
                c.fill(r, t.hot);
                (t.hot_text, t.hot_text)
            } else if usable {
                (t.muted, by(*tone))
            } else {
                (t.off, t.off)
            };
            let line = |n: i32| {
                let top = r.top + px(3) + n * px(LINE);
                RECT { left: r.left + px(4), top, right: r.right - px(4), bottom: top + px(LINE) }
            };
            c.words(name, line(0), *side, Face::Words, first);
            for (n, words) in (1..).zip(lines) {
                let mut place = line(n);
                if *locked && n == 1 {
                    let left = if *side == Side::Right {
                        place.right - c.kit.wide(words, Face::Words) - px(18)
                    } else {
                        place.left
                    };
                    lock(c, RECT { left: left + px(1), ..place }, second);
                    place.left = left + px(18);
                }
                c.words(words, place, *side, Face::Words, second);
            }
        }
        Look::Help(_) => {
            let circle = help_circle(c, r);
            let (ground, edge, sign) =
                if s.down || s.hot { (t.hot, t.hot_edge, t.hot_text) } else { (t.back, t.frame, t.muted) };
            rounded(c, circle, px(HELP) as f32 / 2.0, ground, 1, edge);
            c.words("?", circle, Side::Middle, Face::Words, sign);
        }
        Look::Battery(percent) => {
            c.edge(r, px(1), t.frame);
            let inner = outside(r, -px(3));
            let wide = (inner.right - inner.left) * i32::from((*percent).min(100)) / 100;
            c.fill(RECT { right: inner.left + wide, ..inner }, t.muted);
        }
        Look::Wheel(colors) => {
            rounded(c, r, px(WHEEL.0) as f32 / 2.0, WHEEL_GROUND, 1, t.frame);
            let light = outside(r, -px(8));
            let light = RECT { top: r.top + px(9), bottom: r.bottom - px(9), ..light };
            let radius = px(5) as f32;
            if colors.is_empty() {
                rounded(c, light, radius, WHEEL_GROUND, 1, WHEEL_EDGE);
            } else {
                rounded(c, light, radius, colors[0], 1, WHEEL_EDGE);
                c.blend(&round(outside(light, -px(1)), radius - px(1) as f32), colors, true);
            }
        }
        Look::Mouse(drawing) => {
            let (left, top, right, bottom) = drawing.bounds();
            let scale = ((r.right - r.left) as f32 / (right - left)).min((r.bottom - r.top) as f32 / (bottom - top));
            let corner = (r.left as f32 - left * scale, r.top as f32 - top * scale);
            // Made smaller it keeps lines that can be seen.
            let wide = (1.2 * scale).max(c.kit.dpi as f32 / 96.0);
            let mut shapes = Vec::new();
            for shape in drawing.shapes(corner.0, corner.1, scale) {
                let line = shape.outline(wide);
                shapes.push((shape, t.bar));
                shapes.push((line, t.frame));
            }
            c.shapes(&shapes);
        }
        Look::Note { lines, kind: Kind::Done } => {
            // It lies over the page, so it has an edge all around it.
            c.fill(r, t.bar);
            c.edge(r, px(1), t.frame);
            let inner = RECT { left: r.left + px(1), right: r.right - px(1), bottom: r.bottom - px(1), ..r };
            let line = RECT { top: inner.bottom - px(TIME_LINE), ..inner };
            if let Some(left) = s.time {
                let long = ((line.right - line.left) as f32 * left).round() as i32;
                c.fill(RECT { right: line.left + long, ..line }, t.accent);
            }
            in_lines(c, lines, RECT { left: r.left + px(14), bottom: line.top, ..r }, Side::Left, Face::Words, t.text);
        }
        Look::Note { lines, kind } => {
            c.fill(r, t.bar);
            let (color, sign, of_sign) = match kind {
                Kind::Failed => (t.danger, '\u{E783}', t.danger),
                Kind::Caution => (t.notice, '\u{E7BA}', t.notice),
                Kind::Done | Kind::Row => (t.accent, TICK, t.text),
            };
            c.fill(RECT { right: r.left + px(STRIP), ..r }, color);
            c.fill(RECT { top: r.bottom - px(1), ..r }, t.line);
            let mut inner = RECT { left: r.left + px(20), bottom: r.bottom - px(1), ..r };
            // The sign stands beside the first line.
            inner.top += px(11);
            inner.bottom = inner.top + lines.len() as i32 * px(LINE);
            c.sign(sign, RECT { right: inner.left + px(BOX), bottom: inner.top + px(LINE), ..inner }, of_sign);
            inner.left += px(BOX + GAP);
            in_lines(c, lines, inner, Side::Left, Face::Words, t.text);
        }
        Look::Pair { left, right, second, tones } => {
            let line =
                |n: usize| RECT { top: r.top + n as i32 * px(LINE), bottom: r.top + (n as i32 + 1) * px(LINE), ..r };
            for (n, words) in left.iter().enumerate() {
                c.words(words, line(n), Side::Left, Face::Words, by(tones.0));
            }
            for (n, words) in right.iter().enumerate() {
                c.words(words, RECT { left: *second, ..line(n) }, Side::Left, Face::Words, by(tones.1));
            }
        }
    }
    debug_assert!(node.role == Role::Shade || !node.name.is_empty(), "{:?} has no name", node.id);
}

/// It shows by its edge that it is typed in.
fn field_edge(c: &Canvas, t: &Theme, node: &Node, s: &State) {
    let (wide, edge) = match (node.enabled, s.typing, s.hot) {
        (true, true, _) => (2, t.accent),
        (true, _, true) => (1, t.hot_edge),
        _ => (1, if node.looks_usable() { t.frame } else { t.off }),
    };
    c.edge(node.place, c.kit.px(wide), edge);
}

/// The ground of a row in a list; gives the color of its words.
fn row_ground(c: &Canvas, t: &Theme, r: RECT, chosen: bool, s: &State, usable: bool) -> u32 {
    if chosen {
        c.fill(r, t.selection);
        if !t.contrast {
            c.fill(RECT { right: r.left + c.kit.px(STRIP), ..r }, t.chosen_accent);
        }
        t.chosen_text
    } else if s.hot {
        c.fill(r, t.hot);
        t.hot_text
    } else if usable {
        t.text
    } else {
        t.off
    }
}

fn in_lines(c: &Canvas, lines: &[String], r: RECT, side: Side, face: Face, color: u32) {
    let each = if lines.len() == 1 { r.bottom - r.top } else { c.kit.px(LINE) };
    let first = r.top + (r.bottom - r.top - each * lines.len() as i32) / 2;
    for (n, line) in lines.iter().enumerate() {
        let top = first + n as i32 * each;
        c.words(line, RECT { top, bottom: top + each, ..r }, side, face, color);
    }
}
