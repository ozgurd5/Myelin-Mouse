//! Reading and writing the app's own small files. A file is whole at every moment: it is written beside the old one and
//! moved over it. Another program that has it open, such as a virus scanner or a backup, is out of the way again in a
//! moment, so it is waited for a little.

use std::fs;
use std::io::{self, Write as _};
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};

/// How long one reading or writing waits for another program, all in all.
const PATIENCE: Duration = Duration::from_millis(300);
const PAUSE: Duration = Duration::from_millis(10);
/// A file being written is this old only when nobody writes it any more: writing one takes milliseconds.
const LEFT_BEHIND: Duration = Duration::from_secs(3600);

/// Windows' codes for "in the way for the moment": access denied, a sharing violation, a lock violation.
const PASSES: [i32; 3] = [5, 32, 33];

/// Runs `attempt` until it succeeds, fails for a reason that stays, or `until` is over. A read-only file stays
/// read-only.
fn patiently<T>(path: &Path, until: Instant, mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    loop {
        match attempt() {
            Err(error)
                if error.raw_os_error().is_some_and(|code| PASSES.contains(&code))
                    && Instant::now() < until
                    && !fs::metadata(path).is_ok_and(|m| m.permissions().readonly()) =>
            {
                sleep(PAUSE);
            }
            done => return done,
        }
    }
}

/// The whole file, or `None` when there is none.
pub fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match patiently(path, Instant::now() + PATIENCE, || fs::read(path)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Writes the whole file, making its folder when there is none.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut beside = path.as_os_str().to_owned();
    beside.push(format!(".{}", std::process::id()));
    let beside = Path::new(&beside);
    let written = fs::File::create(beside)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| patiently(path, Instant::now() + PATIENCE, || fs::rename(beside, path)));
    if written.is_err() {
        let _ = fs::remove_file(beside);
    }
    remove_leftovers(path);
    written
}

/// Removes what a crash left beside `path`: only names of exactly the form [`write`] gives, and only old ones, as
/// another process may be writing a young one now.
fn remove_leftovers(path: &Path) {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else { return };
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let ours = entry
            .file_name()
            .to_str()
            .and_then(|other| other.strip_prefix(name)?.strip_prefix('.'))
            .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
        let old = || {
            let changed = entry.metadata().and_then(|m| m.modified()).ok();
            changed.and_then(|at| SystemTime::now().duration_since(at).ok()).is_some_and(|age| age > LEFT_BEHIND)
        };
        if ours && old() {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_crash_left_beside_a_file_goes_with_the_next_writing() {
        let folder = std::env::temp_dir().join(format!("myelin-files-{}", std::process::id()));
        fs::create_dir(&folder).expect("a new folder");
        let old = SystemTime::now() - 2 * LEFT_BEHIND;
        for (name, age) in [
            ("settings.ini.41", old),
            ("settings.ini.42", SystemTime::now()),
            ("settings.ini.old", old),
            ("other.ini.43", old),
        ] {
            let file = fs::File::create(folder.join(name)).expect("written");
            file.set_modified(age).expect("dated");
        }
        write(&folder.join("settings.ini"), b"tray = yes").expect("written");
        let mut left: Vec<_> =
            fs::read_dir(&folder).expect("there").flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
        left.sort();
        assert_eq!(left, ["other.ini.43", "settings.ini", "settings.ini.42", "settings.ini.old"]);
        fs::remove_dir_all(&folder).expect("removed");
    }
}
