//! A window full of nodes, and what pointer and keyboard do to them. It knows nothing of Windows' messages, so it is
//! tried without a window.

use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DOWN, VK_RETURN, VK_SPACE};

use super::node::{Action, Acts, Id, Node, Role, Value, What};
use super::{group, mouse};

/// What came of a key.
#[derive(Debug, Clone, PartialEq)]
pub enum Done {
    Acts(Action),
    /// The keyboard goes to another choice; nothing is chosen yet.
    Moves(Id),
    /// The knob goes there. It is meant when the key comes up.
    Slides(f64),
}

#[derive(Debug, Default)]
pub struct Surface {
    pub nodes: Vec<Node>,
    /// Under the pointer.
    pub hot: Option<Id>,
    pub pressed: Option<Id>,
    /// The pointer is still on what it pressed.
    pub over: bool,
    /// The slider that is being moved, by the pointer or by a key, and where its knob is before it is let go.
    pub drag: Option<(Id, f64)>,
    /// How far down the content is scrolled, how high all of it is, and how much is in sight.
    pub down: i32,
    pub high: i32,
    pub seen: i32,
    /// How much of the time of the confirmation is left, for the line at its lower edge.
    pub time: Option<f32>,
    wheel: i32,
}

impl Surface {
    pub fn node(&self, id: Id) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// The uppermost at a point of the window.
    pub fn at(&self, x: i32, y: i32) -> Option<&Node> {
        let y = y + self.down;
        let meant = |n: &Node| n.acts != Acts::Never || n.is_typed_in() || n.tip.is_some();
        let node = self.nodes.iter().rev().find(|n| meant(n) && n.is_at(x, y))?;
        // A part of the drawing stands for its label.
        self.node(node.id.whole())
    }

    /// The pointer moved. Whether something looks different now.
    pub fn moved(&mut self, x: i32, y: i32, knob: i32) -> bool {
        let now = self.at(x, y).map(|n| n.id);
        let over = self.pressed.is_some() && now == self.pressed;
        let drag =
            if self.pressed.is_some() { self.pressed.and_then(|id| self.slid_to(id, x, knob)) } else { self.drag };
        let changed = now != self.hot || over != self.over || drag != self.drag;
        (self.hot, self.over, self.drag) = (now, over, drag);
        changed
    }

    fn slid_to(&self, id: Id, x: i32, knob: i32) -> Option<(Id, f64)> {
        let node = self.node(id)?;
        let (Acts::Dragged, Value::Range(range)) = (node.acts, &node.value) else { return None };
        let (from, to) = node.track(knob);
        Some((id, range.at_part(f64::from(x - from) / f64::from((to - from).max(1)))))
    }

    /// The button of the mouse went down. What it does at once, if anything.
    pub fn press(&mut self, x: i32, y: i32, knob: i32) -> Option<Action> {
        let node = self.at(x, y).filter(|n| n.is_usable())?;
        let (id, acts) = (node.id, node.acts);
        if acts == Acts::OnPress {
            return Some(Action { id, what: What::Pressed });
        }
        self.pressed = Some(id);
        self.over = true;
        self.drag = self.slid_to(id, x, knob);
        None
    }

    /// The button of the mouse came up.
    pub fn release(&mut self, x: i32, y: i32) -> Option<Action> {
        let id = self.pressed.take()?;
        self.over = false;
        if let Some((_, to)) = self.drag.take() {
            return self.slid(id, to);
        }
        self.at(x, y).filter(|n| n.id == id && n.is_usable()).map(|_| Action { id, what: What::Pressed })
    }

    /// Let go there. Where it was before, nothing is to be done.
    pub fn slid(&self, id: Id, to: f64) -> Option<Action> {
        let node = self.node(id).filter(|n| n.is_usable())?;
        let Value::Range(range) = &node.value else { return None };
        (to != range.at).then_some(Action { id, what: What::Slid(to) })
    }

    /// Something else took the pointer: nothing is pressed any more, and nothing was chosen.
    pub fn lost(&mut self) {
        (self.pressed, self.over, self.drag) = (None, false, None);
    }

