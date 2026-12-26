//! Rehearses the trial that changes a real mouse, on the recorded one: every way in which it can end.

mod common;

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs;
use std::os::windows::io::AsRawHandle as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use common::care::with_care;
use common::trial::{end_unless_dropped, lit_row, take_row, Hand};
use common::{at, hidden, place, post, program, start_this, until_so, App, Home};
use myelin_core::features::power;
use myelin_core::{backup, Registry, Session, Value};
use myelin_host::steer::Steer;
use myelin_host::Connect;
use serde_json::Value as Json;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::UI::WindowsAndMessaging::{WM_DEVICECHANGE, WM_MOUSEMOVE};

/// The mouse that lies there before and after the trial. The program has one of its own, but what either holds is kept
/// in one file, so they are the same.
struct Rehearsal {
    lying: Steer,
    over: &'static str,
    home: Home,
    patience: Duration,
    /// How it is slower than the recorded one is by itself, in the words of `steer`.
    habits: &'static str,
    /// Whether the last look found it: whoever looks again has let it go before.
    held: AtomicBool,
    /// All that was said to whoever sits beside it.
    told: Mutex<Vec<String>>,
}

/// What steers the mouse of a program, which a trial itself cannot.
type Steering = dyn Fn(&str) -> String;
type Writes = BTreeSet<String>;
type Beside<'a> = &'a dyn Fn(&App, &Steering, Hand);

impl Connect for &Rehearsal {
    fn connect(&mut self, registry: &Registry) -> myelin_core::Result<Session> {
        assert_eq!(self.lying.does(&self.kept()), "ok");
        self.lets_go();
        let found = self.lying.mouse.connect().connect(registry);
        self.held.store(found.is_ok(), Ordering::Relaxed);
        found
    }
}

impl Rehearsal {
    fn new(over: &'static str) -> Self {
        hidden();
        let lying = Steer::default();
        assert_eq!(lying.does(over), "ok");
        Self {
            lying,
            over,
            home: Home::new(),
            patience: Duration::ZERO,
            habits: "",
            held: AtomicBool::new(false),
            told: Mutex::default(),
        }
    }

    /// With the times of a real one.
    fn at_its_pace(over: &'static str) -> Self {
        let mut new = Self::new(over);
        // As long as `trial.rs` gives it.
        new.patience = Duration::from_secs(60);
        new.habits = if over == "bluetooth" { SLOW_OVER_BLUETOOTH } else { SLOW_ON_THE_RECEIVER };
        for words in new.habits.split(';') {
            assert_eq!(new.lying.does(words), "ok", "{words}");
        }
        new
    }

    fn lets_go(&self) {
        if self.held.swap(false, Ordering::Relaxed) {
            assert_eq!(self.lying.does("let go"), "ok");
        }
    }

    /// Where the backup goes.
    fn folder(&self) -> PathBuf {
        self.home.path().join("backup")
    }

    fn kept(&self) -> String {
        format!("kept in {}", self.home.path().join("the mouse.txt").display())
    }

