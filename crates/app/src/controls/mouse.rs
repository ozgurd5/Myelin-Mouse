//! The drawing of the mouse with a label for each of its controls, and a line from the label to the control. The labels
//! are a list with one row chosen; the drawing does the same as they do.

use std::rc::Rc;

use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_LEFT, VK_RIGHT};

use super::drawing::{Drawing, Spot};
use super::node::{Acts, Id, Look, Node, Role, Tone, Value};
use super::sizes::{LABEL, LABELS, LINE};
use super::ui::{Put, Ui};
use crate::frame::curves::Shape;
use crate::frame::draw::{Face, Side};
use crate::frame::theme::Ink;

/// One control of the mouse.
pub struct Label<'t> {
    /// What it is called in the drawing.
    pub part: &'t str,
    pub name: &'t str,
    /// What it does now, and whether that is said as a caution.
    pub does: &'t str,
    pub tone: Tone,
    /// It does something else than its usual job: it is drawn with dashes.
    pub changed: bool,
    pub locked: bool,
}

/// In the drawing the first label begins where it says, so far below the upper edge of the mouse as the design has it.
const DOWN: f32 = 8.0;
/// So far below the first label the drawing keeps its place when it becomes smaller: at the wheel, or lines would cross.
const STAYS: f32 = 90.0;
/// Free beside the mouse, and beside a label before its line begins.
const BESIDE: f32 = 14.0;
const BEFORE: f32 = 6.0;
/// The line meets a label in the middle of its first line.
const MEETS: f32 = 13.5;
const END: f32 = 2.5;