    /// What a key does to the one that has the keyboard. `held`: it was down already.
    pub fn key(&self, focus: Id, key: VIRTUAL_KEY, held: bool) -> Option<Done> {
        let node = self.node(focus).filter(|n| n.is_usable())?;
        if let Value::Range(range) = &node.value {
            // From where the knob is while the key stays down.
            let from = self.drag.filter(|(id, _)| *id == focus).map_or(range.at, |(_, at)| at);
            return range.keyed(key, from).map(Done::Slides);
        }
        if group::is_member(node) {
            let all: Vec<&Node> = self.nodes.iter().filter(|n| n.parent == node.parent && n.is_usable()).collect();
            let at = all.iter().position(|n| n.id == focus)?;
            if let Some(to) = mouse::across(node, key, &all) {
                return Some(Done::Acts(Action { id: to, what: What::Pressed }));
            }
            if matches!(node.role, Role::Row | Role::Option) {
                if let Some(to) = group::in_list(key, at, all.len()) {
                    let id = all[to].id;
                    let row = node.role == Role::Row;
                    let done = if row { Done::Acts(Action { id, what: What::Pressed }) } else { Done::Moves(id) };
                    return (to != at).then_some(done);
                }
            } else if let Some(to) = group::move_to(key, at, all.len()) {
                return Some(Done::Moves(all[to].id));
            }
        }
        let opens = node.role == Role::Drop && key == VK_DOWN;
        let presses = matches!(key, VK_SPACE | VK_RETURN) || opens;
        (presses && !held).then_some(Done::Acts(Action { id: focus, what: What::Pressed }))
    }

    /// Where the content would stand after scrolling there.
    pub fn scrolled(&self, to: i32) -> i32 {
        to.min(self.high - self.seen).max(0)
    }

    /// The lines that a turn of the wheel is worth, where a whole step is worth so many; a fine wheel sends small parts
    /// of a step.
    pub fn wheel(&mut self, by: i32, step: i32) -> i32 {
        const STEP: i32 = 120;
        if step < 1 {
            return 0;
        }
        self.wheel += by;
        let lines = self.wheel * step / STEP;
        self.wheel -= lines * STEP / step;
        lines
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_END, VK_HOME, VK_NEXT, VK_RIGHT, VK_UP};

    use super::*;
    use crate::controls::node::Look;
    use crate::controls::range::Range;

    fn surface() -> Surface {
        let at = |top: i32| RECT { left: 0, top, right: 116, bottom: top + 20 };
        let range = Range::even((0.0, 100.0), 1.0, 50.0, |n| n.to_string());
        let row = |i: u16| Node {
            parent: Some(Id("list", 0)),
            acts: Acts::OnPress,
            role: Role::Row,
            ..Node::button(Id("row", i), "row", Look::Press, at(100 + 20 * i32::from(i)))
        };
        let nodes = vec![
            Node::button(Id("a", 0), "a", Look::Press, at(0)),
            Node { enabled: false, ..Node::button(Id("grey", 0), "grey", Look::Press, at(20)) },
            Node {
                value: Value::Range(range),
                acts: Acts::Dragged,
                ..Node::button(Id("slider", 0), "slider", Look::Slider, at(40))
            },
            row(0),
            row(1),
            row(2),
        ];
        Surface { nodes, high: 200, seen: 100, ..Surface::default() }
    }

    const A: Id = Id("a", 0);
    const SLIDER: Id = Id("slider", 0);

    #[test]
    fn a_button_acts_when_it_is_released_on_it() {
        let mut s = surface();
        assert_eq!(s.press(5, 5, 8), None);
        assert_eq!((s.pressed, s.over), (Some(A), true));
        assert_eq!(s.release(5, 5), Some(Action { id: A, what: What::Pressed }));
    }

    #[test]
    fn dragged_away_it_does_nothing_and_coming_back_presses_again() {
        let mut s = surface();
        s.press(5, 5, 8);
        assert!(s.moved(5, 95, 8));
        assert!(!s.over);
        assert!(s.moved(5, 5, 8));
        assert!(s.over);
        s.moved(5, 95, 8);
        assert_eq!(s.release(5, 95), None);
    }

