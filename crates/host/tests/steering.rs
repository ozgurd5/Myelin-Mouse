//! Steering the recorded mouse with words, inside the process and through the pipe as a test outside it does.

mod common;

use std::fs::OpenOptions;
use std::io::{BufRead as _, BufReader, Write as _};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use common::{quick, Scratch};
use myelin_core::features::{power, sensitivity};
use myelin_core::{Error, Registry, Session, Value};
#[cfg(feature = "dev-faults")]
use myelin_host::contract::{WriteEvent, WritePhase};
use myelin_host::steer::{self, Steer};
use myelin_host::{start, Connection, Event, Paths, System as _};

const OK: &str = "ok";
const BUSY: u8 = 0x01;
const TEN_MINUTES: Value = Value::Number(600);

/// Held by every test that starts a worker: the word `fail` goes to the worker of the process that was started last, and
/// a program has only one.
fn only_worker() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

#[test]
fn every_word_does_what_it_says() {
    let steer = Steer::default();
    for line in [
        "receiver",
        "bluetooth",
        "bluetooth beside receiver",
        "both",
        "unplugged",
        "asleep",
        "asleep after 3",
        "awake",
        "awake lost buttons",
        "awake lost low_power",
        "unopenable on",
        "unopenable off",
        "busy reads 2",
        "busy writes 1 kept",
        "busy writes 1 dropped",
        "drop 04/05 4",
        "busy after write 100 150 kept",
        "busy after write 100 150 dropped",
        "takes 20",
        "takes 0",
        "reopens after 10000",
        "let go",
        "refuse 05/84",
        "accept 05/84",
        "refuse run",
        "accept run",
        "refuse precision",
        "accept precision",
        "wrong 07/83 0258",
        "battery 255 105",
        "battery read earlier 118000",
        "stop at write",
        "go",
        "synapse on",
        "contrast on",
        "light apps off",
        "light taskbar on",
        "drivers RzDev_00b9 RzCommon",
        "keyboard us",
        "keyboard turkish",
        "clocks 180",
        "run entry \"C:\\a b.exe\" --tray",
        "hold 07/83 02 58",
        "hold 02/8C:04 01 01 02 00 00 00 00",
        "precision on",
    ] {
        assert_eq!(steer.does(line), OK, "{line}");
    }
    assert_eq!(steer.does("holds 07/83"), "0258");
    assert_eq!(steer.does("holds 02/8c:04"), "01010200000000");
    assert_eq!(steer.does("looks"), "0");
    assert_eq!(steer.does("exchanges"), "[]");
    let windows = &steer.windows;
    assert!(windows.synapse_runs() && windows.pointer_precision() && windows.high_contrast().is_some());
    assert!(!windows.apps_use_light_theme() && windows.taskbar_is_light());
    assert_eq!(windows.razer_drivers(), ["RzDev_00b9", "RzCommon"]);
    assert_eq!(windows.run_entry().as_deref(), Some("\"C:\\a b.exe\" --tray"));
    // The key right of L, and the one of I: what the mouse is given stays the same key.
    assert_eq!([0x27, 0x17, 0x28, 0x39].map(|scan| windows.letter_at(scan)), [Some('Ş'), Some('I'), Some('İ'), None]);
    assert_eq!(windows.local_time(1_767_268_800_000), (15, 0, 0), "12:00 UTC");
    steer.windows.turkish_keyboard(false);
    steer.windows.minutes_ahead(-210);
    assert_eq!((windows.letter_at(0x27), windows.local_time(1_767_268_861_000)), (Some(';'), (8, 31, 1)));
    windows.set_pointer_precision(false).expect("not refused");
    windows.notify("Low battery", "41%");
    assert_eq!(steer.does("asked"), r#"["precision off","notify Low battery | 41%"]"#);
}

#[test]
fn a_word_that_is_not_understood_does_nothing_and_says_so() {
    let steer = Steer::default();
    for line in [
        "",
        "sleep",
        "asleep after",
        "busy reads many",
        "busy writes 2",
        "drop 04/05",
        "drop 04/05 all",
        "busy after write 100 150",
        "takes",
        "takes long",
        "reopens after",
        "hold 07/83",
        "hold 07/83 0",
        "hold 07/83 xy",
        "hold 07/83 ü",
        "hold 0F/99 00",
        "hold 02/8C:77 00",
        "battery",
        "battery 256",
        "battery read earlier",
        "battery read earlier soon",
        "synapse maybe",
        "keyboard french",
        "clocks late",
        "refuse nothing",
    ] {
        assert!(steer.does(line).starts_with("error"), "{line}: {}", steer.does(line));
    }
}

/// Does this with a worker on the steered mouse, as a program does.
fn with_worker(
    steer: &Steer,
    folder: &Scratch,
    act: impl FnOnce(&myelin_host::Worker, &std::sync::mpsc::Receiver<Event>),
) {
    let paths = Paths::in_folder(folder.path());
    let (worker, events) = start(&paths, steer.mouse.connect(), steer.windows.clone(), quick(), Box::new(|| ()));
    while worker.snapshot().connection != Connection::Ready {
        events.recv_timeout(Duration::from_secs(20)).expect("everything is read");
    }
    act(&worker, &events);
    assert!(worker.finish(Duration::from_secs(20)));
}

#[test]
fn a_reading_of_the_battery_can_count_as_an_earlier_one() {
    let _only = only_worker();
    let folder = Scratch::new();
    let steer = Steer::default();
    assert_eq!(steer.does("battery read earlier 118000"), OK);
    let now = || u64::try_from(std::time::UNIX_EPOCH.elapsed().expect("after 1970").as_millis()).expect("it fits");
    let before = now();
    with_worker(&steer, &folder, |worker, _| {
        let read = worker.snapshot().battery.expect("it is read").at_ms;
        assert!((before..=now()).contains(&(read + 118_000)), "{read} is not 118 s before {before}");
    });
}

fn session_on(steer: &Steer) -> myelin_core::Result<Session> {
    steer.mouse.connect().connect(&Registry::standard())
}

/// One that has made its backup, so that a write is a read, the write and its read-back.
fn ready_session(steer: &Steer, folder: &Scratch) -> Session {
    let mut session = session_on(steer).expect("the mouse");
    session.set_backup_dir(folder.path());
    session.backup().expect("saved");
    steer.mouse.forget();
    session
}

/// A test that asks for the times of a real mouse has to get them.
#[test]
fn it_takes_its_time_as_a_real_one_does() {
    let folder = Scratch::new();
    // Over Bluetooth a write of the stages reads them itself first.
    for (over, exchanges) in [("receiver", 3), ("bluetooth", 4)] {
        let steer = Steer::default();
        assert_eq!(steer.does(over), OK);
        let mut session = ready_session(&steer, &folder);
        let stages = session.read(sensitivity::STAGES).expect("read");
        assert_eq!(steer.does("takes 30"), OK);
        let begun = Instant::now();
        session.write(sensitivity::STAGES, &stages).expect("written");
        let took = begun.elapsed();
        assert!(took >= Duration::from_millis(30) * exchanges, "{over}: {took:?}");
    }
}

#[test]
fn it_is_busy_for_a_while_after_a_write() {
    let folder = Scratch::new();
    for kept in [true, false] {
        let steer = Steer::default();
        let mut session = ready_session(&steer, &folder);
        // The next write comes after two reads that are not busy yet.
        assert_eq!(steer.does("takes 20"), OK);
        let words = if kept { "kept" } else { "dropped" };
        assert_eq!(steer.does(&format!("busy after write 55 100 {words}")), OK);
        // On a computer that has much to do one of them may come late, and is what waits then.
        let sent = (1..=20).find_map(|round| {
            steer.mouse.forget();
            let seconds = 300 + round * 30;
            session.write(power::SLEEP, &Value::Number(seconds)).expect("written, busy or not");
            assert_eq!(steer.does("holds 07/83"), format!("{seconds:04X}"));
            let writes = steer.mouse.writes();
            (writes[0].status == BUSY).then_some(writes.len())
        });
        let sent = sent.expect("no write was answered busy");
        assert_eq!(sent == 1, kept, "{words}: sent {sent} times");
        assert!(steer.mouse.seen().iter().any(|seen| seen.command.is_read() && seen.status == BUSY), "{words}");
    }
}

#[test]
fn windows_opens_it_over_bluetooth_only_some_time_after_another_program() {
    let steer = Steer::default();
    for line in ["bluetooth", "reopens after 300", "let go"] {
        assert_eq!(steer.does(line), OK);
    }
    assert!(matches!(session_on(&steer), Err(Error::OpenFailed(_))));
    std::thread::sleep(Duration::from_millis(300));
    assert!(session_on(&steer).is_ok());
    // A receiver that is still in answers for the mouse that it does not: it is found all the same, and why it is not is
    // told by Windows.
    assert_eq!(steer.does("bluetooth beside receiver"), OK);
    assert_eq!(session_on(&steer).expect("found").connection(), "bluetooth");
    assert_eq!(steer.does("let go"), OK);
    assert!(matches!(session_on(&steer), Err(Error::OpenFailed(_))));
    // The receiver is open to everybody at once.
    for line in ["receiver", "let go"] {
        assert_eq!(steer.does(line), OK);
    }
    assert!(session_on(&steer).is_ok());
}

#[test]
fn what_one_program_wrote_is_there_for_the_next() {
    let _only = only_worker();
    let folder = Scratch::new();
    let file = folder.path().join("a mouse  kept.txt");
    let kept = format!("kept in {}", file.display());
    let first = Steer::default();
    assert_eq!(first.does(&kept), OK);
    assert!(file.exists(), "a file that cannot be written shows at once");
    with_worker(&first, &folder, |worker, events| {
        worker.set(power::SLEEP, TEN_MINUTES);
        let stored = |event: Event| {
            let Event::Write(write) = event else { return false };
            matches!(write.phase, myelin_host::contract::WritePhase::Confirmed { .. })
        };
        while !stored(events.recv_timeout(Duration::from_secs(20)).expect("the write ends")) {}
        let text = std::fs::read_to_string(&file).expect("kept");
        assert!(text.lines().any(|line| line == "07/83 0258"), "it is there before the answer: {text}");
    });
    // Two stages only, another job for a thumb button, a light; and what a sleep lost.
    for line in ["hold 04/86 02 02 01 01 90 01 90 00 00 02 03 20 03 20 00 00", "hold 02/8C:04 01 01 02 00 00 00 00"] {
        assert_eq!(first.does(line), OK);
    }
    assert_eq!((first.does("hold 0F/84 07"), first.does("awake lost low_power")), (OK.into(), OK.into()));
    assert_eq!((first.does("asleep"), first.does("unplugged")), (OK.into(), OK.into()));

    let next = Steer::default();
    assert_eq!(next.does("holds 07/83"), "012C", "as shipped, until it is told");
    assert_eq!(next.does(&kept), OK);
    for cell in ["07/83", "04/86", "02/8C:04", "0F/84", "07/81", "00/82", "0F/82", "04/85"] {
        assert_eq!(next.does(&format!("holds {cell}")), first.does(&format!("holds {cell}")), "{cell}");
    }
    assert_eq!((next.does("holds 07/83"), next.does("holds 07/81")), ("0258".into(), "4D".into()));
    // Awake and on its receiver, as every mouse at first: that is no value it holds.
    with_worker(&next, &folder, |worker, _| {
        assert_eq!(worker.snapshot().values[power::SLEEP], TEN_MINUTES);
    });
}

#[test]
fn a_file_that_is_no_whole_mouse_is_refused() {
    let folder = Scratch::new();
    let file = folder.path().join("mouse.txt");
    let kept = format!("kept in {}", file.display());
    assert_eq!(Steer::default().does(&kept), OK);
    let whole = std::fs::read_to_string(&file).expect("written");
    assert_eq!(whole.lines().count(), 19);
    let sleep = "07/83 012C\n";
    assert!(whole.contains(sleep));
    let cut = &whole[..whole.len() - 3];
    for (broken, why) in [
        (String::new(), "missing"),
        (whole.replace(sleep, ""), "07/83 is missing"),
        (format!("{whole}{sleep}"), "told twice"),
        (format!("{whole}07/99 00\n"), "not a value of this mouse"),
        (format!("{whole}\n"), "not understood"),
        (whole.replace(sleep, "07/83 012\n"), "not understood"),
        (whole.replace(sleep, "07/83 01\n"), "not a value of this mouse"),
        (whole.replace("04/86 0305", "04/86 0304"), "not a value of this mouse"),
        (cut.into(), "not understood"),
    ] {
        std::fs::write(&file, &broken).expect("written");
        let steer = Steer::default();
        let answer = steer.does(&kept);
        assert!(answer.starts_with("error: ") && answer.contains(why), "{why}: {answer}");
        assert_eq!(std::fs::read_to_string(&file).expect("there"), broken, "it is left as it is");
        assert_eq!((steer.does("hold 07/83 02 58"), steer.does("holds 07/83")), (OK.into(), "0258".into()));
        assert_eq!(std::fs::read_to_string(&file).expect("there"), broken, "and is not kept in");
    }
    std::fs::write(&file, [0xFF, 0xFE, 0x30]).expect("written");
    assert!(Steer::default().does(&kept).contains("not a text file"));
    // A folder stands in the way.
    assert!(Steer::default().does(&format!("kept in {}", folder.path().display())).starts_with("error: "));
    assert!(Steer::default().does("kept in").starts_with("error"));
}

#[test]
fn a_mouse_that_can_no_longer_be_kept_ends_the_program() {
    const CHILD: &str = "MYELIN_TEST_KEPT_IN";
    // In a program of its own, as it ends: this same test, told so.
    if let Some(folder) = std::env::var_os(CHILD).map(std::path::PathBuf::from) {
        let steer = Steer::default();
        assert_eq!(steer.does(&format!("kept in {}", folder.join("mouse.txt").display())), OK);
        std::fs::remove_dir_all(&folder).expect("removed");
        std::fs::write(&folder, "in the way").expect("written");
        let answer = steer.does("hold 07/83 02 58");
        unreachable!("it went on: {answer}");
    }
    let folder = Scratch::new();
    let there = folder.path().join("kept");
    let ended = std::process::Command::new(std::env::current_exe().expect("this program"))
        .args(["--exact", "a_mouse_that_can_no_longer_be_kept_ends_the_program", "--nocapture"])
        .env(CHILD, &there)
        .output()
        .expect("started");
    let said = String::from_utf8_lossy(&ended.stderr);
    assert!(said.contains("the recorded mouse cannot keep what it holds: ") && !said.contains("it went on"), "{said}");
    assert_eq!(ended.status.code(), Some(101));
}

/// What a test outside the process does: one line there, one line back.
struct Pipe(BufReader<std::fs::File>);

impl Pipe {
    fn open() -> Self {
        let name = steer::pipe_name(std::process::id());
        Self(BufReader::new(OpenOptions::new().read(true).write(true).open(name).expect("the pipe is there")))
    }

    fn does(&mut self, line: &str) -> String {
        self.0.get_mut().write_all(format!("{line}\n").as_bytes()).expect("sent");
        let mut answer = String::new();
        self.0.read_line(&mut answer).expect("answered");
        answer.trim_end().to_owned()
    }
}

#[test]
fn a_test_outside_the_process_steers_through_the_pipe() {
    let _only = only_worker();
    let steer = Steer::default();
    steer::listen(steer.clone()).expect("the pipe");
    steer::also("echo", |what| format!("heard\n{what}"));
    let folder = Scratch::new();
    let (worker, events) =
        start(&Paths::in_folder(folder.path()), steer.mouse.connect(), steer.windows.clone(), quick(), Box::new(|| ()));
    let ready = |event: Event| matches!(event, Event::Connection(Connection::Ready));
    while !ready(events.recv_timeout(Duration::from_secs(20)).expect("the mouse is found")) {}
    while !worker.snapshot().values.contains_key(power::SLEEP) {
        events.recv_timeout(Duration::from_secs(20)).expect("everything is read");
    }
    let mut pipe = Pipe::open();
    assert_eq!(pipe.does("echo one two"), "heard one two");
    assert!(pipe.does("exchanges").contains(r#"["07/83","#), "the sleep time was read");
    assert!(!pipe.does("exchanges").contains("07/83"), "told once");

    // The core's own fault switch: the write fails before it is sent.
    #[cfg(feature = "dev-faults")]
    {
        assert!(pipe.does("fail somehow").starts_with("error"));
        assert_eq!(pipe.does("fail unreachable"), OK);
        worker.set(power::SLEEP, TEN_MINUTES);
        while !matches!(
            events.recv_timeout(Duration::from_secs(20)).expect("the write ends"),
            Event::Write(WriteEvent { phase: WritePhase::Failed { .. }, .. })
        ) {}
        assert!(steer.mouse.writes().is_empty());
        while worker.snapshot().connection != Connection::Ready {
            events.recv_timeout(Duration::from_secs(20)).expect("found again");
        }
    }

    // A write held inside the mouse, while others are connected too.
    assert_eq!(pipe.does("stop at write"), OK);
    worker.set(power::SLEEP, TEN_MINUTES);
    assert_eq!(pipe.does("stopped"), OK);
    let mut second = Pipe::open();
    assert_eq!(second.does("holds 07/83"), "012C", "not stored yet");
    assert_eq!(second.does("go"), OK);
    assert!(worker.finish(Duration::from_secs(20)));
    assert_eq!(second.does("holds 07/83"), "0258");
    drop((pipe, second));
    for _ in 0..20 {
        assert_eq!(Pipe::open().does("synapse off"), OK, "one after another finds it free");
    }
}
