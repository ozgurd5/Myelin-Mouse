//! The keys of a keyboard as the mouse stores them: a usage of the HID keyboard page and a set of modifiers. A key is
//! its place on the keyboard, so a shortcut stays the same key in every layout; it is named by the layout now in use.
//!
//! A place is the scan code that Windows tells with a key, and `0xE000` with it for an extended one.

use myelin_core::value::Action;
use myelin_host::System;

/// The modifiers in the order they are written. The right-hand ones are the same bits four higher, and read the same but
/// for the right `Alt`: on many keyboards it is `AltGr`, and another shortcut.
const MODIFIERS: [(u8, &str); 5] = [(0x11, "Ctrl"), (0x22, "Shift"), (0x04, "Alt"), (0x40, "Right Alt"), (0x88, "Win")];

/// Where the modifiers are. Windows itself knows only one of each, but `AltGr` types what the left `Alt` does not.
const HELD: [(u16, u8); 8] = [
    (0x1D, 0x01),
    (0x2A, 0x02),
    (0x38, 0x04),
    (0xE05B, 0x08),
    (0xE01D, 0x01),
    (0x36, 0x02),
    (0xE038, 0x40),
    (0xE05C, 0x08),
];

/// The keys that can be chosen from a list, as many keyboards have none of them: Print Screen, Scroll Lock, Pause,
/// Insert, Menu, F13 to F24.
pub const OTHERS: [u8; 17] =
    [0x46, 0x47, 0x48, 0x49, 0x65, 0x68, 0x69, 0x6A, 0x6B, 0x6C, 0x6D, 0x6E, 0x6F, 0x70, 0x71, 0x72, 0x73];

struct Key {
    usage: u8,
    /// Its place.
    scan: u16,
    /// On a US keyboard. A name of one character is what the key types, which the layout knows better.
    name: &'static str,
}

const fn key(usage: u8, scan: u16, name: &'static str) -> Key {
    Key { usage, scan, name }
}

