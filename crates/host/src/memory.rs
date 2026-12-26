//! What Myelin Mouse remembers between runs about each mouse (ARCHITECTURE.md, section 8: `state.json`). The mouse holds
//! one lighting effect, so for each effect setting the app keeps the last one that lit the light (Overview's "Light
//! on"), and the colour and speed last used with each effect (the colour row of an effect chosen again). Kept per mouse
//! serial, so a second mouse of the same model is not confused with the first.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use myelin_core::value::{Effect, Rgb};
use serde::{Deserialize, Serialize};

use crate::files;

/// What Myelin Mouse knows of one lighting effect setting.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightMemory {
    /// The last effect the mouse held other than off: what "Light on" writes back.
    pub lit: Option<Effect>,
    /// The colour last used with each effect that has one, by the effect's name ("static", "breathing", "reactive").
    pub colours: BTreeMap<String, Rgb>,
    /// The reactive effect's speed last used.
    pub speed: Option<u8>,
}

impl LightMemory {
    /// Remembers an effect the mouse holds, just read or written. One Myelin Mouse does not know is not offered again.
    pub fn saw(&mut self, effect: &Effect) {
        match effect {
            Effect::Static { colour } => {
                self.colours.insert("static".into(), *colour);
            }
            Effect::Breathing { colour } => {
                self.colours.insert("breathing".into(), *colour);
            }
            Effect::Reactive { colour, speed } => {
                self.colours.insert("reactive".into(), *colour);
                self.speed = Some(*speed);
            }
            Effect::Spectrum | Effect::Wave => {}
            Effect::Off | Effect::Unknown { .. } => return,
        }
        self.lit = Some(effect.clone());
    }
}

/// The lighting memory of one mouse, by effect setting id (`lighting.wheel.effect`).
pub type Lighting = BTreeMap<String, LightMemory>;

#[derive(Debug, Default, Serialize, Deserialize)]
struct MouseState {
    #[serde(default)]
    lighting: Lighting,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StateFile {
    /// By mouse serial.
    #[serde(default)]
    mice: BTreeMap<String, MouseState>,
}

/// `state.json`, read once on start and written whenever what it holds changes.
pub struct Memory {
    path: PathBuf,
    file: StateFile,
    /// False when the file is there and could not be read: it is never written over.
    may_save: bool,
}

impl Memory {
    /// Reads the file. A missing file is an empty memory. One that makes no sense is set aside as `state.broken.json`,
    /// so nothing in it is lost; one that cannot be opened is left where it is, and not written over in this run.
    pub fn open(path: PathBuf) -> Self {
        let (file, may_save) = match files::read(&path) {
            Ok(None) => (StateFile::default(), true),
            Ok(Some(bytes)) => match serde_json::from_slice(&bytes) {
                Ok(file) => (file, true),
                Err(_) => {
                    let set_aside = fs::rename(&path, path.with_extension("broken.json")).is_ok();
                    (StateFile::default(), set_aside)
                }
            },
            Err(_) => (StateFile::default(), false),
        };
        Self { path, file, may_save }
    }

    fn save(&self) {
        if self.may_save {
            if let Ok(text) = serde_json::to_vec_pretty(&self.file) {
                let _ = files::write(&self.path, &text);
            }
        }
    }

    /// Everything remembered about the lighting of the mouse `serial`.
    pub fn lighting(&self, serial: &str) -> Lighting {
        self.file.mice.get(serial).map(|m| m.lighting.clone()).unwrap_or_default()
    }