impl Ui<'_> {
    /// `name`: the `Id` of a label is this and its place in `labels`. The arrows choose at once.
    pub fn mouse(
        &mut self,
        name: &'static str,
        label: &str,
        drawing: &Rc<Drawing>,
        labels: &[Label],
        chosen: Option<usize>,
    ) -> Put<'_> {
        let mut all: Vec<(usize, &Label, &Shape, Spot)> = Vec::new();
        for (n, label) in labels.iter().enumerate() {
            let part = drawing.parts.iter().find(|part| part.id == label.part);
            debug_assert!(part.is_some_and(|part| part.spot.is_some()), "{} is not in the drawing", label.part);
            if let Some((part, spot)) = part.and_then(|part| Some((part, part.spot?))) {
                all.push((n, label, &part.shape, spot));
            }
        }
        // As they are read: the left ones from the top, then the right ones.
        all.sort_by(|(.., a), (.., b)| {
            (a.right, a.top).partial_cmp(&(b.right, b.top)).unwrap_or(std::cmp::Ordering::Equal)
        });

        let pixels = self.kit.dpi as f32 / 96.0;
        let (corner, width) = ((self.left as f32, self.y as f32), (self.right - self.left) as f32 / pixels);
        let tops = || all.iter().map(|(.., spot)| spot.top);
        let first = tops().fold(f32::MAX, f32::min).min(drawing.height);
        let labels_high = tops().fold(first, f32::max) - first + LABELS as f32;
        let (left, _, right, bottom) = drawing.bounds();
        // It becomes smaller where there is no room.
        let room = width - 2.0 * LABEL as f32;
        let scale = ((room - BESIDE) / (right - left + 1.0)).clamp(0.1, 1.0);
        let x = |x: f32| width / 2.0 + (x - (left + right) / 2.0) * scale;
        let y = |y: f32| STAYS + DOWN + (y - first - STAYS) * scale;
        let high = labels_high.max(y(bottom + 5.0));
        let on_page = |shape: Shape| shape.placed(corner.0 / pixels, corner.1 / pixels, pixels);
        let place = |shape: &Shape| on_page(shape.clone().placed(x(0.0) / scale, y(0.0) / scale, scale));

        let from = self.nodes.len();
        if let Some(body) = drawing.parts.iter().find(|part| part.id == "body") {
            let body = place(&body.shape);
            let line = body.outline(1.5 * pixels);
            let node = self.shade(Look::Shapes(vec![(body, Ink::Bar), (line, Ink::Frame)]), RECT::default());
            self.nodes.push(node);
        }
        // One over the other as in the drawing: a large button that is chosen covers nothing of the wheel.
        let is_chosen = |n: usize| chosen == Some(n);
        let mut parts: Vec<_> = all.iter().collect();
        let depth = |shape: &Shape| drawing.parts.iter().position(|part| std::ptr::eq(&part.shape, shape));
        parts.sort_by_key(|(_, _, shape, _)| depth(shape));
        for (n, label, shape, _) in parts {
            let look = Look::Part { shape: place(shape), changed: label.changed, locked: label.locked };
            self.nodes.push(Node {
                value: Value::Chosen(is_chosen(*n)),
                acts: Acts::OnPress,
                ..Node::new(Id(name, *n as u16).part(), Role::Shade, "", look, RECT::default())
            });
        }
        for (n, .., spot) in &all {
            let (end, line) = ((x(spot.anchor.0), y(spot.anchor.1)), spot.top - first + MEETS);
            let edge = LABEL as f32 + 2.0;
            let (near, edge) =
                if spot.right { (width - LABEL as f32 - BEFORE, width - edge) } else { (LABEL as f32 + BEFORE, edge) };
            let line = Shape::line(&[end, (near, line), (edge, line)], 1.0);
            let ink = if is_chosen(*n) { Ink::Accent } else { Ink::Muted };
            let shapes = vec![(on_page(line), ink), (on_page(Shape::circle(end.0, end.1, END)), ink)];
            let node = self.shade(Look::Shapes(shapes), RECT::default());
            self.nodes.push(node);
        }
        for node in &mut self.nodes[from..] {
            node.place = match &node.look {
                Look::Part { shape, .. } => shape.place(),
                Look::Shapes(shapes) => {
                    shapes.iter().map(|(shape, _)| shape.place()).reduce(super::ui::around).unwrap_or_default()
                }
                _ => continue,
            };
        }

        let first_label = self.nodes.len();
        let holder = Id::group(name);
        self.nodes.push(Node::new(holder, Role::List, label, Look::Nothing, RECT::default()));
        for (n, label, _, spot) in &all {
            let wide = self.kit.px(LABEL);
            // The next label may begin right below two lines. What has no room in them ends in "..." where it is
            // drawn, and stands whole where the control is changed.
            let mut lines = self.kit.wrapped_keys(label.does, wide - self.kit.px(8), Face::Words);
            if lines.len() > 2 {
                lines[1] = label.does[lines[0].len()..].trim_start().to_owned();
                lines.truncate(2);
            }
            let left = if spot.right { self.right - wide } else { self.left };
            let top = self.y + self.kit.px((spot.top - first).round() as i32);
            let high = self.kit.px(6 + LINE * (1 + lines.len() as i32));
            let look = Look::Label {
                name: label.name.into(),
                lines,
                tone: label.tone,
                side: if spot.right { Side::Left } else { Side::Right },
                locked: label.locked,
            };
            let place = RECT { left, top, right: left + wide, bottom: top + high };
            let words = format!("{}: {}", label.name, label.does);
            self.nodes.push(Node {
                parent: Some(holder),
                role: Role::Row,
                value: Value::Chosen(is_chosen(*n)),
                acts: Acts::OnPress,
                help: match (label.locked, label.changed) {
                    (true, _) => Some("Locked".into()),
                    (_, true) => Some("Not its usual job".into()),
                    _ => None,
                },
                ..Node::button(Id(name, *n as u16), words, look, place)
            });
        }
        self.gap(high.round() as i32);
        self.put_since(first_label)
    }
}

