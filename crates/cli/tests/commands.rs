//! Every command as a person runs it: a process of its own, with a folder of its own for `APPDATA`, on the recorded
//! mouse. Without that feature there is nothing here to run, as the commands would reach a real mouse.
#![cfg(feature = "recorded")]

use std::fs::{self, OpenOptions};
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use serde_json::Value;

/// A folder that goes with the test, and says so when it cannot.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("myelin-cli-{}-{n}", std::process::id()));
        fs::create_dir(&folder).expect("a new folder");
        Self(folder)
    }

    fn backups(&self) -> PathBuf {
        self.0.join("Myelin Mouse").join("backups").join("RECORDED0001")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let removed = fs::remove_dir_all(&self.0);
        if !std::thread::panicking() {
            removed.expect("the test's folder can be removed");
        }
    }
}

fn myelin_mouse(appdata: &Path, mouse: &str, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_myelin-mouse"));
    command.args(args).env("APPDATA", appdata).env("MYELIN_RECORDED", mouse);
    command
}

fn run(appdata: &Scratch, mouse: &str, args: &[&str]) -> Output {
    myelin_mouse(&appdata.0, mouse, args).output().expect("the program runs")
}

fn said(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("text")
}

/// What a command that must succeed printed.
fn printed(output: &Output) -> String {
    assert!(output.status.success(), "{}", said(&output.stderr));
    said(&output.stdout)
}

fn json(output: &Output) -> Value {
    serde_json::from_str(&printed(output)).expect("JSON")
}

#[test]
fn read_prints_every_setting() {
    let folder = Scratch::new();
    let output = run(&folder, "", &["read"]);
    let values = json(&output);
    assert_eq!(values["power.sleep"]["value"], 300);
    assert_eq!(values["report_rate"]["value"], 1000);
    assert_eq!(values["sensitivity.stages"]["value"]["active"], 3);
    assert_eq!(values["identity"]["value"]["serial"], "RECORDED0001");
    assert!(said(&output.stderr).contains("receiver"), "it says over what");
    assert_eq!(fs::read_dir(&folder.0).expect("listed").count(), 0, "reading leaves nothing on the disk");
}

#[test]
fn over_bluetooth_it_names_what_only_the_receiver_reaches() {
    let output = run(&Scratch::new(), "bluetooth", &["read"]);
    let values = json(&output);
    assert_eq!(values["power.sleep"]["value"], 300);
    assert!(values.get("report_rate").is_none());
    let told = said(&output.stderr);
    assert!(told.contains("bluetooth") && told.contains("only through the receiver: report_rate"), "{told}");
}

#[test]
fn a_setting_that_cannot_be_read_is_an_error_among_the_others() {
    let output = run(&Scratch::new(), "refuse 07/83", &["read"]);
    assert!(!output.status.success());
    let values: Value = serde_json::from_slice(&output.stdout).expect("JSON all the same");
    assert!(values["power.sleep"]["error"].is_string());
    assert_eq!(values["report_rate"]["value"], 1000);
}

#[test]
fn settings_says_what_the_mouse_has() {
    let settings = json(&run(&Scratch::new(), "", &["settings"]));
    let settings = settings.as_array().expect("a list");
    assert!(settings.iter().any(|s| s.to_string().contains("power.sleep")), "{settings:?}");
}

#[test]
fn a_backup_goes_where_the_app_keeps_them_or_where_it_is_told() {
    let folder = Scratch::new();
    let path = PathBuf::from(printed(&run(&folder, "", &["backup"])).trim());
    assert_eq!(path.parent(), Some(folder.backups().as_path()));
    let backup: Value = serde_json::from_slice(&fs::read(&path).expect("there")).expect("JSON");
    assert!(backup.to_string().contains("power.sleep"));

    let own = folder.0.join("my backups");
    let output = run(&folder, "", &["backup", "--backups", &own.to_string_lossy()]);
    assert!(Path::new(printed(&output).trim()).starts_with(&own));
}

#[test]
fn restore_writes_what_differs_or_everything() {
    let folder = Scratch::new();
    let path = printed(&run(&folder, "", &["backup"])).trim().to_owned();
    // Ten minutes instead of five.
    let changed = "hold 07/83 0258";
    let restored = printed(&run(&folder, changed, &["restore", &path]));
    assert!(restored.contains("report_rate: unchanged, not written"), "{restored}");
    let sleep = restored.lines().find(|line| line.starts_with("power.sleep: ")).expect("told");
    assert!(sleep.contains("300") && sleep.contains("600"), "{sleep}");

    let all = printed(&run(&folder, changed, &["restore", &path, "--all"]));
    assert!(!all.contains("unchanged"), "{all}");

    let failed = run(&folder, "hold 07/83 0258; refuse 07/03", &["restore", &path]);
    assert!(!failed.status.success());
    assert!(said(&failed.stdout).contains("power.sleep: FAILED"));
}