    fn read(&self) -> Vec<(String, Value)> {
        let end = Instant::now() + self.patience;
        let mut session = loop {
            match (&mut &*self).connect(&Registry::standard()) {
                Ok(session) => break session,
                Err(why) => assert!(Instant::now() < end, "the mouse: {why}"),
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        session.read_all().into_iter().map(|(id, value)| (id, value.expect("read"))).collect()
    }

    /// The whole of it, with the program open in its middle.
    fn run(&self, trial: impl FnOnce(&mut App)) -> Result<(), Vec<String>> {
        self.care(|| trial(&mut App::on_outside(&self.home, "Overview", &self.outside(""))))
    }

    /// The trial itself, with a program that is used as the one for the real mouse. `beside` does what whoever sits
    /// beside the mouse is asked to, and is given what steers it.
    fn rehearse(&self, more: &str, beside: Option<Beside>) -> (Result<(), Vec<String>>, Writes) {
        let mut sent = Writes::new();
        let result = self.care(|| {
            let app = App::of_a_trial(start_this(program().as_ref(), &self.home, &["--quiet"], &self.outside(more)));
            // The trial goes on while somebody works at the computer.
            let _typing = app.somebody_types();
            let steer = app.steering();
            // As with the real mouse, where a confirmation is gone after its time.
            assert_eq!(steer("messages go"), "ok");
            let hand = |hand| beside.expect("somebody")(&app, &steer, hand);
            common::trial::on(&app, &|_| (), beside.is_some().then_some(&hand));
            sent = written(&steer);
        });
        (result, sent)
    }

    fn outside(&self, more: &str) -> String {
        // Whoever takes care of the mouse has let it go the moment before.
        format!("{};{};{};let go{more}", self.kept(), self.over, self.habits)
    }

    fn care(&self, trial: impl FnOnce()) -> Result<(), Vec<String>> {
        let writes = self.lying.mouse.writes().len();
        let say = |words: &str| {
            self.told.lock().expect("not poisoned").push(words.to_owned());
            if words.starts_with("The mouse sleeps") {
                return;
            }
            let file = words.split('"').nth(1).expect("a file");
            assert!(!words.contains("RECORDED"), "the serial number is nobody's business: {words}");
            assert!(words.contains("restore") && fs::exists(file).is_ok_and(|there| there), "{words}");
            // Else whoever runs it makes the person's own folder with it.
            assert!(words.ends_with(&format!("--backups \"{}\"", self.folder().display())), "{words}");
            assert_eq!(self.lying.mouse.writes().len(), writes, "told before anything is changed");
        };
        with_care(&mut &*self, &self.folder(), self.patience, say, || {
            self.lets_go();
            trial();
            // It ended, and with it its hold on the mouse.
            assert_eq!(self.lying.does("let go"), "ok");
        })
    }
}

#[test]
fn a_trial_that_changes_nothing_leaves_nothing_behind() {
    for over in ["receiver", "bluetooth"] {
        let rehearsal = Rehearsal::new(over);
        let was = rehearsal.read();
        let awake = RefCell::new(String::new());
        let result = rehearsal.run(|app| {
            *awake.borrow_mut() = app.steer("holds 07/83");
        });
        assert_eq!(result, Ok(()), "{over}");
        // 900 seconds, wherever the sleep timer is reached.
        let reached = was.iter().any(|(id, _)| id == power::SLEEP);
        assert_eq!(*awake.borrow() == "0384", reached, "{over}: the mouse stays awake for the trial");
        assert_eq!(rehearsal.read(), was, "{over}");
        assert!(!rehearsal.folder().exists(), "{over}: the backup is not needed any more");

        // The battery goes down meanwhile, which is nobody's doing.
        rehearsal.lying.mouse.battery(&[200, 190, 180, 170, 160]);
        assert_eq!(rehearsal.run(|_| ()), Ok(()), "{over}");
    }
}

#[test]
fn what_a_trial_leaves_changed_is_told_and_put_back() {
    let rehearsal = Rehearsal::new("receiver");
    let was = rehearsal.read();
    // One value of each command, so that this rehearsal is known to carry all of them.
    let changes = [
        ("00/85", "02", "report_rate"),
        ("07/83", "003C", "power.sleep"),
        ("07/81", "26", "power.low_power"),
        ("0F/84", "80", "lighting.wheel.brightness"),
        ("0F/82", "00000000000000000000", "lighting.wheel.effect"),
        ("02/8C:04", "01010200000000", "buttons."),
    ];
    let result = rehearsal.run(|app| {
        for (cell, bytes, _) in changes {
            app.steer(&format!("hold {cell} {bytes}"));
        }
        // The second stage instead of the third.
        app.steer(&format!("hold 04/86 02{}", &app.steer("holds 04/86")[2..]));
    });
    let faults = result.expect_err("it was left changed");
    assert_eq!(faults.len(), 1, "{faults:?}");
    for setting in changes.map(|(_, _, setting)| setting).into_iter().chain(["sensitivity.stages"]) {
        assert!(faults[0].contains(setting), "{setting} is missing: {faults:?}");
    }
    assert_eq!(rehearsal.read(), was);
    assert!(!rehearsal.folder().exists());
}

#[test]
fn a_trial_that_stops_halfway_puts_back_what_it_had_changed() {
    let rehearsal = Rehearsal::new("receiver");
    let was = rehearsal.read();
    let result = rehearsal.run(|app| {
        app.steer("hold 07/83 003C");
        app.steer("asleep");
        panic!("the mouse no longer answers");
    });
    let faults = result.expect_err("it failed");
    assert_eq!(faults[0], "the trial failed: the mouse no longer answers");
    assert!(faults[1].contains("power.sleep"), "{faults:?}");
    assert_eq!(faults.len(), 2, "{faults:?}");
    assert_eq!(rehearsal.read(), was);
    assert!(!rehearsal.folder().exists());
}

#[test]
fn a_program_that_hangs_is_ended_and_the_mouse_put_back() {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSuspendProcess(process: HANDLE) -> i32;
    }
    let rehearsal = Rehearsal::new("receiver");
    let was = rehearsal.read();
    let result = rehearsal.run(|app| {
        app.end_after(Duration::from_secs(1));
        app.steer("hold 07/83 003C");
        // SAFETY: the handle is the one of the process we started, and only a number is passed.
        assert_eq!(unsafe { NtSuspendProcess(HANDLE(app.process.as_raw_handle())) }, 0);
        app.steer("holds 07/83");
    });
    let faults = result.expect_err("it failed");
    assert!(faults[0].starts_with("the trial failed"), "{faults:?}");
    assert!(faults[1].contains("power.sleep"), "{faults:?}");
    assert_eq!(faults.len(), 2, "{faults:?}");
    assert_eq!(rehearsal.read(), was);
    assert!(!rehearsal.folder().exists());
}

/// With somebody beside the mouse a trial may take longer, but not the part of it that nobody is needed for.
#[test]
fn the_part_without_hands_has_a_limit_of_its_own() {
    hidden();
    let home = Home::new();
    let mut app = App::start(&home, &[]);
    let limit = Duration::from_secs(1);
    drop(end_unless_dropped(&app, limit));
    std::thread::sleep(2 * limit);
    assert!(!app.has_ended(), "that part was done in time");
    let _still_at_it = end_unless_dropped(&app, limit);
    until_so("it is ended", || app.has_ended());
}

#[test]
fn a_mouse_that_answers_only_later_is_put_back_then() {
    let mut rehearsal = Rehearsal::new("receiver");
    rehearsal.patience = Duration::from_secs(10);
    let was = rehearsal.read();
    let later = rehearsal.lying.clone();
    let result = rehearsal.run(|app| {
        app.steer("hold 07/83 003C");
        // One value that cannot be read is enough for nothing to be written.
        assert_eq!(later.does("refuse 0F/84"), "ok");
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            later.does("accept 0F/84")
        });
    });
    let faults = result.expect_err("it was left changed");
    assert!(faults.len() == 1 && faults[0].contains("power.sleep"), "{faults:?}");
    assert_eq!(rehearsal.read(), was);
    assert!(!rehearsal.folder().exists());
}