#[rustfmt::skip]
const KEYS: [Key; 109] = [
    key(0x04, 0x1E, "A"), key(0x05, 0x30, "B"), key(0x06, 0x2E, "C"), key(0x07, 0x20, "D"), key(0x08, 0x12, "E"),
    key(0x09, 0x21, "F"), key(0x0A, 0x22, "G"), key(0x0B, 0x23, "H"), key(0x0C, 0x17, "I"), key(0x0D, 0x24, "J"),
    key(0x0E, 0x25, "K"), key(0x0F, 0x26, "L"), key(0x10, 0x32, "M"), key(0x11, 0x31, "N"), key(0x12, 0x18, "O"),
    key(0x13, 0x19, "P"), key(0x14, 0x10, "Q"), key(0x15, 0x13, "R"), key(0x16, 0x1F, "S"), key(0x17, 0x14, "T"),
    key(0x18, 0x16, "U"), key(0x19, 0x2F, "V"), key(0x1A, 0x11, "W"), key(0x1B, 0x2D, "X"), key(0x1C, 0x15, "Y"),
    key(0x1D, 0x2C, "Z"),
    key(0x1E, 0x02, "1"), key(0x1F, 0x03, "2"), key(0x20, 0x04, "3"), key(0x21, 0x05, "4"), key(0x22, 0x06, "5"),
    key(0x23, 0x07, "6"), key(0x24, 0x08, "7"), key(0x25, 0x09, "8"), key(0x26, 0x0A, "9"), key(0x27, 0x0B, "0"),
    key(0x28, 0x1C, "Enter"), key(0x29, 0x01, "Esc"), key(0x2A, 0x0E, "Backspace"), key(0x2B, 0x0F, "Tab"),
    key(0x2C, 0x39, "Space"), key(0x2D, 0x0C, "-"), key(0x2E, 0x0D, "="), key(0x2F, 0x1A, "["), key(0x30, 0x1B, "]"),
    key(0x31, 0x2B, "\\"), key(0x33, 0x27, ";"), key(0x34, 0x28, "'"), key(0x35, 0x29, "`"), key(0x36, 0x33, ","),
    key(0x37, 0x34, "."), key(0x38, 0x35, "/"), key(0x39, 0x3A, "Caps Lock"),
    key(0x3A, 0x3B, "F1"), key(0x3B, 0x3C, "F2"), key(0x3C, 0x3D, "F3"), key(0x3D, 0x3E, "F4"), key(0x3E, 0x3F, "F5"),
    key(0x3F, 0x40, "F6"), key(0x40, 0x41, "F7"), key(0x41, 0x42, "F8"), key(0x42, 0x43, "F9"),
    key(0x43, 0x44, "F10"), key(0x44, 0x57, "F11"), key(0x45, 0x58, "F12"),
    key(0x46, 0xE037, "Print Screen"), key(0x47, 0x46, "Scroll Lock"), key(0x48, 0x45, "Pause"),
    key(0x49, 0xE052, "Insert"), key(0x4A, 0xE047, "Home"), key(0x4B, 0xE049, "Page Up"), key(0x4C, 0xE053, "Delete"),
    key(0x4D, 0xE04F, "End"), key(0x4E, 0xE051, "Page Down"), key(0x4F, 0xE04D, "Right arrow"),
    key(0x50, 0xE04B, "Left arrow"), key(0x51, 0xE050, "Down arrow"), key(0x52, 0xE048, "Up arrow"),
    key(0x53, 0xE045, "Num Lock"), key(0x54, 0xE035, "Num /"), key(0x55, 0x37, "Num *"), key(0x56, 0x4A, "Num -"),
    key(0x57, 0x4E, "Num +"), key(0x58, 0xE01C, "Num Enter"), key(0x59, 0x4F, "Num 1"), key(0x5A, 0x50, "Num 2"),
    key(0x5B, 0x51, "Num 3"), key(0x5C, 0x4B, "Num 4"), key(0x5D, 0x4C, "Num 5"), key(0x5E, 0x4D, "Num 6"),
    key(0x5F, 0x47, "Num 7"), key(0x60, 0x48, "Num 8"), key(0x61, 0x49, "Num 9"), key(0x62, 0x52, "Num 0"),
    key(0x63, 0x53, "Num ."), key(0x64, 0x56, "<"), key(0x65, 0xE05D, "Menu"),
    key(0x68, 0x64, "F13"), key(0x69, 0x65, "F14"), key(0x6A, 0x66, "F15"), key(0x6B, 0x67, "F16"),
    key(0x6C, 0x68, "F17"), key(0x6D, 0x69, "F18"), key(0x6E, 0x6A, "F19"), key(0x6F, 0x6B, "F20"),
    key(0x70, 0x6C, "F21"), key(0x71, 0x6D, "F22"), key(0x72, 0x6E, "F23"), key(0x73, 0x76, "F24"),
];

/// A key by its usage: what the layout has on it when it types something, else its name. One this table does not know,
/// which only other software sets, is its number.
pub fn name(usage: u8, system: &dyn System) -> String {
    let Some(key) = KEYS.iter().find(|key| key.usage == usage) else { return format!("0x{usage:02X}") };
    if key.name.chars().count() > 1 {
        return key.name.into();
    }
    system.letter_at(key.scan).map_or_else(|| key.name.into(), String::from)
}

/// The modifier in this place, to be joined with the others held; `None` for any other key.
pub fn modifier(scan: u16) -> Option<u8> {
    HELD.iter().find(|(place, _)| *place == scan).map(|(_, bit)| *bit)
}

/// What a key pressed with these modifiers held gives a button. `None` for a modifier, and for a key that the mouse
/// cannot send.
pub fn recorded(scan: u16, modifiers: u8) -> Option<Action> {
    let place = match scan {
        // Windows' own names for Print Screen while Alt is held, and for Pause while Ctrl is.
        0x54 => 0xE037,
        0xE046 => 0x45,
        other => other,
    };
    let key = KEYS.iter().find(|key| key.scan == place)?;
    Some(Action::Key { modifiers, key: key.usage })
}

/// "Ctrl+Shift", for what is held without a key yet.
pub fn held(modifiers: u8) -> String {
    let text = before(modifiers);
    text.strip_suffix('+').map(str::to_owned).unwrap_or(text)
}

/// "Ctrl+Shift+C".
pub fn shortcut(modifiers: u8, key: u8, system: &dyn System) -> String {
    before(modifiers) + &name(key, system)
}