/// The file is looked at before the mouse is, which may be asleep: "no such word" would end the program at that look.
#[test]
fn a_file_that_is_no_backup_is_named_and_a_path_in_pieces_explained() {
    let folder = Scratch::new();
    let broken = folder.0.join("broken.json");
    fs::write(&broken, "{ no backup").expect("written");
    let broken = broken.to_string_lossy().into_owned();
    for file in ["no such file.json", &broken] {
        let output = run(&folder, "no such word", &["restore", file]);
        assert!(output.status.code() == Some(1) && said(&output.stderr).starts_with(file), "{}", said(&output.stderr));
    }
    let output = run(&folder, "no such word", &["restore", r"C:\Myelin", r"Mouse\backup.json"]);
    let told = said(&output.stderr);
    assert!(told.starts_with("restore takes one file; a path with spaces needs quotation marks"), "{told}");
}

/// The way back that a trial on a mouse prints. The app's own folder is not even made by it.
#[test]
fn restore_with_a_folder_leaves_that_of_the_app_alone() {
    let folder = Scratch::new();
    let mouse = format!("kept in {}", folder.0.join("a mouse.txt").display());
    let own = folder.0.join("my backups").to_string_lossy().into_owned();
    let path = printed(&run(&folder, &mouse, &["backup", "--backups", &own])).trim().to_owned();
    printed(&run(&folder, &format!("{mouse}; hold 07/83 0258"), &["read"]));
    printed(&run(&folder, &mouse, &["restore", &path, "--backups", &own]));
    assert_eq!(json(&run(&folder, &mouse, &["read"]))["power.sleep"]["value"], 300, "the mouse is put back");
    assert!(!folder.0.join("Myelin Mouse").exists());
}

#[test]
fn one_run_finds_what_the_run_before_it_wrote() {
    let folder = Scratch::new();
    let mouse = format!("kept in {}", folder.0.join("a mouse.txt").display());
    let sleep = || json(&run(&folder, &mouse, &["read"]))["power.sleep"]["value"].clone();
    let path = printed(&run(&folder, &mouse, &["backup"])).trim().to_owned();
    assert_eq!(sleep(), 300);
    printed(&run(&folder, &format!("{mouse}; hold 07/83 0258"), &["read"]));
    assert_eq!(sleep(), 600);
    printed(&run(&folder, &mouse, &["restore", &path]));
    assert_eq!(sleep(), 300, "written by the command itself");

    fs::write(folder.0.join("a mouse.txt"), "no mouse").expect("written");
    let refused = run(&folder, &mouse, &["read"]);
    assert!(!refused.status.success() && refused.stdout.is_empty());
    assert!(said(&refused.stderr).contains("not understood: no mouse"), "{}", said(&refused.stderr));
}

#[test]
fn log_prints_the_exchanges_and_so_does_the_flag() {
    let folder = Scratch::new();
    let log = json(&run(&folder, "", &["log"]));
    assert!(!log.as_array().expect("a list").is_empty(), "at least the first exchange");
    let both = printed(&run(&folder, "", &["read", "--log"]));
    let documents: Vec<Value> =
        serde_json::Deserializer::from_str(&both).into_iter().collect::<Result<_, _>>().expect("two documents");
    assert!(documents.len() == 2 && documents[1].as_array().is_some_and(|log| log.len() > 10));
}

#[test]
fn a_mouse_that_is_not_there_or_sleeps_is_said_at_once() {
    let started = Instant::now();
    for (mouse, code) in [("unplugged", "NoMouse"), ("asleep", "Asleep")] {
        let output = run(&Scratch::new(), mouse, &["read"]);
        assert!(!output.status.success() && output.stdout.is_empty());
        assert!(said(&output.stderr).contains(code), "{}", said(&output.stderr));
    }
    assert!(started.elapsed().as_secs() < 10);
}

