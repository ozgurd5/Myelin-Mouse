//! `myelin-mouse`: the core on the command line. What it takes stands in [`HELP`], which it prints when asked.
//!
//! Everything it does with the mouse is the core's: it goes through the same write guard as the program.
//!
//! Built with `--features dev-faults` (development only), `--fail-next-write unreachable|refused` makes the next write
//! fail inside the write guard, after the backup and the read before it and before anything is sent (ARCHITECTURE.md,
//! section 7). Only `restore` writes, so it goes with that alone.
#![allow(clippy::print_stdout, clippy::print_stderr)] // a command-line tool prints

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use myelin_core::backup::{self, Backup};
use myelin_core::{Registry, Session};
use myelin_host::{outside, Paths};

const USAGE: &str = "\
usage: myelin-mouse read | settings | backup | restore <file> [--all] | log  [--log] [--backups <folder>]
       myelin-mouse help    says what each does";

const HELP: &str = "\
myelin-mouse reads, backs up and restores a mouse. Close Razer Synapse and Myelin Mouse first.

  read                      every setting the mouse can report, as JSON
  settings                  what this mouse has: every setting and its limits, as JSON
  backup                    saves every setting that can be put back, and prints the file
  restore <file> [--all]    puts a backup back: the settings that differ, or with --all every one
  log                       connects and prints the exchanges with the mouse, byte by byte
  help                      this text

  --log                     after a command, its exchanges too
  --backups <folder>        where backup and restore save, instead of %APPDATA%\\Myelin Mouse\\backups

Before it writes anything, restore saves a backup of its own. A mouse is looked for on its receiver or cable first,
then over Bluetooth. Settings that Bluetooth does not reach are named; read and backup leave them out, and restore says
that it could not put them back.

What was asked for goes to the standard output, everything else to the error output. The exit code is 0 when all of
it was done, and 1 when not.";

/// What the command line asks for, apart from the command itself.
struct Asked {
    words: Vec<String>,
    log: bool,
    all: bool,
    backups: Option<PathBuf>,
    #[cfg(feature = "dev-faults")]
    fault: Option<myelin_core::session::Fault>,
}

impl Asked {
    /// Takes the options out of the words. `Err` says what is wrong with them.
    fn of(mut words: Vec<String>) -> Result<Self, String> {
        let log = take_flag(&mut words, "--log");
        let all = take_flag(&mut words, "--all");
        let backups = take_option(&mut words, "--backups")?.map(PathBuf::from);
        #[cfg(feature = "dev-faults")]
        let fault = match take_option(&mut words, "--fail-next-write")?.as_deref() {
            None => None,
            Some("unreachable") => Some(myelin_core::session::Fault::Unreachable),
            Some("refused") => Some(myelin_core::session::Fault::Refused),
            Some(other) => return Err(format!("--fail-next-write takes unreachable or refused, not {other}")),
        };
        let asked = Self {
            words,
            log,
            all,
            backups,
            #[cfg(feature = "dev-faults")]
            fault,
        };
        // An option that would do nothing here is a mistake: whoever wrote it expects something of it.
        let command = asked.command();
        if asked.all && command != Some("restore") {
            return Err("--all goes with restore".into());
        }
        if asked.backups.is_some() && !matches!(command, Some("backup" | "restore")) {
            return Err("--backups goes with backup and restore".into());
        }
        #[cfg(feature = "dev-faults")]
        if asked.fault.is_some() && command != Some("restore") {
            return Err("--fail-next-write goes with restore, the only command that writes".into());
        }
        Ok(asked)
    }

