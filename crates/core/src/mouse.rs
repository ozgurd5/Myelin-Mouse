//! Mouse descriptions: one TOML file per mouse in `devices/`, embedded by the build script (ARCHITECTURE.md,
//! section 2).

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/devices.rs"));
}

/// What `connections` may list.
const CONNECTIONS: [&str; 3] = ["cable", "receiver", "bluetooth"];

/// The `[mouse]` table: who the mouse is and how to reach it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    pub name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    /// The HID interface that carries feature reports.
    pub control_interface: i32,
    pub transaction_id: u8,
    /// The report format; only "razer-90" exists.
    pub protocol: String,
    /// How the mouse connects: "cable" or "receiver" for the USB channel, "bluetooth" for `[mouse.bluetooth]`.
    pub connections: Vec<String>,
    /// The drawing's file name in `devices/`.
    pub drawing: String,
    /// The mouse's Bluetooth channel, when it has one Myelin Mouse speaks (PROTOCOL.md, the Bluetooth channel).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bluetooth: Option<Bluetooth>,
}

/// The `[mouse.bluetooth]` table: how the mouse shows over Bluetooth and what its channel there reaches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bluetooth {
    pub vendor_id: u16,
    pub product_id: u16,
    /// The report format; only "razer-ble" exists (`crate::bluetooth`).
    pub protocol: String,
    /// The settings the channel reaches, every one verified there. The others are shown but reached only through the
    /// receiver.
    pub settings: Vec<String>,
}

/// A parsed mouse file: its header and its feature tables, not yet built into features.
#[derive(Debug, Clone)]
pub struct MouseFile {
    pub file: String,
    pub header: Header,
    pub tables: toml::Table,
}

impl MouseFile {
    pub fn parse(file: &str, text: &str) -> Result<Self> {
        let fail = |reason: String| Error::MouseFile { file: file.to_owned(), reason };
        let mut tables: toml::Table = text.parse().map_err(|e: toml::de::Error| fail(e.to_string()))?;
        let header = tables.remove("mouse").ok_or_else(|| fail("no [mouse] table".into()))?;
        let header: Header =
            header.try_into().map_err(|e: toml::de::Error| fail(format!("[mouse]: {}", e.message())))?;
        if header.protocol != "razer-90" {
            return Err(fail(format!("unknown protocol {:?}", header.protocol)));
        }
        if let Some(unknown) = header.connections.iter().find(|c| !CONNECTIONS.contains(&c.as_str())) {
            return Err(fail(format!("unknown connection {unknown:?}: use one of {CONNECTIONS:?}")));
        }
        if let Some(bluetooth) = &header.bluetooth {
            if bluetooth.protocol != "razer-ble" {
                return Err(fail(format!("unknown Bluetooth protocol {:?}", bluetooth.protocol)));
            }
        }
        Ok(Self { file: file.to_owned(), header, tables })
    }
}

/// Every mouse description in this build.
pub fn embedded() -> Result<Vec<MouseFile>> {
    embedded::FILES.iter().map(|(file, text)| MouseFile::parse(file, text)).collect()
}