#[test]
fn what_makes_no_sense_is_answered_before_the_mouse_is_looked_for() {
    // A variable that is not understood would end the program at the first look.
    for args in [&[][..], &["write"], &["restore"], &["read", "twice"], &["backup", "--no-such-flag"]] {
        let output = run(&Scratch::new(), "no such word", args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(said(&output.stderr).starts_with("usage: myelin-mouse "), "{args:?}: {}", said(&output.stderr));
    }
}

/// An option whose word was forgotten once saved the backup into the app's own folder and said nothing.
#[test]
fn an_option_that_makes_no_sense_is_named_and_nothing_is_done() {
    let folder = Scratch::new();
    for (args, wrong) in [
        (&["backup", "--backups"][..], "--backups needs a word after it"),
        (&["restore", "a.json", "--backups", "--all"], "--backups needs a word after it"),
        (&["read", "--all"], "--all goes with restore"),
        (&["settings", "--backups", "here"], "--backups goes with backup and restore"),
    ] {
        let output = run(&folder, "no such word", args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        let told = said(&output.stderr);
        assert!(told.starts_with(wrong) && told.contains("usage: myelin-mouse "), "{args:?}: {told}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
    assert_eq!(fs::read_dir(&folder.0).expect("listed").count(), 0, "nothing was saved");
}

#[test]
fn help_names_every_command_and_option() {
    for word in ["help", "--help", "-h", "/?"] {
        let told = printed(&run(&Scratch::new(), "no such word", &[word]));
        for part in ["read ", "settings ", "backup ", "restore <file> [--all]", "log ", "--log ", "--backups <folder>"]
        {
            assert!(told.contains(&format!("\n  {part}")), "{word}: {part} in {told}");
        }
        assert!(told.contains(r"%APPDATA%\Myelin Mouse\backups"), "{told}");
        assert!(told.lines().all(|line| line.chars().count() <= 120), "{told}");
    }
}

#[test]
fn nothing_is_sent_while_synapse_runs() {
    let folder = Scratch::new();
    let path = printed(&run(&folder, "", &["backup"])).trim().to_owned();
    let mouse = format!("kept in {}", folder.0.join("a mouse.txt").display());
    printed(&run(&folder, &format!("{mouse}; hold 07/83 0258"), &["read"]));
    for args in [&["read"][..], &["log"], &["restore", &path]] {
        let output = run(&folder, &format!("{mouse}; synapse on"), args);
        assert!(!output.status.success() && output.stdout.is_empty(), "{args:?}");
        assert!(said(&output.stderr).starts_with("Razer Synapse is running"), "{}", said(&output.stderr));
    }
    assert_eq!(json(&run(&folder, &mouse, &["read"]))["power.sleep"]["value"], 600, "the mouse is as it was");
}

#[test]
fn a_mouse_windows_does_not_open_yet_is_waited_for() {
    let folder = Scratch::new();
    let mut child = myelin_mouse(&folder.0, "bluetooth; unopenable on", &["read"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("started");
    let mut told = BufReader::new(child.stderr.take().expect("a pipe"));
    let mut line = String::new();
    told.read_line(&mut line).expect("told");
    assert!(line.contains("up to 20 seconds"), "{line}");
    let name = myelin_host::steer::pipe_name(child.id());
    let mut pipe = BufReader::new(OpenOptions::new().read(true).write(true).open(name).expect("the pipe"));
    pipe.get_mut().write_all(b"unopenable off\n").expect("sent");
    let mut answer = String::new();
    pipe.read_line(&mut answer).expect("answered");
    assert_eq!(answer, "ok\n");
    let output = child.wait_with_output().expect("ended");
    assert_eq!(json(&output)["power.sleep"]["value"], 300);
}

#[cfg(feature = "dev-faults")]
#[test]
fn the_fault_switch_fails_the_next_write() {
    let folder = Scratch::new();
    let path = printed(&run(&folder, "", &["backup"])).trim().to_owned();
    for fault in ["unreachable", "refused"] {
        let output = run(&folder, "hold 07/83 0258", &["restore", &path, "--fail-next-write", fault]);
        assert!(!output.status.success() && said(&output.stdout).contains("power.sleep: FAILED"), "{fault}");
    }
    for wrong in [&["--fail-next-write", "somehow"][..], &["--fail-next-write"]] {
        let args = [&["restore", path.as_str()][..], wrong].concat();
        let output = run(&folder, "hold 07/83 0258", &args);
        assert!(!output.status.success() && output.stdout.is_empty(), "{wrong:?}: nothing is written");
        assert!(said(&output.stderr).starts_with("--fail-next-write "), "{}", said(&output.stderr));
    }
}
