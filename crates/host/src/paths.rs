//! Where the app keeps its files.

use std::path::{Path, PathBuf};

/// The app's folder in `%APPDATA%`.
const FOLDER: &str = "Myelin Mouse";

/// The files of one data folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub settings: PathBuf,
    pub state: PathBuf,
    /// The folder of the backups, one folder in it for each mouse.
    pub backups: PathBuf,
}

impl Paths {
    /// The files of the person at the computer; `None` when Windows does not say where they belong. The variable is
    /// asked and not the shell, so that a test can give the app a folder of its own.
    #[must_use]
    pub fn usual() -> Option<Self> {
        let appdata = std::env::var_os("APPDATA").filter(|folder| !folder.is_empty())?;
        Some(Self::in_folder(&Path::new(&appdata).join(FOLDER)))
    }

    /// The files in `folder`.
    #[must_use]
    pub fn in_folder(folder: &Path) -> Self {
        Self {
            settings: folder.join("settings.ini"),
            state: folder.join("state.json"),
            backups: folder.join("backups"),
        }
    }

    fn folder(&self) -> &Path {
        self.settings.parent().unwrap_or(Path::new(""))
    }

    /// A name for this data folder that Windows accepts for a mutex or a window: two programs with the same folder have
    /// the same one, and a test never meets the app of the person at the computer.
    #[must_use]
    pub fn instance_name(&self) -> String {
        let folder = std::path::absolute(self.folder()).unwrap_or_else(|_| self.folder().to_owned());
        // FNV-1a, which stays the same from build to build.
        let hash = folder
            .to_string_lossy()
            .to_lowercase()
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
        format!("Myelin.Mouse.{hash:016x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_data_folder_has_one_name_however_it_is_written() {
        let name = |folder: &str| Paths::in_folder(Path::new(folder)).instance_name();
        assert_eq!(name(r"C:\Data\Myelin Mouse"), name(r"c:\data\.\myelin mouse"));
        assert_ne!(name(r"C:\Data\Myelin Mouse"), name(r"C:\Data\Test"));
        assert!(!name(r"C:\Data\Myelin Mouse").contains('\\'), "a backslash means something in a mutex's name");
    }
}