    fn command(&self) -> Option<&str> {
        self.words.first().map(String::as_str)
    }
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if matches!(words.first().map(String::as_str), Some("help" | "--help" | "-h" | "/?")) {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let asked = match Asked::of(words) {
        Ok(asked) => asked,
        Err(wrong) => {
            eprintln!("{wrong}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };

    // What was asked is checked before the mouse is looked for, which can take seconds.
    let command = asked.command();
    let expected = if command == Some("restore") { 2 } else { 1 };
    if !matches!(command, Some("read" | "settings" | "backup" | "restore" | "log")) || asked.words.len() != expected {
        if command == Some("restore") && asked.words.len() > expected {
            eprintln!("restore takes one file; a path with spaces needs quotation marks around it");
        }
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    }
    let to_restore = match asked.words.get(1).map(|path| (path, backup::load(Path::new(path)))) {
        None => None,
        Some((_, Ok(backup))) => Some(backup),
        Some((path, Err(error))) => {
            eprintln!("{path}: {error}");
            return ExitCode::FAILURE;
        }
    };

    let backups = match (asked.backups.clone(), command) {
        (None, Some("backup" | "restore")) => match default_backups() {
            Ok(folder) => Some(folder),
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        },
        (given, _) => given,
    };

    let outside = outside();
    // Both programs use the same channel to the mouse, and Synapse writes its own settings back.
    if outside.system.synapse_runs() {
        eprintln!("Razer Synapse is running, so nothing was sent to the mouse. Close Synapse, then try again.");
        return ExitCode::FAILURE;
    }

    // Windows keeps the mouse's Bluetooth service from a program for about 10 seconds after another lets it go (the
    // app just closed): the tool waits that out rather than fail.
    let started = std::time::Instant::now();
    let (mut connect, registry) = (outside.connect, Registry::standard());
    let mut connected = connect.connect(&registry);
    while matches!(connected, Err(myelin_core::Error::OpenFailed(_))) && started.elapsed().as_secs() < 20 {
        if started.elapsed().as_millis() < 1500 {
            eprintln!("Windows does not open the mouse yet; trying for up to 20 seconds");
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
        connected = connect.connect(&registry);
    }
    let mut session = match connected {
        Ok(session) => session,
        Err(error) => {
            eprintln!("{} ({:?})", error, error.code());
            return ExitCode::FAILURE;
        }
    };
    if let Some(dir) = backups {
        session.set_backup_dir(dir);
    }
    #[cfg(feature = "dev-faults")]
    if let Some(fault) = asked.fault {
        session.fail_next_write(fault);
    }
    eprintln!("{} · {} · {}", session.header().name, session.file(), session.connection());
    let unreachable = session.unreachable();
    if !unreachable.is_empty() {
        eprintln!("only through the receiver: {}", unreachable.join(", "));
    }

    let result = match (command, &to_restore) {
        (Some("read"), _) => read(&mut session),
        (Some("settings"), _) => print(&session.settings()),
        (Some("backup"), _) => {
            session.backup().map_err(|e| e.to_string()).map(|(_, path)| println!("{}", path.display()))
        }
        (_, Some(backup)) => restore(&mut session, backup, asked.all),
        _ => Ok(()), // log: printed below
    };
    if asked.log || command == Some("log") {
        let _ = print(&session.log().collect::<Vec<_>>());
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn read(session: &mut Session) -> Result<(), String> {
    let mut failed = false;
    let mut out = serde_json::Map::new();
    for (id, value) in session.read_all() {
        let json = match value {
            Ok(value) => serde_json::to_value(value).map_err(|e| e.to_string())?,
            Err(error) => {
                failed = true;
                serde_json::json!({ "error": error.to_string(), "code": format!("{:?}", error.code()) })
            }
        };
        out.insert(id, json);
    }
    print(&out)?;
    if failed {
        Err("some settings could not be read".into())
    } else {
        Ok(())
    }
}

fn restore(session: &mut Session, backup: &Backup, all: bool) -> Result<(), String> {
    let results = session.restore(backup, !all).map_err(|e| e.to_string())?;
    let mut failed = false;
    for (id, result) in results {
        match result {
            Ok(None) => println!("{id}: unchanged, not written"),
            Ok(Some(outcome)) => println!("{id}: {}", serde_json::to_string(&outcome).unwrap_or_default()),
            Err(error) => {
                failed = true;
                println!("{id}: FAILED {error}");
            }
        }
    }
    if failed {
        Err("some settings were not restored".into())
    } else {
        Ok(())
    }
}

fn print(value: &impl serde::Serialize) -> Result<(), String> {
    println!("{}", serde_json::to_string_pretty(value).map_err(|e| e.to_string())?);
    Ok(())
}

fn take_flag(args: &mut Vec<String>, flag: &str) -> bool {
    let before = args.len();
    args.retain(|a| a != flag);
    args.len() != before
}

/// The word after `name`. One that is missing is said: an option left out in silence would do something else than was
/// asked for.
fn take_option(args: &mut Vec<String>, name: &str) -> Result<Option<String>, String> {
    let Some(at) = args.iter().position(|a| a == name) else { return Ok(None) };
    args.remove(at);
    if at == args.len() || args[at].starts_with("--") {
        return Err(format!("{name} needs a word after it"));
    }
    Ok(Some(args.remove(at)))
}

/// The app's own folder of backups.
fn default_backups() -> Result<PathBuf, String> {
    Ok(Paths::usual().ok_or("APPDATA is not set; say where with --backups <folder>")?.backups)
}
