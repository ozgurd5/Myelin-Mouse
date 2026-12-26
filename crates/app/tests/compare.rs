//! Compares two builds of the program: does the newer one start or close slower, does it need more?
//!
//!     cargo test --release -p myelin-app --features recorded --test compare -- <older.exe> <newer.exe> [rounds]
//!
//! Both need the recorded mouse in them. In every round the newer one runs once and the older one twice, in turn and in
//! the same minutes, so whatever else the computer does meets all three. What differs between the two runs of the older
//! one is what the computer alone makes different. Only "more" and "less" are results: the numbers belong to this
//! computer and this moment.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use common::{cycles, hidden, marks, post, private_memory, said, start_this, title, until, until_so, windows_of};
use common::{App, Home};
use windows::Win32::UI::WindowsAndMessaging::WM_CLOSE;

/// Rounds of the start alone, which take an instant, for each round of everything else.
const STARTS: usize = 6;
const ROUNDS: usize = 9;
/// Fewer say nothing with any certainty.
const LEAST: usize = 7;

const REST: Duration = Duration::from_millis(700);

/// What is compared, with the difference that nobody notices.
const WHAT: [(&str, f64); 7] = [
    ("first picture, ms", 0.3),
    ("with the mouse, ms", 0.3),
    ("memory with the window, MB", 0.1),
    ("memory in the tray, MB", 0.1),
    ("work while idle, million cycles", 1.0),
    ("work in the tray, million cycles", 1.0),
    ("closing, ms", 1.0),
];

/// A build under a name that Windows has not seen, with the font beside it.
struct Build {
    program: PathBuf,
}

impl Build {
    fn copy(from: &Path, home: &Home, name: &str) -> Self {
        let folder = home.path().join(name);
        let fonts = from.parent().expect("a folder").join("fonts");
        fs::create_dir_all(folder.join("fonts")).expect("a folder for it");
        for font in fs::read_dir(&fonts).unwrap_or_else(|e| panic!("{}: {e}", fonts.display())) {
            let font = font.expect("a font").path();
            fs::copy(&font, folder.join("fonts").join(font.file_name().expect("a name"))).expect("its font");
        }
        let program = folder.join(format!("{name}-{}.exe", process::id()));
        fs::copy(from, &program).expect("a copy of the program");
        // Refused at once when it could reach a real mouse.
        marks::keep(&program);
        Self { program }
    }

    /// The two times that the program tells of itself.
    fn start(&self) -> [f64; 2] {
        let home = settings();
        let told = said(start_this(&self.program, &home, &["--quiet", "--dark", "--bench"], ""));
        let times: Vec<f64> = told.lines().filter_map(|line| line.split_whitespace().next()?.parse().ok()).collect();
        <[f64; 2]>::try_from(times).unwrap_or_else(|_| panic!("two lines with a time first, not {told:?}"))
    }

    /// Everything else: with the window, in the tray, and closing. Both rest at the same time, which takes nothing from
    /// either: a program at rest does nothing.
    fn run(&self) -> [f64; 5] {
        let (home, other) = (settings(), settings());
        let mut app = App::of(start_this(&self.program, &home, &["--quiet", "--dark"], ""));
        until_so("the mouse is read", || title(app.window).contains(" - "));

        other.remember("keep_in_tray = yes\r\n");
        let process = start_this(&self.program, &other, &["--tray", "--dark"], "");
        let hidden = until("the hidden window", || windows_of(process.id(), "MyelinMouseHidden").first().copied());
        let tray = App { process, window: hidden, hidden, for_a_trial: false };

        // Once everything of the start is over.
        thread::sleep(REST);
        let apps = [&app, &tray];
        let (memory, before) = (apps.map(private_memory), apps.map(cycles));
        thread::sleep(REST);
        let work: Vec<f64> = apps.iter().zip(before).map(|(app, before)| (cycles(app) - before) as f64 / 1e6).collect();
        drop(tray);

        let begun = Instant::now();
        post(app.window, WM_CLOSE, 0, 0);
        until_so("it ends", || app.has_ended());
        let closing = begun.elapsed().as_secs_f64() * 1000.0;
        let [memory, in_tray] = memory.map(|bytes| bytes as f64 / 1_048_576.0);
        [memory, in_tray, work[0], work[1], closing]
    }
}

/// A data folder in which the window has its place, so that all have the same.
fn settings() -> Home {
    let home = Home::new();
    home.remember("last_place = 40 30 1080 760\r\n");
    home
}