/// The modifiers as they stand before a key: "Ctrl+Shift+".
fn before(modifiers: u8) -> String {
    let mut text = String::new();
    for (bits, name) in MODIFIERS {
        if modifiers & bits != 0 {
            text += name;
            text.push('+');
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_key_stands_twice() {
        for (at, key) in KEYS.iter().enumerate() {
            assert!(!key.name.is_empty());
            let twin = KEYS[at + 1..].iter().find(|k| k.usage == key.usage || k.scan == key.scan || k.name == key.name);
            assert!(twin.is_none(), "{} and {}", key.name, twin.map_or("", |k| k.name));
        }
    }

    #[test]
    fn a_key_is_recorded_by_its_place_with_what_is_held() {
        let key = |modifiers, key| Some(Action::Key { modifiers, key });
        let ctrl_shift = [0x1D, 0x2A].iter().filter_map(|&scan| modifier(scan)).sum();
        assert_eq!(recorded(0x2E, ctrl_shift), key(0x03, 0x06));
        assert_eq!(
            (recorded(0x64, 0), recorded(0x01, 0), recorded(0x0F, 1)),
            (key(0, 0x68), key(0, 0x29), key(1, 0x2B))
        );
        // One place, extended or not, is two keys.
        assert_eq!((recorded(0x4B, 0), recorded(0xE04B, 0)), (key(0, 0x5C), key(0, 0x50)));
        assert_eq!((recorded(0x45, 0), recorded(0xE045, 0)), (key(0, 0x48), key(0, 0x53)));
        assert_eq!((recorded(0xE037, 0), recorded(0x54, 4)), (key(0, 0x46), key(4, 0x46)), "Print Screen with Alt");
        assert_eq!(recorded(0xE046, 1), key(1, 0x48), "Pause with Ctrl");
        assert_eq!((recorded(0x46, 1), recorded(0x7D, 0), recorded(0, 0)), (key(1, 0x47), None, None));
    }

    #[test]
    fn a_modifier_is_no_key_and_only_the_right_alt_is_another_than_the_left() {
        for (scan, bit, name) in [
            (0x1D, 0x01, "Ctrl"),
            (0xE01D, 0x01, "Ctrl"),
            (0x2A, 0x02, "Shift"),
            (0x36, 0x02, "Shift"),
            (0x38, 0x04, "Alt"),
            (0xE038, 0x40, "Right Alt"),
            (0xE05B, 0x08, "Win"),
            (0xE05C, 0x08, "Win"),
        ] {
            assert_eq!((modifier(scan), recorded(scan, bit)), (Some(bit), None));
            assert_eq!(held(bit), name);
        }
        assert_eq!((modifier(0x2E), held(0), held(0x0F)), (None, String::new(), "Ctrl+Shift+Alt+Win".into()));
    }

    #[test]
    fn every_other_key_has_a_name() {
        let names = OTHERS.map(|usage| KEYS.iter().find(|key| key.usage == usage).map_or("", |key| key.name));
        assert_eq!(names[..6], ["Print Screen", "Scroll Lock", "Pause", "Insert", "Menu", "F13"]);
        assert_eq!((names[16], names.iter().filter(|name| name.starts_with('F')).count()), ("F24", 12));
    }

    #[cfg(feature = "recorded")]
    #[test]
    fn a_shortcut_is_written_in_the_layout_of_windows() {
        let windows = myelin_host::system::pretended::Pretended::default();
        assert_eq!(shortcut(0x03, 0x06, &windows), "Ctrl+Shift+C");
        assert_eq!(shortcut(0xF0, 0x46, &windows), "Ctrl+Shift+Right Alt+Win+Print Screen", "the right-hand ones");
        assert_eq!(shortcut(0, 0x4F, &windows), "Right arrow");
        assert_eq!(["name", "of", "both"].map(|_| name(0x34, &windows)), ["'"; 3]);
        assert_eq!(
            (name(0x0C, &windows), name(0x64, &windows), name(0xA5, &windows)),
            ("I".into(), "\\".into(), "0xA5".into())
        );
        windows.turkish_keyboard(true);
        // The two keys with a dot and without: each has its own capital.
        assert_eq!((name(0x0C, &windows), name(0x34, &windows)), ("I".into(), "\u{130}".into()));
        assert_eq!(name(0x33, &windows), "\u{15E}");
        assert_eq!((name(0x2C, &windows), name(0x55, &windows)), ("Space".into(), "Num *".into()), "named, not typed");
    }
}
