//! The settings and their file, on real files in a folder of the test's own.

mod common;

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead as _, BufReader, Write as _};
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use common::Scratch;
use myelin_host::settings::{Change, NotChanged, Place, Settings, Store};
use myelin_host::system::pretended::{Pretended, Refusal};
use myelin_host::system::run_command;
use myelin_host::tray_draw::Shows;

const PLACE: Place = Place { left: -20, top: 40, width: 980, height: 700, maximized: false };

fn file(folder: &Scratch) -> PathBuf {
    folder.path().join("settings.ini")
}

fn store(folder: &Scratch) -> Store {
    Store::open(file(folder))
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).expect("the file is there")
}

/// Opens a file as a program does that lets nobody else have it.
fn hold(path: &Path) -> File {
    OpenOptions::new().read(true).share_mode(0).open(path).expect("held")
}

#[test]
fn without_a_file_everything_in_the_background_is_off() {
    let folder = Scratch::new();
    let store = store(&folder);
    let expected = Settings {
        tray: false,
        low_battery: false,
        low_battery_at: 15,
        start_with_windows: false,
        icon_shows: Shows::Mouse,
        place: None,
    };
    assert_eq!(store.settings(), &expected);
    assert!(!file(&folder).exists(), "only a change makes the file");
}

#[test]
fn the_file_is_sorted_text_with_words_for_choices() {
    let folder = Scratch::new();
    let (mut store, system) = (store(&folder), Pretended::default());
    for change in [Change::Tray(true), Change::LowBattery(true), Change::LowBatteryAt(25)] {
        store.change(change, &system).expect("saved");
    }
    store.change(Change::IconShows(Shows::MouseBattery), &system).expect("saved");
    store.remember_place(PLACE);
    assert!(store.save_waiting());
    assert_eq!(
        text(&file(&folder)),
        "keep_in_tray = yes\r\nlast_maximized = no\r\nlast_place = -20 40 980 700\r\nlow_battery = yes\r\n\
         low_battery_at = 25\r\nstart_with_windows = no\r\ntray_icon = mouse-battery\r\n"
    );
    assert_eq!(Store::open(file(&folder)).settings(), store.settings(), "and read back the same");
}

#[test]
fn what_the_app_does_not_know_stays_in_the_file() {
    let folder = Scratch::new();
    let path = file(&folder);
    fs::write(&path, "\u{FEFF}# my remark\nfuture = 7\nkeep_in_tray=yes\nlow_battery_at = 20\n").expect("written");
    let mut store = store(&folder);
    assert!(store.settings().tray, "a mark at the start and other line ends do not matter");
    // Somebody edits the file while the app runs.
    fs::write(&path, "# my remark\nfuture = 8\nkeep_in_tray = yes\nlow_battery_at = 40\n").expect("written");
    store.change(Change::IconShows(Shows::Stage), &Pretended::default()).expect("saved");
    let now = text(&path);
    assert!(now.starts_with("# my remark\r\n") && now.contains("future = 8\r\n"), "{now}");
    assert!(now.contains("low_battery_at = 40\r\n"), "only what was changed is written: {now}");
    assert!(now.contains("tray_icon = stage\r\n"), "{now}");
}

#[test]
fn a_value_that_makes_no_sense_is_the_default() {
    let folder = Scratch::new();
    for (lines, what) in [
        ("low_battery_at = 5", "below the range"),
        ("low_battery_at = 51", "above it"),
        ("low_battery_at = x", "no number"),
        ("last_place = a b", "no place"),
        ("last_place = 1 2 3", "too few"),
        ("last_place = 1 2 3 4 5", "too many"),
        ("last_place = 1 2 0 700", "no width"),
        ("last_place = 1 2 99999999999 700", "beyond any number"),
        ("tray_icon = dog", "no such icon"),
        ("keep_in_tray = maybe", "no such word"),
        ("low_battery = yes\nstart_with_windows = yes", "they need the tray"),
        ("= 4\n===\n\n  ", "no names"),
    ] {
        fs::write(file(&folder), lines).expect("written");
        assert_eq!(store(&folder).settings(), &Settings::default(), "{what}");
    }
}