    /// Remembers an effect `setting` of the mouse `serial` holds, and saves when that is news. Returns the mouse's
    /// lighting memory, and whether it changed; one that could not be saved is still remembered for this run.
    pub fn saw_effect(&mut self, serial: &str, setting: &str, effect: &Effect) -> (Lighting, bool) {
        let mouse = self.file.mice.entry(serial.to_owned()).or_default();
        let memory = mouse.lighting.entry(setting.to_owned()).or_default();
        let before = memory.clone();
        memory.saw(effect);
        let changed = *memory != before;
        let lighting = mouse.lighting.clone();
        if changed {
            self.save();
        }
        (lighting, changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt as _;

    const GREEN: Rgb = Rgb { r: 0x44, g: 0xD6, b: 0x2C };
    const RED: Rgb = Rgb { r: 0xFF, g: 0x3B, b: 0x30 };

    #[test]
    fn neither_off_nor_an_effect_myelin_does_not_know_is_what_light_on_writes() {
        let mut memory = LightMemory::default();
        memory.saw(&Effect::Breathing { colour: GREEN });
        memory.saw(&Effect::Off);
        memory.saw(&Effect::Unknown { raw: vec![4, 2, 40, 0, 0, 0, 0, 0, 0, 0] });
        assert_eq!(memory.lit, Some(Effect::Breathing { colour: GREEN }), "Light on writes breathing back");
    }

    #[test]
    fn each_effect_keeps_its_own_colour_and_reactive_its_speed() {
        let mut memory = LightMemory::default();
        memory.saw(&Effect::Static { colour: GREEN });
        memory.saw(&Effect::Reactive { colour: RED, speed: 2 });
        memory.saw(&Effect::Spectrum);
        assert_eq!(memory.colours.get("static"), Some(&GREEN));
        assert_eq!(memory.colours.get("reactive"), Some(&RED));
        assert_eq!(memory.colours.get("breathing"), None);
        assert_eq!(memory.speed, Some(2));
        assert_eq!(memory.lit, Some(Effect::Spectrum));
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("myelin-memory-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_memory_survives_a_restart_and_keeps_mice_apart() {
        let dir = scratch("restart");
        let path = dir.join("state.json");
        let mut memory = Memory::open(path.clone());
        assert!(memory.lighting("PM1").is_empty(), "a first start remembers nothing");
        assert!(memory.saw_effect("PM1", "lighting.wheel.effect", &Effect::Static { colour: RED }).1);
        assert!(!memory.saw_effect("PM1", "lighting.wheel.effect", &Effect::Static { colour: RED }).1, "no news");
        memory.saw_effect("PM2", "lighting.wheel.effect", &Effect::Wave);

        let again = Memory::open(path);
        let first = again.lighting("PM1");
        assert_eq!(first["lighting.wheel.effect"].lit, Some(Effect::Static { colour: RED }));
        assert_eq!(again.lighting("PM2")["lighting.wheel.effect"].lit, Some(Effect::Wave));
        fs::remove_dir_all(dir).expect("removed");
    }

    #[test]
    fn a_broken_file_is_set_aside_not_overwritten() {
        let dir = scratch("broken");
        fs::create_dir_all(&dir).expect("scratch folder");
        let path = dir.join("state.json");
        // Not JSON, and not even text: either way what was there is kept.
        for broken in [&b"{ not json"[..], &[0xFF, 0xFE, 0x00][..]] {
            fs::write(&path, broken).expect("writes");
            let memory = Memory::open(path.clone());
            assert!(memory.lighting("PM1").is_empty());
            assert_eq!(fs::read(dir.join("state.broken.json")).expect("kept"), broken);
            assert!(!path.exists());
        }
        fs::remove_dir_all(dir).expect("removed");
    }

    #[test]
    fn a_file_that_cannot_be_opened_is_neither_moved_nor_written_over() {
        let dir = scratch("held");
        fs::create_dir_all(&dir).expect("scratch folder");
        let path = dir.join("state.json");
        fs::write(&path, r#"{ "mice": {} }"#).expect("writes");
        // Another program that shares the file with nobody, for longer than anybody waits.
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(&path).expect("held");
        let mut memory = Memory::open(path.clone());
        assert!(memory.saw_effect("PM1", "lighting.wheel.effect", &Effect::Wave).1, "remembered for this run");
        drop(held);
        memory.saw_effect("PM1", "lighting.wheel.effect", &Effect::Spectrum);
        assert_eq!(fs::read(&path).expect("still there"), br#"{ "mice": {} }"#);
        assert!(!dir.join("state.broken.json").exists(), "nothing is wrong with it");
        fs::remove_dir_all(dir).expect("removed");
    }

    #[test]
    fn a_file_held_for_a_moment_is_waited_for() {
        let dir = scratch("moment");
        let path = dir.join("state.json");
        Memory::open(path.clone()).saw_effect("PM1", "lighting.wheel.effect", &Effect::Wave);
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(&path).expect("held");
        let other = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            drop(held);
        });
        assert_eq!(Memory::open(path).lighting("PM1")["lighting.wheel.effect"].lit, Some(Effect::Wave));
        other.join().expect("ends");
        fs::remove_dir_all(dir).expect("removed");
    }
}