/// A drawing in this build, by the file name a mouse file's `drawing` gives.
#[must_use]
pub fn drawing(file: &str) -> Option<&'static str> {
    embedded::DRAWINGS.iter().find(|(name, _)| *name == file).map(|(_, text)| *text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feature::{Name, Registry, SettingKind};
    use crate::features::sensitivity;

    #[test]
    fn every_mouse_file_parses_and_builds() {
        let files = embedded().expect("every embedded file parses");
        assert!(!files.is_empty(), "at least one mouse is described");
        let registry = Registry::standard();
        for file in &files {
            let features = registry.build(&file.file, &file.header, &file.tables).expect("every table is known");
            let mut ids: Vec<String> = features.iter().flat_map(|f| f.settings()).map(|s| s.id).collect();
            let count = ids.len();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), count, "{}: setting ids are unique", file.file);
        }
    }

    #[test]
    fn every_setting_has_a_name_that_no_other_has() {
        for file in embedded().expect("parses") {
            let features = Registry::standard().build(&file.file, &file.header, &file.tables).expect("builds");
            let mut names = std::collections::BTreeSet::new();
            // The DPI the mouse is set to goes by the name of the stages.
            for spec in features.iter().flat_map(|f| f.settings()).filter(|s| s.id != sensitivity::CURRENT) {
                let (file, Name { first, inside }) = (&file.file, spec.name);
                assert!(first.starts_with(char::is_uppercase), "{file}: {} is called {first:?}", spec.id);
                assert!(!inside.is_empty() && !inside.ends_with('.'), "{file}: {} is called {inside:?}", spec.id);
                if let SettingKind::Action { control, .. } = spec.kind {
                    let place = control.place.unwrap_or("A sentence.".into());
                    assert!(place.starts_with(char::is_uppercase) && place.ends_with('.'), "{file}: {place:?}");
                }
                assert!(names.insert(first.clone()), "{file}: two are called {first:?}");
            }
        }
    }

    #[test]
    fn every_control_has_a_number_of_its_own_and_a_wheel_goes_up_or_down() {
        for file in embedded().expect("parses") {
            let features = Registry::standard().build(&file.file, &file.header, &file.tables).expect("builds");
            let mut codes = std::collections::BTreeMap::new();
            for spec in features.iter().flat_map(|f| f.settings()) {
                let SettingKind::Action { control, .. } = spec.kind else { continue };
                let (file, id, code) = (&file.file, control.id, control.code);
                if let Some(wheel) = control.wheel {
                    let known = ["up", "down"].contains(&wheel.as_str());
                    assert!(known, "{file}: {id} has wheel = {wheel:?}, which is neither \"up\" nor \"down\"");
                }
                if let Some(other) = codes.insert(code, id.clone()) {
                    panic!(
                        "{file}: {other} and {id} both have code = {code:#04X}; each control has a number of its own"
                    );
                }
            }
        }
    }

    #[test]
    fn a_part_without_a_name_is_refused_and_named() {
        let mut files = embedded().expect("parses").into_iter();
        let shipped = files.find(|f| f.header.product_id == 0x00B9).expect("the verified mouse has a file");
        let without = |table: &str, list: &str, key: &str| {
            let mut tables = shipped.tables.clone();
            let part = tables.get_mut(table).and_then(|t| t.get_mut(list)).and_then(|l| l.get_mut(0)).expect("a part");
            part.as_table_mut().expect("a table").remove(key).expect("it is there");
            Registry::standard().build("mine.toml", &shipped.header, &tables).err().expect("refused").to_string()
        };
        assert_eq!(without("buttons", "controls", "name"), "mine.toml: [buttons]: left: missing field `name`");
        assert_eq!(without("buttons", "controls", "inside"), "mine.toml: [buttons]: left: missing field `inside`");
        assert_eq!(without("lighting", "zones", "name"), "mine.toml: [lighting]: wheel: missing field `name`");
        assert_eq!(without("lighting", "zones", "inside"), "mine.toml: [lighting]: wheel: missing field `inside`");
        assert_eq!(without("buttons", "controls", "id"), "mine.toml: [buttons]: one without an id: missing field `id`");
    }

    #[test]
    fn every_drawing_has_an_element_for_every_control() {
        for file in embedded().expect("parses") {
            let drawing_name = &file.header.drawing;
            let svg = drawing(drawing_name).unwrap_or_else(|| panic!("{}: no {drawing_name} in devices/", file.file));
            let controls = file.tables.get("buttons").and_then(|b| b.get("controls")).and_then(|c| c.as_array());
            for control in controls.into_iter().flatten() {
                let id = control.get("id").and_then(toml::Value::as_str).expect("a control has an id");
                let element = format!("id=\"{id}\"");
                assert_eq!(svg.matches(&element).count(), 1, "{drawing_name}: one element with {element}");
                let at = svg.find(&element).unwrap_or_default();
                let tag = &svg[at..at + svg[at..].find('>').unwrap_or_default()];
                for attribute in ["data-anchor-x", "data-anchor-y", "data-label-y", "data-side"] {
                    assert!(tag.contains(attribute), "{drawing_name}: {id} has no {attribute}");
                }
            }
        }
    }

    #[test]
    fn a_connection_nobody_knows_is_refused() {
        let text = "[mouse]\nname = \"X\"\nvendor_id = 1\nproduct_id = 2\ncontrol_interface = 0\ntransaction_id = 31\n\
                    protocol = \"razer-90\"\nconnections = [\"carrier pigeon\"]\ndrawing = \"x.svg\"\n";
        let error = MouseFile::parse("x.toml", text).expect_err("no such connection").to_string();
        assert!(error.contains("x.toml") && error.contains("carrier pigeon"), "{error}");
        assert!(MouseFile::parse("x.toml", &text.replace("carrier pigeon", "cable")).is_ok());
    }

    #[test]
    fn no_two_files_describe_the_same_mouse() {
        let files = embedded().expect("parses");
        let mut keys: Vec<(u16, u16)> = files.iter().map(|f| (f.header.vendor_id, f.header.product_id)).collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count, "two files in devices/ have the same vendor_id and product_id");
    }

    #[test]
    fn an_unknown_table_names_the_file() {
        let text = "[mouse]\nname = \"x\"\nvendor_id = 1\nproduct_id = 2\ncontrol_interface = 0\ntransaction_id = 31\n\
                    protocol = \"razer-90\"\nconnections = []\ndrawing = \"x.svg\"\n[teleport]\n";
        let file = MouseFile::parse("x.toml", text).expect("the header is fine");
        let error = Registry::standard().build(&file.file, &file.header, &file.tables).err().expect("unknown table");
        assert!(error.to_string().contains("x.toml") && error.to_string().contains("teleport"), "{error}");
    }
}
