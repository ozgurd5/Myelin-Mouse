//! Nothing of the tests, and nothing of the program, reaches what belongs to the person at the computer.

mod common;

use std::fs;
use std::os::windows::io::AsRawHandle as _;
use std::path::Path;

use common::{hidden, is_visible, marks, new_job, start, until, watcher, windows_of, Home};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::AssignProcessToJobObject;

/// What moves the pointer or presses keys for the whole computer, or keeps the person from doing it.
const NEVER: [&str; 8] = [
    "SendInput",
    "SetCursorPos",
    "SetPhysicalCursorPos",
    "mouse_event",
    "keybd_event",
    "BlockInput",
    "InjectTouchInput",
    "InjectSyntheticPointerInput",
];

/// Windows is asked for a function by its name, which then stands in the file with a zero behind it.
fn asks_for(program: &[u8], function: &str) -> bool {
    marks::holds(program, format!("{function}\0").as_bytes())
}

#[test]
fn the_program_cannot_touch_pointer_or_keyboard() {
    let program = fs::read(common::program()).expect("the program");
    assert!(asks_for(&program, "PostMessageW"), "names of functions are found this way");
    let found: Vec<&str> = NEVER.into_iter().filter(|function| asks_for(&program, function)).collect();
    assert!(found.is_empty(), "the program asks Windows for {found:?}");
}

#[test]
fn a_program_that_could_reach_the_real_mouse_is_not_started() {
    let home = Home::new();
    let other = home.path().join("MyelinMouse.exe");
    // The mark in half, so that it does not stand in this file whole.
    fs::write(&other, b"MZ ... MYELIN-RECORDED ... MOUSE ... MYELIN-DEV-FAULTS").expect("a file");
    let why = marks::recorded(&other).expect_err("it has no recorded mouse");
    assert!(why.contains("was built without the feature `recorded`"), "{why}");
    assert!(marks::recorded(Path::new("nowhere.exe")).is_err(), "one that cannot be read neither");

    // What was looked at stays as it is.
    fs::write(&other, b"MZ ... MYELIN-RECORDED-MOUSE ...").expect("a file");
    let held = marks::recorded(&other).expect("it has one");
    assert!(fs::write(&other, b"another").is_err() && fs::remove_file(&other).is_err(), "nobody can put another there");
    drop(held);
}

/// The desktop here is in the place of the person's: what is noticed here would be noticed there.
#[test]
fn a_window_of_the_tests_where_it_must_not_be_is_noticed() {
    hidden();
    let home = Home::new();
    let job = new_job();
    let mut process = start(&home, &["--quiet"]);
    // SAFETY: both handles are open.
    unsafe { AssignProcessToJobObject(job, HANDLE(process.as_raw_handle())) }.expect("it is in the job");
    until("its window", || windows_of(process.id(), "MyelinMouse").into_iter().find(|&w| is_visible(w)));
    assert_eq!(watcher::seen_here(job), Some(format!("process {} shows a window", process.id())));
    assert_eq!(watcher::seen_here(new_job()), None, "that of others is none of its business");
    process.kill().expect("ended");
    process.wait().expect("ended");
    assert_eq!(watcher::seen_here(job), None);
}