#[test]
fn a_file_that_cannot_be_read_whole_is_never_written_over() {
    let utf16: Vec<u8> = "keep_in_tray = yes\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut large = b"keep_in_tray = yes\r\n# ".to_vec();
    large.resize(1024 * 1024 + 1, b'x');
    for (bytes, what) in [
        (utf16, "UTF-16"),
        (b"keep_in_tray = yes\0".to_vec(), "a zero byte"),
        (vec![b'a', 0xFF, 0xFE], "no UTF-8"),
        (large, "larger than any settings"),
    ] {
        let folder = Scratch::new();
        fs::write(file(&folder), &bytes).expect("written");
        let mut store = store(&folder);
        assert_eq!(store.settings(), &Settings::default(), "{what}");
        let answer = store.change(Change::Tray(true), &Pretended::default());
        assert!(matches!(answer, Err(NotChanged::Disk(_))), "{what}: {answer:?}");
        assert!(!store.settings().tray, "{what}: not made");
        store.remember_place(PLACE);
        assert!(!store.save_waiting(), "{what}");
        assert_eq!(fs::read(file(&folder)).expect("there"), bytes, "{what}: untouched");
    }
}

#[test]
fn a_file_refused_at_the_start_is_read_before_it_is_changed() {
    let folder = Scratch::new();
    let path = file(&folder);
    fs::write(&path, "keep_in_tray = yes\r\nlow_battery = yes\r\nfuture = 7\r\n").expect("written");
    let held = hold(&path);
    let mut store = store(&folder);
    assert_eq!(store.settings(), &Settings::default());
    let system = Pretended::default();
    system.hold_run_entry(Some("what the unread settings may want"));
    assert_eq!(store.agree_with_windows(&system), Ok(()));
    assert!(system.asked().is_empty(), "nothing is concluded from settings that could not be read");
    store.remember_place(PLACE);
    assert!(!store.save_waiting(), "still held");
    drop(held);
    store.change(Change::LowBatteryAt(30), &system).expect("saved");
    let now = store.settings();
    assert!(now.tray && now.low_battery && now.low_battery_at == 30, "{now:?}");
    assert_eq!(now.place, Some(PLACE), "newer than the file");
    assert!(text(&path).contains("future = 7\r\n"));
}

#[test]
fn a_file_held_for_a_moment_is_waited_for() {
    let folder = Scratch::new();
    let path = file(&folder);
    fs::write(&path, "keep_in_tray = yes\r\n").expect("written");
    let for_a_moment = || {
        let held = hold(&path);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(held);
        })
    };
    let held = for_a_moment();
    let mut store = store(&folder);
    held.join().expect("let go");
    assert!(store.settings().tray, "read all the same");
    let held = for_a_moment();
    store.change(Change::LowBatteryAt(20), &Pretended::default()).expect("saved all the same");
    held.join().expect("let go");
    assert!(text(&path).contains("low_battery_at = 20"));
}

#[test]
fn a_change_the_disk_refuses_is_not_made_and_the_place_waits() {
    let folder = Scratch::new();
    let (path, system) = (file(&folder), Pretended::default());
    let mut store = store(&folder);
    store.change(Change::Tray(true), &system).expect("saved");
    let before = text(&path);
    let read_only = |on| {
        let mut permissions = fs::metadata(&path).expect("there").permissions();
        permissions.set_readonly(on);
        fs::set_permissions(&path, permissions).expect("set");
    };
    read_only(true);
    let known = store.settings().clone();
    for change in [
        Change::LowBattery(true),
        Change::LowBatteryAt(30),
        Change::IconShows(Shows::Number),
        Change::StartWithWindows(true),
        Change::Tray(false),
    ] {
        let answer = store.change(change, &system);
        assert!(matches!(answer, Err(NotChanged::Disk(_))), "{change:?}: {answer:?}");
        assert_eq!(store.settings(), &known, "{change:?}");
    }
    assert_eq!(system.asked().len(), 2, "written and taken back: {:?}", system.asked());
    assert_eq!(myelin_host::System::run_entry(&system), None, "Windows holds what the settings say");
    store.remember_place(PLACE);
    assert!(!store.save_waiting());
    assert_eq!(text(&path), before);
    assert_eq!(fs::read_dir(folder.path()).expect("there").count(), 1, "nothing is left beside it");
    read_only(false);
    assert!(store.save_waiting(), "saved the next time");
    assert!(text(&path).contains("last_place = -20 40 980 700"));
}

#[test]
fn what_needs_the_tray_goes_with_it() {
    let folder = Scratch::new();
    let (mut store, system) = (store(&folder), Pretended::default());
    for change in [Change::LowBattery(true), Change::StartWithWindows(true)] {
        assert_eq!(store.change(change, &system), Err(NotChanged::NeedsTray));
    }
    for at in [9, 51] {
        assert_eq!(store.change(Change::LowBatteryAt(at), &system), Err(NotChanged::OutOfRange));
    }
    assert!(!file(&folder).exists() && system.asked().is_empty());
    for change in [Change::Tray(true), Change::LowBattery(true), Change::StartWithWindows(true)] {
        store.change(change, &system).expect("saved");
    }
    let entry = format!("run entry {}", run_command().expect("this program has a path"));
    assert!(entry.ends_with(".exe\" --tray"), "{entry}");
    store.change(Change::Tray(false), &system).expect("saved");
    let now = store.settings();
    assert!(!now.tray && !now.low_battery && !now.start_with_windows);
    assert_eq!(system.asked(), [entry.as_str(), "run entry removed", "notifier forgotten"]);
}

