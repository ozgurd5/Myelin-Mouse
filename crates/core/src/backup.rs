//! Session backups: every restorable setting of a mouse, saved as JSON before the first write of a session.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::mouse::Header;
use crate::value::{Identity, Value};

/// How many backups are kept per mouse.
pub const KEEP: usize = 20;
const FORMAT: u32 = 1;
/// What a backup's name ends with while it is being written.
const UNFINISHED: &str = ".json.tmp";
/// A backup being written is this old only when a crash left it: writing one takes milliseconds.
const LEFT_BEHIND: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backup {
    pub format: u32,
    pub mouse: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub serial: String,
    pub firmware: String,
    /// UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub taken_at: String,
    /// Setting id and value, in restore order.
    pub settings: Vec<(String, Value)>,
}

impl Backup {
    #[must_use]
    pub fn new(header: &Header, identity: Identity, settings: Vec<(String, Value)>) -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        Self {
            format: FORMAT,
            mouse: header.name.clone(),
            vendor_id: header.vendor_id,
            product_id: header.product_id,
            serial: identity.serial,
            firmware: identity.firmware,
            taken_at: utc(now),
            settings,
        }
    }
}

/// Saves a backup under `dir/<serial>/` and keeps only the newest [`KEEP`]; returns the file.
pub fn save(backup: &Backup, dir: &Path) -> io::Result<PathBuf> {
    let serial = if backup.serial.is_empty() { "unknown".to_owned() } else { safe(&backup.serial) };
    let folder = dir.join(serial);
    fs::create_dir_all(&folder)?;
    let name = format!("{}.json", backup.taken_at.replace(':', "-"));
    let path = unique(&folder, &name);
    let text = serde_json::to_string_pretty(backup).map_err(io::Error::other)?;
    remove_leftovers(&folder);
    write_whole(&path, &text)?;
    prune(&folder, &path);
    Ok(path)
}

/// Writes a new file beside its name and moves it there once it is on the disk, so a crash or a full disk never leaves
/// half a backup under a backup's name.
fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    let beside = path.with_extension("json.tmp");
    let written = fs::File::create(&beside)
        .and_then(|mut file| file.write_all(text.as_bytes()).and_then(|()| file.sync_all()))
        .and_then(|()| fs::rename(&beside, path));
    if written.is_err() {
        let _ = fs::remove_file(&beside);
    }
    written
}

pub fn load(path: &Path) -> io::Result<Backup> {
    let text = fs::read_to_string(path)?;
    serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Removes the halves of backups that a crash left in a mouse's folder. A young one may be another program's, being
/// written now.
fn remove_leftovers(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let ours = name
            .to_str()
            .and_then(|name| name.strip_suffix(UNFINISHED))
            .is_some_and(|stem| is_backup_name(&format!("{stem}.json")));
        let changed = entry.metadata().and_then(|m| m.modified()).ok();
        let age = changed.and_then(|at| SystemTime::now().duration_since(at).ok());
        if ours && age.is_some_and(|age| age > LEFT_BEHIND) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn unique(folder: &Path, name: &str) -> PathBuf {
    let mut path = folder.join(name);
    let mut n = 1;
    while path.exists() {
        path = folder.join(format!("{}-{n}.json", name.trim_end_matches(".json")));
        n += 1;
    }
    path
}

/// Deletes the oldest backups past [`KEEP`], never `saved`, the one just written. One that cannot be deleted (open in
/// another program) stays until the next time: the new backup is safe, which is what a write waits for.
fn prune(folder: &Path, saved: &Path) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    let mut old: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p != saved && p.file_name().and_then(|n| n.to_str()).is_some_and(is_backup_name))
        .collect();
    old.sort();
    let excess = (old.len() + 1).saturating_sub(KEEP);
    for path in old.into_iter().take(excess) {
        let _ = fs::remove_file(path);
    }
}

/// Whether a file is named as [`save`] names backups: `YYYY-MM-DDTHH-MM-SSZ.json`, or with `-n` before the extension.
/// A copy somebody keeps in the folder under another name is not Myelin Mouse's to delete.
fn is_backup_name(name: &str) -> bool {
    const SHAPE: &[u8] = b"0000-00-00T00-00-00Z";
    let Some(stem) = name.strip_suffix(".json") else { return false };
    let (Some(date), Some(rest)) = (stem.as_bytes().get(..SHAPE.len()), stem.as_bytes().get(SHAPE.len()..)) else {
        return false;
    };
    let shaped = date.iter().zip(SHAPE).all(|(c, s)| if *s == b'0' { c.is_ascii_digit() } else { c == s });
    let numbered = matches!(rest, [b'-', n @ ..] if !n.is_empty() && n.iter().all(u8::is_ascii_digit));
    shaped && (rest.is_empty() || numbered)
}