#[test]
fn a_mouse_that_sleeps_at_the_end_keeps_its_backup() {
    let rehearsal = Rehearsal::new("receiver");
    let was = rehearsal.read();
    let result = rehearsal.run(|_| rehearsal.lying.mouse.sleep());
    let faults = result.expect_err("it was not put back");
    let last = faults.last().expect("a fault");
    assert!(last.starts_with("THE MOUSE IS NOT AS IT WAS"), "{faults:?}");

    // The file it names is there, and puts the mouse back once it is awake.
    let kept = last.split('"').nth(1).expect("a file");
    rehearsal.lying.mouse.wake();
    assert_ne!(rehearsal.read(), was, "the sleep timer is still the trial's");
    let backup = backup::load(kept.as_ref()).expect("the backup");
    let mut session = (&mut &rehearsal).connect(&Registry::standard()).expect("the mouse");
    session.set_backup_dir(rehearsal.folder());
    assert!(session.restore(&backup, true).expect("restored").iter().all(|(_, r)| r.is_ok()));
    assert_eq!(rehearsal.read(), was);
}

/// Before the trial and after one that failed: whoever sits there is asked to wake it, once each time.
#[test]
fn a_mouse_that_sleeps_when_it_is_needed_is_asked_for() {
    let mut rehearsal = Rehearsal::new("receiver");
    let was = rehearsal.read();
    // Four times as long once somebody was asked.
    rehearsal.patience = Duration::from_millis(1500);
    let mouse = rehearsal.lying.mouse.clone();
    let wakes_later = || {
        mouse.sleep();
        let mouse = mouse.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            mouse.wake();
        })
    };
    let first = wakes_later();
    let result = rehearsal.run(|_| {
        wakes_later();
    });
    assert!(first.is_finished());
    assert_eq!(result, Ok(()));
    assert_eq!(rehearsal.read(), was);
    let told = rehearsal.told.lock().expect("not poisoned");
    let asked: Vec<bool> = told.iter().map(|words| words.contains("NOW: move it")).collect();
    assert_eq!(asked, [true, false, true], "{told:?}");
}

