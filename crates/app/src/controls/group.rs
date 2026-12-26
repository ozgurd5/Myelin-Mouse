//! Several of which one is chosen: one stop of `Tab`, and the arrows move inside.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP,
};

use super::node::{Id, Node, Role, Value};

/// Where a key moves the keyboard among `count` choices from the one at `at`, around the ends. A choice is written to
/// the mouse, so it is only made with `Space` or `Enter`, and passing over it writes nothing.
pub fn move_to(key: VIRTUAL_KEY, at: usize, count: usize) -> Option<usize> {
    if at >= count {
        return None;
    }
    match key {
        VK_DOWN | VK_RIGHT => Some((at + 1) % count),
        VK_UP | VK_LEFT => Some((at + count - 1) % count),
        VK_HOME => Some(0),
        VK_END => Some(count - 1),
        _ => None,
    }
}

/// The same in a list, which ends at its ends, as every list of Windows. Rows that only show something else are chosen
/// on the way.
pub fn in_list(key: VIRTUAL_KEY, at: usize, count: usize) -> Option<usize> {
    if at >= count {
        return None;
    }
    match key {
        VK_UP => Some(at.saturating_sub(1)),
        VK_DOWN => Some((at + 1).min(count - 1)),
        VK_HOME | VK_PRIOR => Some(0),
        VK_END | VK_NEXT => Some(count - 1),
        _ => None,
    }
}

/// Whether it is one of several that share a stop.
pub fn is_member(node: &Node) -> bool {
    matches!(node.role, Role::Row | Role::Option | Role::Choice)
}

/// `Tab` stops where the keyboard is, else at what is chosen, else at the first that can be used.
pub fn settle(nodes: &mut [Node], focus: Option<Id>) {
    let groups: Vec<Id> = nodes.iter().filter(|n| matches!(n.role, Role::List | Role::Group)).map(|n| n.id).collect();
    for group in groups {
        let inside = || nodes.iter().filter(|n| n.parent == Some(group) && is_member(n) && n.is_usable());
        let stop = inside()
            .find(|n| Some(n.id) == focus)
            .or_else(|| inside().find(|n| n.value == Value::Chosen(true)))
            .or_else(|| inside().next())
            .map(|n| n.id);
        for node in nodes.iter_mut().filter(|n| n.parent == Some(group) && is_member(n)) {
            node.stop = Some(node.id) == stop;
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_RETURN, VK_TAB};

    use super::*;
    use crate::controls::node::Look;

    #[test]
    fn the_arrows_go_round_and_to_either_end() {
        assert_eq!(move_to(VK_DOWN, 0, 3), Some(1));
        assert_eq!(move_to(VK_RIGHT, 2, 3), Some(0));
        assert_eq!(move_to(VK_UP, 0, 3), Some(2));
        assert_eq!(move_to(VK_LEFT, 2, 3), Some(1));
        assert_eq!(move_to(VK_HOME, 2, 3), Some(0));
        assert_eq!(move_to(VK_END, 0, 3), Some(2));
    }

    #[test]
    fn every_other_key_is_left_alone() {
        assert_eq!(move_to(VK_RETURN, 1, 3), None);
        assert_eq!(move_to(VK_TAB, 1, 3), None);
        assert_eq!(move_to(VK_DOWN, 0, 0), None);
    }

    #[test]
    fn a_list_ends_at_its_ends() {
        assert_eq!((in_list(VK_UP, 0, 3), in_list(VK_DOWN, 2, 3)), (Some(0), Some(2)));
        assert_eq!((in_list(VK_NEXT, 0, 3), in_list(VK_LEFT, 1, 3)), (Some(2), None));
    }

    #[test]
    fn a_group_is_one_stop() {
        let one = |i: u16, chosen: bool, enabled: bool| Node {
            parent: Some(Id("rate", 100)),
            role: Role::Choice,
            value: Value::Chosen(chosen),
            enabled,
            ..Node::button(Id("rate", i), "a rate", Look::Press, RECT::default())
        };
        let group = Node::new(Id("rate", 100), Role::Group, "Report rate", Look::Nothing, RECT::default());
        let stops = |nodes: &[Node]| nodes.iter().filter(|n| n.stop).map(|n| n.id.1).collect::<Vec<_>>();
        let mut nodes = vec![group.clone(), one(0, false, true), one(1, true, true), one(2, false, true)];
        settle(&mut nodes, None);
        assert_eq!(stops(&nodes), [1], "what is chosen");
        settle(&mut nodes, Some(Id("rate", 2)));
        assert_eq!(stops(&nodes), [2], "where the keyboard is");
        let mut nodes = vec![group, one(0, false, false), one(1, false, true)];
        settle(&mut nodes, None);
        assert_eq!(stops(&nodes), [1], "the first that can be used");
    }
}