    #[test]
    fn a_grey_one_and_a_lost_pointer_do_nothing() {
        let mut s = surface();
        assert_eq!(s.press(5, 25, 8), None);
        assert_eq!(s.release(5, 25), None);
        s.press(5, 5, 8);
        s.lost();
        assert_eq!(s.release(5, 5), None);
        assert_eq!(s.key(Id("grey", 0), VK_SPACE, false), None);
    }

    #[test]
    fn a_slider_is_told_once_where_it_was_let_go() {
        let mut s = surface();
        assert_eq!(s.press(58, 50, 8), None);
        assert_eq!(s.drag, Some((SLIDER, 50.0)));
        s.moved(500, 50, 8);
        assert_eq!(s.drag, Some((SLIDER, 100.0)));
        s.moved(33, 90, 8);
        assert_eq!(s.release(33, 90), Some(Action { id: SLIDER, what: What::Slid(25.0) }));
        assert_eq!(s.drag, None);
    }

    #[test]
    fn a_slider_let_go_where_it_was_does_nothing() {
        let mut s = surface();
        s.press(58, 50, 8);
        assert_eq!(s.release(58, 50), None);
    }

    #[test]
    fn a_key_moves_the_knob_on_from_where_it_is() {
        let mut s = surface();
        let to = |s: &Surface, key| s.key(SLIDER, key, true);
        assert_eq!(to(&s, VK_RIGHT), Some(Done::Slides(51.0)));
        assert_eq!(to(&s, VK_NEXT), Some(Done::Slides(40.0)));
        assert_eq!(to(&s, VK_END), Some(Done::Slides(100.0)));
        assert_eq!(to(&s, VK_SPACE), None);
        s.drag = Some((SLIDER, 60.0));
        assert_eq!(to(&s, VK_RIGHT), Some(Done::Slides(61.0)));
        // The pointer passing over it changes nothing.
        s.moved(5, 50, 8);
        assert_eq!(s.drag, Some((SLIDER, 60.0)));
    }

    #[test]
    fn the_arrows_choose_the_next_row_and_stop_at_the_ends() {
        let s = surface();
        let to = |from: u16, key| match s.key(Id("row", from), key, true) {
            Some(Done::Acts(action)) => Some(action.id.1),
            _ => None,
        };
        assert_eq!(to(0, VK_DOWN), Some(1));
        assert_eq!(to(0, VK_UP), None);
        assert_eq!(to(0, VK_END), Some(2));
        assert_eq!(to(2, VK_DOWN), None);
        assert_eq!(to(2, VK_HOME), Some(0));
    }

    #[test]
    fn among_written_choices_the_arrows_only_move() {
        let mut s = surface();
        for node in &mut s.nodes[3..] {
            (node.role, node.acts) = (Role::Choice, Acts::OnRelease);
        }
        s.nodes[4].enabled = false;
        assert_eq!(s.key(Id("row", 0), VK_DOWN, true), Some(Done::Moves(Id("row", 2))), "past the grey one");
        assert_eq!(s.key(Id("row", 2), VK_DOWN, true), Some(Done::Moves(Id("row", 0))), "around the end");
        let made = Done::Acts(Action { id: Id("row", 2), what: What::Pressed });
        assert_eq!(s.key(Id("row", 2), VK_SPACE, false), Some(made));
    }

    #[test]
    fn a_held_key_presses_once() {
        let s = surface();
        assert!(s.key(A, VK_SPACE, false).is_some());
        assert!(s.key(A, VK_SPACE, true).is_none());
    }

    #[test]
    fn small_turns_of_the_wheel_add_up() {
        let mut s = surface();
        assert_eq!(s.wheel(120, 3), 3);
        assert_eq!((0..4).map(|_| s.wheel(-30, 3)).sum::<i32>(), -3);
        assert_eq!((s.wheel(120, 7), s.wheel(-240, 1)), (7, -2), "as many as Windows is told");
        assert_eq!(s.wheel(120, 0), 0, "a wheel that shall not scroll");
        assert_eq!((s.scrolled(-5), s.scrolled(50), s.scrolled(500)), (0, 50, 100));
    }

    #[test]
    fn what_is_scrolled_is_hit_where_it_is_seen() {
        let mut s = surface();
        s.down = 100;
        assert_eq!(s.at(5, 5).map(|n| n.id), Some(Id("row", 0)));
    }
}
