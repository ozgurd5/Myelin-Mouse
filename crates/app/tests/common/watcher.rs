//! Looks whether anything of a job shows on the desktop of whoever asks, or holds the clipboard there. Only the numbers
//! of processes are compared: no title, no text and nothing of another program is read.

use windows::core::BOOL;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM};
use windows::Win32::System::DataExchange::GetClipboardOwner;
use windows::Win32::System::JobObjects::{
    JobObjectBasicProcessIdList, QueryInformationJobObject, JOBOBJECT_BASIC_PROCESS_ID_LIST,
};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};

/// More than ever run at once in a job of tests.
const MOST: usize = 500;

/// The numbers of the processes in a job.
fn in_job(job: HANDLE) -> Vec<u32> {
    // Two counts, then the numbers.
    let mut room = vec![0usize; 1 + MOST];
    let size = (room.len() * size_of::<usize>()) as u32;
    // SAFETY: the room is as large as is said, and laid out for the numbers in it.
    let told = unsafe {
        QueryInformationJobObject(Some(job), JobObjectBasicProcessIdList, room.as_mut_ptr().cast(), size, None)
    };
    told.expect("the processes of the job");
    // SAFETY: Windows has filled the counts at its beginning.
    let counts = unsafe { &*room.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>() };
    let count = counts.NumberOfProcessIdsInList as usize;
    room[1..=count.min(MOST)].iter().map(|id| *id as u32).collect()
}

fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    // SAFETY: the number lives here.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

/// The processes that have a visible window on the desktop of this thread, each once.
fn with_windows() -> Vec<u32> {
    unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: the window is asked by its number; the other number is the address of the list below, which lives
        // until EnumWindows returns.
        unsafe {
            if IsWindowVisible(window).as_bool() {
                (*(found.0 as *mut Vec<u32>)).push(process_of(window));
            }
        }
        true.into()
    }
    let mut found = Vec::new();
    // SAFETY: as said in `each`.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut found as isize)) };
    found.sort_unstable();
    found.dedup();
    found
}

/// What of the job is here, where it must not be.
pub fn seen_here(job: HANDLE) -> Option<String> {
    let ours = in_job(job);
    if let Some(process) = with_windows().into_iter().find(|process| ours.contains(process)) {
        return Some(format!("process {process} shows a window"));
    }
    // SAFETY: nothing is passed. There is none when nobody owns it.
    let owner = unsafe { GetClipboardOwner() }.ok().map(process_of)?;
    ours.contains(&owner).then(|| format!("process {owner} has the clipboard"))
}