/// The middle of the differences, and the two between which it lies with a certainty of 95 %. By counting, so that single
/// slow runs do not matter.
fn middle(new: &[f64], old: &[f64]) -> (f64, f64, f64) {
    let mut d: Vec<f64> = new.iter().zip(old).map(|(n, o)| n - o).collect();
    d.sort_by(f64::total_cmp);
    let n = d.len();
    let k = ((n as f64 - 1.96 * (n as f64).sqrt()) / 2.0).max(0.0) as usize;
    (d[n / 2], d[k], d[n - 1 - k])
}

/// "more" or "less" when the difference is certain, larger than that of the older one to itself, and can be noticed.
fn verdict(new: &[f64], old: &[f64], again: &[f64], least: f64) -> (&'static str, String) {
    let (difference, low, high) = middle(new, old);
    let (_, itself_low, itself_high) = middle(again, old);
    let noise = itself_low.abs().max(itself_high.abs()).max(least);
    let told = if low > 0.0 && difference > noise {
        "MORE"
    } else if high < 0.0 && -difference > noise {
        "less"
    } else {
        "cannot be told apart"
    };
    let numbers = format!(
        "{difference:+.1} ({low:+.1} to {high:+.1}); the older to itself {itself_low:+.1} to {itself_high:+.1}"
    );
    (told, numbers)
}

/// Runs all three of a round, each time with another one first, and keeps what they gave.
fn round<const N: usize>(number: usize, runs: &mut [Vec<[f64; N]>; 3], run: impl Fn(usize) -> [f64; N]) {
    for place in 0..3 {
        let who = (number + place) % 3;
        runs[who].push(run(who));
    }
}

fn column<const N: usize>(runs: &[[f64; N]], i: usize) -> Vec<f64> {
    runs.iter().map(|run| run[i]).collect()
}

fn main() {
    // The rules of the judging come first: they are wrong for nobody's build.
    judging_is_right();
    let words: Vec<String> = env::args().skip(1).collect();
    let rounds = words.get(2).map_or(Some(ROUNDS), |n| n.parse().ok()).filter(|n| *n >= LEAST);
    let ([old, new, ..], Some(rounds), true) = (&words[..], rounds, words.len() <= 3) else {
        panic!("compare <older.exe> <newer.exe> [rounds, {LEAST} at least]");
    };
    hidden();
    let home = Home::new();
    let old = Build::copy(Path::new(old), &home, "older");
    let new = Build::copy(Path::new(new), &home, "newer");
    let who = |i: usize| if i == 0 { &new } else { &old };
    // Both are read from the disk once before anything counts.
    for build in [&new, &old] {
        build.start();
        build.run();
    }
    let (mut starts, mut others) = ([const { Vec::new() }; 3], [const { Vec::new() }; 3]);
    for i in 0..rounds {
        for j in 0..STARTS {
            round(i * STARTS + j, &mut starts, |n| who(n).start());
        }
        round(i, &mut others, |n| who(n).run());
    }
    let mut more = false;
    for (i, (what, least)) in WHAT.into_iter().enumerate() {
        let of = |n: usize| if i < 2 { column(&starts[n], i) } else { column(&others[n], i - 2) };
        let (told, numbers) = verdict(&of(0), &of(1), &of(2), least);
        more |= told == "MORE";
        say(&format!("  {what:34} {told:21} {numbers}"));
    }
    marks::let_go(home.path());
    drop(home);
    process::exit(i32::from(more));
}

#[allow(clippy::print_stdout)] // this program tells its result there
fn say(line: &str) {
    println!("{line}");
}

fn judging_is_right() {
    let old: Vec<f64> = (0..21).map(|i| 20.0 + f64::from(i % 5) * 0.2).collect();
    let shifted = |by: f64| old.iter().map(|x| x + by).collect::<Vec<f64>>();
    let again: Vec<f64> = old.iter().rev().copied().collect();
    let told = |new: &[f64]| verdict(new, &old, &again, 0.3).0;
    assert_eq!(told(&shifted(5.0)), "MORE");
    assert_eq!(told(&shifted(-5.0)), "less");
    assert_eq!(told(&shifted(0.2)), "cannot be told apart");
    // One slow run is no slower program.
    let mut once = old.clone();
    once[3] += 500.0;
    assert_eq!(told(&once), "cannot be told apart");
}