#[test]
fn a_change_windows_refuses_is_not_made() {
    let folder = Scratch::new();
    let (mut store, system) = (store(&folder), Pretended::default());
    store.change(Change::Tray(true), &system).expect("saved");
    let before = text(&file(&folder));
    system.refuses(Refusal::RunEntry, true);
    let answer = store.change(Change::StartWithWindows(true), &system);
    assert!(matches!(answer, Err(NotChanged::Windows(_))), "{answer:?}");
    assert!(!store.settings().start_with_windows);
    assert_eq!(text(&file(&folder)), before);
}

#[test]
fn at_the_start_windows_is_made_to_hold_what_the_settings_say() {
    let folder = Scratch::new();
    fs::write(file(&folder), "keep_in_tray = yes\r\nstart_with_windows = yes\r\n").expect("written");
    let system = Pretended::default();
    system.hold_run_entry(Some("\"C:\\before it was moved.exe\" --tray"));
    store(&folder).agree_with_windows(&system).expect("written");
    assert_eq!(myelin_host::System::run_entry(&system), run_command());
    store(&folder).agree_with_windows(&system).expect("nothing to do");
    assert_eq!(system.asked().len(), 1, "one that is right is left alone");
    fs::remove_file(file(&folder)).expect("removed");
    store(&folder).agree_with_windows(&system).expect("removed");
    assert_eq!(myelin_host::System::run_entry(&system), None);
}

#[test]
fn a_place_counts_where_its_title_bar_can_be_seen() {
    let monitors = [[0, 0, 1920, 1080], [1920, 0, 1280, 1024]];
    let at = |left, top| Place { left, top, width: 900, height: 600, maximized: false }.visible_on(&monitors);
    assert!(at(100, 100) && at(-700, 100) && at(2500, 50) && at(1500, 1000));
    assert!(!at(-850, 100), "50 pixels are not enough to drag it by");
    assert!(!at(100, 1070), "the title bar is below the monitor");
    assert!(!at(100, -200), "above it");
    assert!(!at(3300, 100), "on a monitor that is gone");
    assert!(at(i32::MAX, 0) == at(i32::MIN, 0), "a mad number is only out of sight");
}

/// The process that `a_process_that_ends_while_it_saves…` starts and ends; by itself it does nothing.
#[test]
fn saves_without_end() {
    let Some(path) = std::env::var_os("MYELIN_TEST_SAVES") else { return };
    let (mut store, system) = (Store::open(path.into()), Pretended::default());
    let mut out = std::io::stdout();
    for n in 0.. {
        let _ = store.change(Change::LowBatteryAt(10 + n % 41), &system);
        if n == 3 {
            writeln!(out, "\nsaving").and_then(|()| out.flush()).expect("said");
        }
    }
}

#[test]
fn a_process_that_ends_while_it_saves_leaves_a_whole_file() {
    let folder = Scratch::new();
    let path = file(&folder);
    let filler: String = (0..2000).map(|n| format!("unknown_{n:04} = something to make the file longer\r\n")).collect();
    fs::write(&path, format!("keep_in_tray = yes\r\n{filler}")).expect("written");
    let lines = 2000 + 5;
    for round in 0..20u64 {
        let mut child = Command::new(std::env::current_exe().expect("this program"))
            .args(["--exact", "saves_without_end", "--nocapture"])
            .env("MYELIN_TEST_SAVES", &path)
            .stdout(Stdio::piped())
            .spawn()
            .expect("started");
        let mut said = BufReader::new(child.stdout.take().expect("a pipe")).lines();
        assert!(said.any(|line| line.is_ok_and(|line| line == "saving")), "it saves");
        std::thread::sleep(Duration::from_millis(round % 7));
        child.kill().expect("ended");
        child.wait().expect("gone");
        let now = text(&path);
        assert_eq!(now.lines().count(), lines, "round {round}");
        assert!(now.starts_with("keep_in_tray = yes\r\n") && now.ends_with("longer\r\n"), "round {round}");
        assert!(Store::open(path.clone()).settings().tray, "round {round}");
    }
}