#[test]
fn nothing_is_written_to_a_mouse_that_could_not_be_backed_up() {
    let rehearsal = Rehearsal::new("receiver");
    // A file stands where the folder of the backup would be.
    fs::write(rehearsal.folder(), "in the way").expect("a file");
    let result = rehearsal.run(|_| panic!("the trial must not begin"));
    let faults = result.expect_err("no backup");
    assert!(faults.len() == 1 && faults[0].starts_with("no backup"), "{faults:?}");
    assert_eq!(rehearsal.lying.mouse.writes(), []);

    rehearsal.lying.mouse.sleep();
    let result = rehearsal.run(|_| panic!("the trial must not begin"));
    assert!(result.expect_err("asleep")[0].starts_with("the mouse does not answer"));
    assert_eq!(rehearsal.lying.mouse.writes(), []);
}

/// The values are compared with those read at the beginning, and not with what the backup says.
#[test]
fn a_setting_that_the_backup_does_not_carry_is_told_and_the_backup_kept() {
    let rehearsal = Rehearsal::new("receiver");
    let kept = rehearsal.folder().join("as it was.json");
    let result = rehearsal.run(|app| {
        app.steer("hold 07/81 26");
        let mut saved: Json = serde_json::from_str(&fs::read_to_string(&kept).expect("the backup")).expect("JSON");
        let settings = saved["settings"].as_array_mut().expect("its settings");
        let before = settings.len();
        settings.retain(|setting| setting[0] != "power.low_power");
        assert_eq!(settings.len(), before - 1);
        fs::write(&kept, saved.to_string()).expect("the backup, without it");
    });
    let faults = result.expect_err("it is not back");
    let last = faults.last().expect("a fault");
    assert!(last.starts_with("THE MOUSE IS NOT AS IT WAS: power.low_power was"), "{faults:?}");
    assert!(kept.exists());
}

// --- The trial itself

/// Measured on a real one: an exchange takes 20 ms. Seen on it: about 100 ms after a write it can be busy for a while
/// and drop the next one. Here that is so after every write.
const SLOW_ON_THE_RECEIVER: &str = "takes 20;busy after write 100 150 dropped";
/// An exchange took "a few tens of milliseconds"; this is the longest of what that can mean. For about 10 seconds after
/// a program let it go, Windows does not open it to another. The receiver stays where it is when the mouse is switched.
const SLOW_OVER_BLUETOOTH: &str = "bluetooth beside receiver;takes 100;reopens after 10000";
/// A battery that was not measured yet counts as full, as after a wake or right after the mouse came onto a connection.
const BATTERY_COMES_LATER: &str = "battery 255 255 102";

