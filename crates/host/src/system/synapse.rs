//! Whether Razer Synapse is running (ARCHITECTURE.md, section 9). Myelin Mouse never closes, blocks or changes it; while
//! it runs, nothing is sent to the mouse, because both programs use the same channel and their exchanges interleave.

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

/// The process names of Synapse. `RazerAppEngine.exe` is Synapse 4; Myelin Mouse saw Synapse 4 start and stop by this
/// list (fact 12 of ARCHITECTURE.md). The others are the names earlier Synapse versions are known by, not yet seen.
const NAMES: &[&str] = &["RazerAppEngine.exe", "Razer Synapse 3.exe", "Razer Synapse.exe"];

/// Takes the process list (about a millisecond) and looks for Synapse. If the list cannot be taken, Synapse is
/// reported as not running: the mouse's own answers still reveal interleaving, as replies to other commands.
pub fn running() -> bool {
    process_names().iter().any(|name| NAMES.iter().any(|known| known.eq_ignore_ascii_case(name)))
}

fn process_names() -> Vec<String> {
    let mut names = Vec::new();
    // SAFETY: a Toolhelp snapshot is a plain handle, closed below on every path; the entry is a plain struct whose
    // size field is set before the first call, as the API requires.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return names;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or(u32::MAX);
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            names.push(String::from_utf16_lossy(&entry.szExeFile[..len]));
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    names
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_process_list_can_be_taken_and_includes_this_test() {
        let names = super::process_names();
        let me = std::env::current_exe().expect("a test has an executable");
        let me = me.file_name().expect("it has a name").to_string_lossy().to_string();
        assert!(names.iter().any(|n| n.eq_ignore_ascii_case(&me)), "{me} not among {} processes", names.len());
    }
}
