//! The list of everything the program does, with its keys. For a person, what is not in it does not exist.

use windows::Win32::Foundation::RECT;

use super::draw::{Face, Kit, Side};
use super::keys::{self, Command};
use super::Screen;
use crate::controls::node::{Id, Look, Node, Role, Tone};
use crate::controls::sizes::LINE;

/// One row: the keys of its commands, then its name, then what it does for the person.
#[derive(Debug, Clone, Copy)]
pub struct Feature {
    pub name: &'static str,
    pub commands: &'static [Command],
    pub text: &'static str,
}

const EVERY_CHANGE: [Feature; 2] = [
    Feature {
        name: "Undo",
        commands: &[],
        text: "Each change is written to the mouse at once, read back, and can be undone.",
    },
    Feature {
        name: "Backup",
        commands: &[],
        text: "Every setting is saved before the first change. The last 20 are kept.",
    },
];

const ABOUT: [Feature; 3] = [
    Feature { name: "Version", commands: &[], text: env!("CARGO_PKG_VERSION") },
    Feature { name: "License", commands: &[], text: "Free software under the GPL-3.0." },
    Feature { name: "Trademarks", commands: &[], text: "Not affiliated with Razer." },
];

const KEYS: [Feature; 6] = [
    Feature { name: "Tab / Shift+Tab", commands: &[], text: "Goes to the next or the previous control." },
    Feature {
        name: "← → ↑ ↓",
        commands: &[],
        text: "Move in a list, and move a slider by one step. While the key stays down the value only moves; it is \
               written when the key comes up.",
    },
    Feature { name: "Space / Enter", commands: &[], text: "Presses what has the keyboard, or chooses it in a list." },
    Feature { name: "", commands: &[Command::Refresh], text: "Reads every setting from the mouse again." },
    Feature {
        name: "Esc",
        commands: &[],
        text: "Takes back what is being typed, or closes an explanation or a question.",
    },
    Feature { name: "", commands: &[Command::Features], text: "Opens and closes this list. Esc closes it too." },
];

const EDGE: i32 = 22;
/// Beside the scroll bar.
const RIGHT: i32 = 11;
const BETWEEN: i32 = 20;

/// The first column of a row: its keys, then its name.
pub(super) fn name(feature: &Feature) -> String {
    let keys = feature.commands.iter().map(|c| keys::shown(*c)).filter(|key| !key.is_empty());
    let name = Some(feature.name.to_owned()).filter(|name| !name.is_empty());
    keys.chain(name).collect::<Vec<_>>().join(" / ")
}

/// The title of each section and its rows, in their order. `tray`: those of what goes on without the window.
pub(super) fn sections(
    screens: &[Box<dyn Screen>],
    tray: &'static [Feature],
) -> Vec<(&'static str, &'static [Feature])> {
    let own = screens.iter().map(|screen| (screen.id().name(), screen.features()));
    let all = [("Every change", &EVERY_CHANGE[..]), ("Tray", tray), ("About", &ABOUT[..]), ("Keys", &KEYS[..])];
    own.chain(all.into_iter().filter(|(_, rows)| !rows.is_empty())).collect()
}

/// The whole list, laid out for a window so wide, and how high it is.
pub fn layout(kit: &Kit, width: i32, screens: &[Box<dyn Screen>], tray: &'static [Feature]) -> (Vec<Node>, i32) {
    let sections = sections(screens, tray);
    let (left, room) = (kit.px(EDGE), (width - kit.px(EDGE) - kit.px(RIGHT)).max(kit.px(200)));
    let longest = sections.iter().flat_map(|(_, rows)| rows.iter()).map(|f| kit.wide(&name(f), Face::Words)).max();
    let column = longest.unwrap_or(0).min(room * 36 / 100);
    let second = left + column + kit.px(BETWEEN);

    let (mut nodes, mut y, mut number) = (Vec::new(), kit.px(14), 0);
    let mut add = |top: i32, high: i32, role: Role, name: String, look: Look| {
        number += 1;
        let place = RECT { left, top, right: left + room, bottom: top + high };
        nodes.push(Node::new(Id("feature", number), role, name, look, place));
        top + high
    };
    for (i, (title, rows)) in sections.iter().enumerate() {
        if i > 0 {
            y += kit.px(10);
        }
        let lines = vec![(*title).to_owned()];
        let look = Look::Words { lines, face: Face::Heading, tone: Tone::Heading, side: Side::Left };
        y = add(y, kit.px(28), Role::Heading, (*title).to_owned(), look);
        for row in *rows {
            let first = name(row);
            let left = kit.wrapped(&first, column, Face::Words);
            let right = kit.wrapped(row.text, room - column - kit.px(BETWEEN), Face::Words);
            let high = left.len().max(right.len()) as i32 * kit.px(LINE);
            let tones = (Tone::Text, Tone::Muted);
            y = add(y, high, Role::Words, format!("{first}: {}", row.text), Look::Pair { left, right, second, tones });
            y += kit.px(7);
        }
    }
    (nodes, y + kit.px(8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tray_has_its_section_only_when_it_has_rows() {
        static ROWS: [Feature; 1] = [Feature { name: "Icon", commands: &[], text: "Shows something." }];
        let titles = |tray: &'static [Feature]| sections(&[], tray).iter().map(|s| s.0).collect::<Vec<_>>();
        assert_eq!(titles(&ROWS), ["Every change", "Tray", "About", "Keys"]);
        assert_eq!(titles(&[]), ["Every change", "About", "Keys"]);
        let last = KEYS.last().expect("a row");
        assert_eq!(name(last), "F1", "how the list itself is opened");
    }
}