fn safe(text: &str) -> String {
    text.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

/// Seconds since 1970 as `YYYY-MM-DDTHH:MM:SSZ`.
#[must_use]
pub fn utc(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_dates_are_right() {
        assert_eq!(utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc(1_796_428_800 + 3_661), "2026-12-05T01:01:01Z");
    }

    #[test]
    fn only_names_myelin_gives_are_its_backups() {
        assert!(is_backup_name("2026-12-05T01-01-01Z.json"));
        assert!(is_backup_name("2026-12-05T01-01-01Z-12.json"));
        for other in ["2026-12-05T01-01-01Z copy.json", "2026-12-05T01-01-01Z-.json", "before.json", "é.json"] {
            assert!(!is_backup_name(other), "{other}");
        }
    }

    #[test]
    fn a_backup_that_cannot_be_written_whole_leaves_nothing_under_its_name() {
        let dir = std::env::temp_dir().join(format!("myelin-backup-whole-{}", std::process::id()));
        let path = dir.join("2026-12-05T01-01-01Z.json");
        // A folder stands where the text is written first, so the writing fails.
        fs::create_dir_all(dir.join("2026-12-05T01-01-01Z.json.tmp")).expect("folder");
        assert!(write_whole(&path, "{}").is_err());
        assert!(!path.exists());
        fs::remove_dir(dir.join("2026-12-05T01-01-01Z.json.tmp")).expect("removed");
        write_whole(&path, "{}").expect("nothing in the way");
        assert_eq!(fs::read_dir(&dir).expect("exists").count(), 1, "the file and nothing beside it");
        fs::remove_dir_all(&dir).expect("removed");
    }

    #[test]
    fn the_half_of_a_backup_that_a_crash_left_goes_with_the_next_one() {
        let dir = std::env::temp_dir().join(format!("myelin-backup-left-{}", std::process::id()));
        fs::create_dir(&dir).expect("a new folder");
        let old = SystemTime::now() - 2 * LEFT_BEHIND;
        for (name, age) in [
            ("2026-12-05T01-01-01Z.json.tmp", old),
            ("2026-12-05T01-01-02Z-1.json.tmp", SystemTime::now()),
            ("mine.json.tmp", old),
        ] {
            fs::File::create(dir.join(name)).expect("written").set_modified(age).expect("dated");
        }
        remove_leftovers(&dir);
        assert!(!dir.join("2026-12-05T01-01-01Z.json.tmp").exists());
        assert!(dir.join("2026-12-05T01-01-02Z-1.json.tmp").exists(), "perhaps being written now");
        assert!(dir.join("mine.json.tmp").exists(), "not Myelin's");
        fs::remove_dir_all(&dir).expect("removed");
    }

    #[test]
    fn only_the_newest_backups_are_kept() {
        let dir = std::env::temp_dir().join(format!("myelin-backup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let header = Header {
            name: "Test".into(),
            vendor_id: 1,
            product_id: 2,
            control_interface: 0,
            transaction_id: 0x1F,
            protocol: "razer-90".into(),
            connections: vec![],
            drawing: "x.svg".into(),
            bluetooth: None,
        };
        let identity = Identity { firmware: "1.0".into(), serial: "S/1".into(), mode: "normal".into() };
        let folder = dir.join("S_1");
        fs::create_dir_all(&folder).expect("folder");
        fs::write(folder.join("0000 my copy.json"), "{}").expect("a copy somebody keeps");
        for i in 0..KEEP + 3 {
            let mut backup = Backup::new(&header, identity.clone(), vec![("x".into(), Value::Number(i as u32))]);
            backup.taken_at = utc(i as u64);
            save(&backup, &dir).expect("saves");
        }
        assert!(folder.join("0000 my copy.json").exists(), "a file not named as a backup is left alone");
        let count = fs::read_dir(&folder).expect("exists").count();
        assert_eq!(count, KEEP + 1);
        // Saved with the clock set back: the oldest by name, yet the one just taken is never the one deleted.
        let mut early = Backup::new(&header, identity.clone(), vec![]);
        early.taken_at = utc(0);
        assert!(save(&early, &dir).expect("saves").exists());
        let newest = folder.join(format!("{}.json", utc((KEEP + 2) as u64).replace(':', "-")));
        assert_eq!(load(&newest).expect("loads").settings[0].1, Value::Number((KEEP + 2) as u32));
        let _ = fs::remove_dir_all(&dir);
    }
}