/// To the label across that is nearest: the arrows up and down go through all of them.
pub fn across(from: &Node, key: VIRTUAL_KEY, all: &[&Node]) -> Option<Id> {
    let Look::Label { side, .. } = &from.look else { return None };
    if !matches!((key, side), (VK_RIGHT, Side::Right) | (VK_LEFT, Side::Left)) {
        return None;
    }
    let other = |n: &&&Node| matches!(&n.look, Look::Label { side: there, .. } if there != side);
    all.iter().filter(other).min_by_key(|n| (n.place.top - from.place.top).abs()).map(|n| n.id)
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_END, VK_UP};

    use super::*;
    use crate::controls::node::{Action, What};
    use crate::controls::surface::{Done, Surface};
    use crate::controls::ui::AtHand;
    use crate::frame::draw::Kit;

    const PARTS: [&str; 9] =
        ["left", "right", "wheel_click", "wheel_up", "wheel_down", "top", "hypershift", "thumb_front", "thumb_back"];

    /// The mouse of the design in a room of this width, with one of its controls chosen.
    fn laid(width: i32, chosen: usize) -> (Surface, i32) {
        laid_with(width, chosen, "Scroll")
    }

    fn laid_with(width: i32, chosen: usize, does: &str) -> (Surface, i32) {
        let mice = myelin_core::mouse::embedded().expect("the mouse files");
        let mouse = mice.iter().find(|mouse| mouse.header.drawing.contains("basilisk-v3-x")).expect("the mouse");
        let svg = myelin_core::mouse::drawing(&mouse.header.drawing).expect("its drawing");
        let drawing = Drawing::read(svg).expect("a drawing");
        let kit = Kit::new(96, "Consolas");
        let mut ui = Ui::new(&kit, 20, 20 + width, AtHand::default());
        let labels =
            PARTS.map(|part| Label { part, name: part, does, tone: Tone::Text, changed: false, locked: false });
        ui.mouse("control", "Controls", &drawing, &labels, Some(chosen));
        let page = ui.done();
        let mut surface = Surface::default();
        surface.nodes = page.nodes;
        (surface, page.high)
    }

    fn label(surface: &Surface, part: &str) -> Id {
        let n = PARTS.iter().position(|one| *one == part).expect("it is there");
        surface.node(Id("control", n as u16)).expect("its label").id
    }

    #[test]
    fn it_stands_where_the_design_has_it() {
        // As wide as in the design: the content of the usual window without the panel.
        let (surface, high) = laid(611, 5);
        let place = |part: &str| {
            let r = surface.node(label(&surface, part)).expect("its label").place;
            (r.left, r.top, r.right, r.bottom)
        };
        assert_eq!(place("left"), (20, 0, 180, 42));
        assert_eq!(place("thumb_back"), (20, 240, 180, 282));
        assert_eq!(place("top"), (471, 180, 631, 222));
        assert!((338..=348).contains(&(high - 8)), "the mouse goes on below the labels: {high}");
        // Without room it becomes smaller, and never lower than its labels.
        let (surface, high) = laid(400, 5);
        let body = surface.nodes[0].place;
        assert!(body.left >= 180 && body.right <= 260, "between the labels: {body:?}");
        assert_eq!(high - 8, 298);
    }

    /// At 300 % on a screen 1920 wide the page is 435 wide, at 250 % 563.
    #[test]
    fn the_dot_of_a_label_stays_off_the_line_of_the_next() {
        for width in [435, 563, 611] {
            let (surface, _) = laid(width, 5);
            let lines: Vec<(RECT, RECT)> = surface
                .nodes
                .iter()
                .filter_map(|n| match &n.look {
                    Look::Shapes(shapes) => Some((shapes[0].0.place(), shapes[1].0.place())),
                    _ => None,
                })
                .skip(1) // the body
                .collect();
            // As they are read: "left" is the first, "wheel_up" the one below it. Both lead to the right, and the lower
            // one ends further to the right, so it passes the dot of the upper one.
            let ((_, dot), (line, end)) = (lines[0], lines[1]);
            assert!(dot.right < end.left, "the dot is beside the line at {width}");
            assert!(dot.top < line.top, "the dot of the upper one is not above the line at {width}: {dot:?} {line:?}");
        }
    }

    #[test]
    fn a_label_never_lies_over_the_next_one() {
        let long = "Ctrl+Shift+Alt+Win+Right Ctrl+Right Shift+Right Alt+Right Win+Print Screen";
        let (surface, _) = laid_with(611, 5, long);
        let mut labels: Vec<&Node> = surface.nodes.iter().filter(|n| matches!(n.look, Look::Label { .. })).collect();
        assert_eq!(labels.len(), PARTS.len());
        labels.sort_by_key(|n| (n.place.left, n.place.top));
        for two in labels.windows(2).filter(|two| two[0].place.left == two[1].place.left) {
            assert!(two[0].place.bottom <= two[1].place.top, "{:?} and {:?}", two[0], two[1]);
        }
        let Look::Label { lines, .. } = &labels[0].look else { panic!("{:?}", labels[0]) };
        assert_eq!(lines.concat(), long, "the second line has all of the rest, and what is too much ends in ...");
        assert_eq!(lines.len(), 2);
        assert!(labels[0].name.ends_with(long), "it is read whole");
    }

    #[test]
    fn the_drawing_does_what_the_labels_do() {
        let (mut surface, _) = laid(611, 5);
        for part in PARTS {
            let id = label(&surface, part);
            let place = surface.node(id.part()).expect("its part").place;
            // Somewhere on it: the middle of the large ones lies below the wheel.
            let on = (place.left..place.right)
                .flat_map(|x| (place.top..place.bottom).map(move |y| (x, y)))
                .filter(|&(x, y)| surface.at(x, y).is_some_and(|n| n.id == id))
                .count();
            assert!(on > 40, "{part} can be met: {on}");
        }
        // Between the two large buttons nothing is behind the wheel but the wheel.
        let wheel = surface.node(label(&surface, "wheel_click").part()).expect("its part").place;
        let (x, y) = ((wheel.left + wheel.right) / 2, (wheel.top + wheel.bottom) / 2);
        let id = label(&surface, "wheel_click");
        assert_eq!(surface.press(x, y, 5), Some(Action { id, what: What::Pressed }));
        surface.moved(x, y, 5);
        assert_eq!(surface.hot, Some(id), "both show it");
        // All of the wheel stays so when the button behind it is chosen.
        let (surface, _) = laid(611, 1);
        for part in ["wheel_click", "wheel_up", "wheel_down", "top"] {
            let id = label(&surface, part);
            let shape = &surface.node(id.part()).expect("its part");
            let inside = (shape.place.left..shape.place.right)
                .flat_map(|x| (shape.place.top..shape.place.bottom).map(move |y| (x, y)))
                .filter(|&(x, y)| shape.is_at(x, y));
            for (x, y) in inside {
                assert_eq!(surface.at(x, y).map(|n| n.id), Some(id), "{part} at {x}, {y}");
            }
        }
        // Outside of the mouse, but inside of what surrounds a round part.
        let left = surface.node(label(&surface, "left").part()).expect("its part").place;
        assert_eq!(surface.at(left.left + 1, left.top + 1).map(|n| n.id), None);
    }

    #[test]
    fn the_arrows_choose_down_the_columns_and_across() {
        let (surface, _) = laid(611, 5);
        let key = |from: &str, key| match surface.key(label(&surface, from), key, false) {
            Some(Done::Acts(Action { id, what: What::Pressed })) => PARTS[usize::from(id.1)],
            None => "",
            other => panic!("{other:?}"),
        };
        assert_eq!(key("left", VK_DOWN), "wheel_up");
        assert_eq!(key("thumb_back", VK_DOWN), "right", "the other column goes on");
        assert_eq!(key("right", VK_UP), "thumb_back");
        assert_eq!((key("left", VK_UP), key("left", VK_END)), ("", "top"));
        assert_eq!(key("hypershift", VK_RIGHT), "wheel_down", "beside it");
        assert_eq!(key("thumb_back", VK_RIGHT), "top", "the nearest");
        assert_eq!(key("top", VK_LEFT), "thumb_front");
        assert_eq!((key("left", VK_LEFT), key("top", VK_RIGHT)), ("", ""));
    }
}