/// Every write that reached the mouse, by its command and, for a button, its control.
fn written(steer: &Steering) -> Writes {
    let sent: Vec<(String, String, Json)> = serde_json::from_str(&steer("exchanges")).expect("the exchanges");
    let writes = sent.into_iter().filter(|(command, ..)| u8::from_str_radix(&command[3..], 16).is_ok_and(|c| c < 0x80));
    // A button says which one it is in its second byte.
    writes
        .map(|(command, bytes, _)| if command == "02/0C" { format!("{command}:{}", &bytes[2..4]) } else { command })
        .collect()
}

/// Whoever sits beside the recorded mouse, which falls asleep when it is told to. Its battery is not measured yet when
/// it wakes.
fn beside(app: &App, steer: &Steering, hand: Hand) {
    match hand {
        Hand::MoveThenLetLie => {}
        Hand::LeaveAlone => drop(steer("asleep")),
        Hand::Move => {
            steer(BATTERY_COMES_LATER);
            // Only over Bluetooth does it lose something.
            let lost = if app.state()["mouse"]["over"] == "bluetooth" { "awake lost buttons" } else { "awake" };
            steer(lost);
        }
    }
}

/// The same, and Windows tells of a device each time, so that the program looks at once and not only when it is time.
fn beside_with_news(app: &App, steer: &Steering, hand: Hand) {
    beside(app, steer, hand);
    post(app.hidden, WM_DEVICECHANGE, 7, 0);
}

/// Everything that can be written over this connection.
fn all_writes(over: &str) -> Writes {
    let buttons = ["02", "03", "04", "05", "09", "0A", "39", "60"].map(|control| format!("02/0C:{control}"));
    let others = ["04/06", "04/05", "0F/02", "0F/04", "07/03", "07/01"].map(String::from);
    let rate = (over == "receiver").then(|| "00/05".to_owned());
    buttons.into_iter().chain(others).chain(rate).collect()
}

/// Everything is written that can be, on both connections, and the mouse is as it was.
#[test]
fn the_trial_goes_through_on_both_connections() {
    for over in ["receiver", "bluetooth"] {
        let rehearsal = Rehearsal::new(over);
        let was = rehearsal.read();
        let (result, sent) = rehearsal.rehearse("", Some(&beside_with_news));
        assert_eq!(result, Ok(()), "{over}");
        assert_eq!(rehearsal.read(), was, "{over}");
        assert_eq!(sent, all_writes(over), "{over}");
    }
}

/// The whole of it with the times and the habits of a real mouse.
#[track_caller]
fn goes_through_at_its_pace(over: &'static str, more: &str, beside: Beside) {
    let rehearsal = Rehearsal::at_its_pace(over);
    let was = rehearsal.read();
    let (result, sent) = rehearsal.rehearse(more, Some(beside));
    assert_eq!(result, Ok(()));
    assert_eq!(rehearsal.read(), was);
    assert_eq!(sent, all_writes(over));
}

/// Nobody tells the program that the mouse fell asleep: it finds out when it next reads the battery, within a minute.
#[test]
fn the_trial_goes_through_at_the_pace_of_a_real_mouse_on_its_receiver() {
    goes_through_at_its_pace("receiver", "", &beside);
}

#[test]
fn the_trial_goes_through_at_the_pace_of_a_real_mouse_over_bluetooth() {
    // With this, Performance has one row more over Bluetooth.
    goes_through_at_its_pace("bluetooth", &format!(";{BATTERY_COMES_LATER};precision on"), &beside_with_news);
}

