//! The keys, in one table: one key for each job. The bar, the menu, the tooltip and the Features window read them here.

use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_F1, VK_F24, VK_F5};

/// What the program can be told to do by a button, a row of the menu or a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Command {
    Refresh,
    Features,
    Menu,
    UndoAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct With {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

const ALONE: With = With { ctrl: false, shift: false, alt: false };

/// Name, command, key.
type Line = (&'static str, Command, Option<(VIRTUAL_KEY, With)>);
const TABLE: [Line; 4] = [
    ("Refresh", Command::Refresh, Some((VK_F5, ALONE))),
    ("Features", Command::Features, Some((VK_F1, ALONE))),
    ("Menu", Command::Menu, None),
    ("Undo all changes", Command::UndoAll, None),
];

#[cfg(feature = "recorded")]
pub fn all() -> impl Iterator<Item = Command> {
    TABLE.iter().map(|(_, command, _)| *command)
}

pub fn command_for(key: VIRTUAL_KEY, with: With) -> Option<Command> {
    TABLE.iter().find(|(_, _, k)| *k == Some((key, with))).map(|(_, command, _)| *command)
}

pub fn name(command: Command) -> &'static str {
    TABLE.iter().find(|(_, c, _)| *c == command).map_or("", |(name, ..)| name)
}

/// How a person reads the key of a command; empty without one.
pub fn shown(command: Command) -> String {
    let Some((key, with)) = TABLE.iter().find(|(_, c, _)| *c == command).and_then(|(.., key)| *key) else {
        return String::new();
    };
    let mut words = String::new();
    for (held, name) in [(with.ctrl, "Ctrl+"), (with.shift, "Shift+"), (with.alt, "Alt+")] {
        if held {
            words += name;
        }
    }
    if (VK_F1.0..=VK_F24.0).contains(&key.0) {
        words + &format!("F{}", key.0 - VK_F1.0 + 1)
    } else {
        // Letters and digits are their own code.
        words + &char::from_u32(u32::from(key.0)).map(String::from).unwrap_or_default()
    }
}

/// `Name (Key)`, or only the name.
pub fn tip(command: Command) -> String {
    let key = shown(command);
    if key.is_empty() {
        name(command).to_owned()
    } else {
        format!("{} ({key})", name(command))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_stands_once_and_no_key_has_two() {
        for (i, a) in TABLE.iter().enumerate() {
            for b in &TABLE[i + 1..] {
                assert_ne!(a.1, b.1, "{} stands twice", a.0);
                assert!(a.2.is_none() || a.2 != b.2, "{} and {} have one key", a.0, b.0);
            }
        }
    }

    #[test]
    fn a_key_with_another_held_is_another_key() {
        assert_eq!(command_for(VK_F1, ALONE), Some(Command::Features));
        for with in [With { shift: true, ..ALONE }, With { ctrl: true, ..ALONE }, With { alt: true, ..ALONE }] {
            assert_eq!(command_for(VK_F1, with), None);
        }
    }

    #[test]
    fn the_tip_names_the_key() {
        assert_eq!(tip(Command::Refresh), "Refresh (F5)");
        assert_eq!(tip(Command::Menu), "Menu");
    }
}