/// It takes the mouse as it finds it.
#[test]
fn the_trial_goes_through_whatever_the_mouse_holds() {
    let mice: [&[&str]; 3] = [
        // One stage with two values, buttons that do already what the trial would give them, and the light off.
        &[
            "hold 04/86 010101019003200000",
            "hold 04/85 01900320",
            "hold 02/8C:60 02020168000000",
            "hold 02/8C:39 0C010000000000",
            "hold 02/8C:02 01010400000000",
            "hold 0F/82 00000000000000000000",
            "hold 0F/84 00",
            "hold 07/81 03",
            "hold 00/85 08",
        ],
        // Two stages, at the ends, a button with an action of other software, and the light at half.
        &[
            "hold 04/86 01020100640064000002465046500000",
            "hold 04/85 00640064",
            "hold 02/8C:04 0E036800140000",
            "hold 0F/84 80",
            "hold 07/81 FF",
        ],
        // Another song on the HyperShift button, and a color.
        &["hold 02/8C:39 0A0200B5000000", "hold 0F/82 01000001 2DD4BF 000000"],
    ];
    for held in mice {
        let rehearsal = Rehearsal::new("receiver");
        // The mouse that lies there has it before anybody reads it.
        assert_eq!(rehearsal.lying.does(&rehearsal.kept()), "ok");
        for line in held {
            assert_eq!(rehearsal.lying.does(line), "ok", "{line}");
        }
        let was = rehearsal.read();
        let (result, _) = rehearsal.rehearse("", None);
        assert_eq!(result, Ok(()), "{held:?}");
        assert_eq!(rehearsal.read(), was, "{held:?}");
    }
}

/// Counting the arrows would come to the row after it.
#[test]
fn a_row_that_the_pointer_lit_does_not_lead_to_another_key() {
    hidden();
    let home = Home::new();
    let mut app = App::on(&home, "Buttons");
    app.list("Controls of the mouse").choice_beginning("Top button: ").click();
    app.list("Kind of action").choose("Keyboard key or shortcut");
    app.for_a_trial = true;
    let menu = app.drop_down("Other keys").menu();
    let window = app.menu().expect("the menu");
    let first = place(window);
    post(window, WM_MOUSEMOVE, 0, at(first.left + 20, first.top + 12));
    until_so("the pointer lit the first row", || lit_row(&app, &menu) == Some(0));
    take_row(&app, &menu, "F13");
    let recorder = app.recorder("Key or shortcut");
    until_so("the key is there", || !["", "Press a key..."].contains(&recorder.text().as_str()));
    assert_eq!(recorder.text(), "F13");
}

/// What a mouse does not take fails the trial, with its reason, and the mouse goes back.
#[test]
fn a_value_the_mouse_refuses_or_stores_wrongly_fails_the_trial() {
    for (more, setting) in [
        (";refuse 0F/02", "lighting.wheel.effect: Off: "),
        (";refuse 02/0C", "buttons.right: Back: "),
        (";wrong 07/81 40", "power.low_power: 1%: "),
    ] {
        let rehearsal = Rehearsal::new("receiver");
        let was = rehearsal.read();
        let (result, _) = rehearsal.rehearse(more, None);
        let faults = result.expect_err("it failed");
        assert!(faults[0].starts_with(&format!("the trial failed: {setting}\"Couldn't change")), "{more}: {faults:?}");
        assert_eq!(rehearsal.read(), was, "{more}");
    }
}

#[test]
fn a_failure_on_the_page_of_the_device_does_not_tell_the_serial_number() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    common::parts::wait_only(Duration::ZERO);
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(app.button("not there"))));
    let text = failed.expect_err("there is none").downcast_ref::<String>().cloned().expect("why");
    let said = common::trial::without_serial(&text);
    assert!(text.contains("RECORDED0001") && !said.contains("RECORDED"), "{said}");
    assert!(said.contains("Serial number: ...") && said.contains("Firmware: 1.0"), "{said}");
}

/// Everything the tests ask of a program goes through one place. Without an answer there a run would never end.
#[test]
fn a_question_to_a_program_that_hangs_comes_to_an_end() {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenThread, SuspendThread, THREAD_SUSPEND_RESUME};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    hidden();
    let home = Home::new();
    let app = App::start(&home, &[]);
    // SAFETY: only numbers are passed; the thread is one of the program started here, which ends with this test.
    unsafe {
        let its = GetWindowThreadProcessId(app.hidden, None);
        let its = OpenThread(THREAD_SUSPEND_RESUME, false, its).expect("the thread of its windows");
        assert_eq!(SuspendThread(its), 0, "it was running");
        let _ = CloseHandle(its);
    }
    let asks = app.steering();
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let asked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| asks("state")));
        let _ = tell.send(asked.is_err());
    });
    assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(true), "it says that there is no answer");
}
