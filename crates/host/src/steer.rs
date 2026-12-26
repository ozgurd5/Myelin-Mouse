//! How a test tells the recorded mouse and the pretended Windows what happens next, in one line of words with one line
//! for an answer: inside the process with [`Steer::does`], from outside it through a pipe named
//! `\\.\pipe\MyelinMouse.<process id>`. An answer means that it is done, so a test need not guess how long to wait.
//!
//! | Words | |
//! |---|---|
//! | `receiver`, `bluetooth`, `both`, `unplugged` | how the mouse can be found |
//! | `bluetooth beside receiver` | the same with the receiver still in, which answers that the mouse does not |
//! | `asleep`, `asleep after N` | now, or once it has answered N exchanges more |
//! | `awake`, `awake lost buttons`, `awake lost low_power` | the last two: with those settings at the factory's |
//! | `unopenable on`, `off` | Windows finds it and does not open it |
//! | `busy reads N`, `busy writes N kept`, `dropped` | the next N answers |
//! | `drop 04/05 4` | the next 4 writes of this command, answered busy and not kept |
//! | `takes 20` | from now on every exchange takes so many milliseconds |
//! | `busy after write 100 150 dropped`, `kept` | 100 ms after every write the mouse is busy for 150 ms |
//! | `reopens after 10000`, `let go` | so long after another program let it go Windows does not open it on Bluetooth |
//! | `refuse 05/84`, `accept 05/84` | a command the mouse does not know, or knows again |
//! | `wrong 05/84 0258` | the next write to this value stores these bytes instead |
//! | `hold 04/86 ...`, `holds 04/86` | changes a value behind the program's back; what it is |
//! | `kept in C:\a folder\mouse.txt` | begins with the values in this file, if there, and keeps every change in it |
//! | `battery 255 105` | what the next reads give; the last one stays |
//! | `battery read earlier 118000` | from now on it counts as read this many milliseconds before it is |
//! | `stop at write`, `stopped`, `go` | the next write waits inside the mouse; waits until it is there; lets it go on |
//! | `exchanges`, `looks` | those since the last question; how often the mouse was looked for |
//! | `synapse on`, `precision on`, `contrast on`, `light apps on`, `light taskbar on` and `off` | Windows |
//! | `drivers RzDev_00b9 ...`, `run entry ...` | Razer's drivers in use; the entry that starts the app |
//! | `keyboard turkish`, `keyboard us`, `clocks 180` | the layout; how many minutes the clocks are ahead of UTC |
//! | `refuse run`, `accept run`, `refuse precision`, `accept precision` | what Windows refuses to change |
//! | `asked` | every change asked of Windows, in order |
//! | `fail unreachable`, `fail refused` | the core's own fault switch: the next write fails before it is sent |
//!
//! A value of the mouse is named by the command that reads it, and by its control where there are several: `02/8C:04`.
//! `exchanges` and `asked` answer in JSON. A program adds words of its own with [`also`]. A build that has the fault
//! switch and not the recorded mouse knows only `synapse`, `precision`, `contrast`, `asked`, `fail` and what was added.

use std::io::{self, BufRead as _, BufReader, Write as _};
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::sync::{Arc, Mutex, MutexGuard};

use windows_sys::Win32::Foundation::{GetLastError, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};

use crate::system::pretended::Pretended;
#[cfg(feature = "recorded")]
use crate::{
    recorded::{Cell, Lost, Recorded},
    system::pretended::Refusal,
};

/// Stands in every build that has the fault switch, so that a release can be searched for it.
#[cfg(feature = "dev-faults")]
#[used]
static MARK: [u8; 17] = *b"MYELIN-DEV-FAULTS";

/// How many may be connected at once. With one, somebody who comes right after another would find the pipe busy.
const AT_ONCE: u32 = 4;
const OK: &str = "ok";

type Answer = Arc<dyn Fn(&str) -> String + Send + Sync>;

static ADDED: Mutex<Vec<(&str, Answer)>> = Mutex::new(Vec::new());

fn added() -> MutexGuard<'static, Vec<(&'static str, Answer)>> {
    ADDED.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Adds a word of the program's own. `answer` is given what follows the word, on the thread of whoever asked, and gives
/// one line back. A word added again replaces the one before.
pub fn also(word: &'static str, answer: impl Fn(&str) -> String + Send + Sync + 'static) {
    let mut added = added();
    added.retain(|(other, _)| *other != word);
    added.push((word, Arc::new(answer)));
}

/// Who is told what happens next.
#[derive(Clone, Default)]
pub struct Steer {
    #[cfg(feature = "recorded")]
    pub mouse: Recorded,
    pub windows: Arc<Pretended>,
}

impl Steer {
    /// Does what the line says. The answer is one line, and begins with `error` when nothing was done.
    #[must_use]
    pub fn does(&self, line: &str) -> String {
        #[cfg(feature = "dev-faults")]
        std::hint::black_box(&MARK);
        let line = line.trim();
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        // Taken out first, so that a word that takes long does not keep the others.
        let answer = added().iter().find(|(name, _)| *name == word).map(|(_, answer)| Arc::clone(answer));
        if let Some(answer) = answer {
            return answer(rest).replace(['\r', '\n'], " ");
        }
        // The path as it stands, with its spaces.
        #[cfg(feature = "recorded")]
        if let Some(path) = line.strip_prefix("kept in ") {
            return self.mouse.keep_in(path.trim().into()).map_or_else(|why| format!("error: {why}"), |()| OK.into());
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        self.do_words(&words).unwrap_or_else(|| format!("error: not understood: {line}"))
    }

    fn do_words(&self, words: &[&str]) -> Option<String> {
        match words {
            ["synapse", on] => self.windows.synapse(switch(on)?),
            ["precision", on] => self.windows.precision(switch(on)?),
            ["contrast", on] => self.windows.contrast(switch(on)?),
            ["asked"] => return serde_json::to_string(&self.windows.asked()).ok(),
            #[cfg(feature = "recorded")]
            _ => return self.do_recorded(words),
            #[cfg(not(feature = "recorded"))]
            _ => return None,
        }
        Some(OK.into())
    }
}

fn switch(word: &str) -> Option<bool> {
    match word {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

#[cfg(feature = "recorded")]
impl Steer {
    fn do_recorded(&self, words: &[&str]) -> Option<String> {
        use myelin_core::session::Over;
        let (mouse, windows) = (&self.mouse, &self.windows);
        match words {
            ["receiver"] => {
                mouse.unpair();
                mouse.plug_in();
                mouse.answers_on(&[Over::Receiver]);
            }
            ["bluetooth"] => {
                mouse.unplug();
                mouse.answers_on(&[Over::Bluetooth]);
            }
            ["bluetooth", "beside", "receiver"] => {
                mouse.plug_in();
                mouse.answers_on(&[Over::Bluetooth]);
            }
            ["both"] => {
                mouse.plug_in();
                mouse.answers_on(&[Over::Receiver, Over::Bluetooth]);
            }
            ["unplugged"] => {
                mouse.unpair();
                mouse.unplug();
            }
            ["asleep"] => mouse.sleep(),
            ["asleep", "after", n] => mouse.sleep_after(n.parse().ok()?),
            ["awake"] => mouse.wake(),
            ["awake", "lost", "buttons"] => mouse.wake_having_lost(Lost::Buttons),
            ["awake", "lost", "low_power"] => mouse.wake_having_lost(Lost::LowPower),
            ["unopenable", on] => mouse.unopenable(switch(on)?),
            ["busy", "reads", n] => mouse.busy_reads(n.parse().ok()?),
            ["busy", "writes", n, "kept"] => mouse.busy_writes(n.parse().ok()?, true),
            ["busy", "writes", n, "dropped"] => mouse.busy_writes(n.parse().ok()?, false),
            ["drop", command, n] => mouse.drops(command_of(command)?, n.parse().ok()?),
            ["busy", "after", "write", after, so_long, "kept"] => {
                mouse.busy_after_write(time_of(after)?, time_of(so_long)?, true);
            }
            ["busy", "after", "write", after, so_long, "dropped"] => {
                mouse.busy_after_write(time_of(after)?, time_of(so_long)?, false);
            }
            ["takes", ms] => mouse.takes(time_of(ms)?),
            ["reopens", "after", ms] => mouse.reopens_after(time_of(ms)?),
            ["let", "go"] => mouse.let_go(),
            ["refuse", "run"] => windows.refuses(Refusal::RunEntry, true),
            ["accept", "run"] => windows.refuses(Refusal::RunEntry, false),
            ["refuse", "precision"] => windows.refuses(Refusal::Precision, true),
            ["accept", "precision"] => windows.refuses(Refusal::Precision, false),
            ["refuse", command] => mouse.refuses(command_of(command)?, true),
            ["accept", command] => mouse.refuses(command_of(command)?, false),
            ["wrong", cell, bytes @ ..] => mouse.stores_instead(self.cell(cell)?, &bytes_of(bytes)?),
            ["hold", cell, bytes @ ..] => mouse.hold(self.cell(cell)?, &bytes_of(bytes)?),
            ["holds", cell] => return Some(hex(&mouse.holds(self.cell(cell)?))),
            ["battery", "read", "earlier", ms] => mouse.battery_read_earlier(ms.parse().ok()?),
            ["battery", levels @ ..] if !levels.is_empty() => {
                mouse.battery(&levels.iter().map(|level| level.parse().ok()).collect::<Option<Vec<u8>>>()?);
            }
            ["stop", "at", "write"] => mouse.stop_at_write(),
            ["stopped"] if mouse.stopped() => {}
            ["stopped"] => return Some("error: no write came".into()),
            ["go"] => mouse.go(),
            ["exchanges"] => {
                let seen: Vec<_> = mouse
                    .take_seen()
                    .into_iter()
                    .map(|s| serde_json::json!([s.command.to_string(), hex(&s.args), s.status]))
                    .collect();
                return serde_json::to_string(&seen).ok();
            }
            ["looks"] => return Some(mouse.looks().to_string()),
            ["light", "apps", on] => windows.light_apps(switch(on)?),
            ["light", "taskbar", on] => windows.light_taskbar(switch(on)?),
            ["drivers", names @ ..] => windows.drivers(names),
            ["keyboard", "turkish"] => windows.turkish_keyboard(true),
            ["keyboard", "us"] => windows.turkish_keyboard(false),
            ["clocks", minutes] => windows.minutes_ahead(minutes.parse().ok()?),
            ["run", "entry", command @ ..] => {
                let command = command.join(" ");
                windows.hold_run_entry(Some(command.as_str()).filter(|c| !c.is_empty()));
            }
            _ => return None,
        }
        Some(OK.into())
    }

    /// `04/86`, or `02/8C:04` for one of several, if the mouse has it.
    fn cell(&self, text: &str) -> Option<Cell> {
        let (command, of) = text.split_once(':').unwrap_or((text, ""));
        let cell = |of| Some(Cell::at(command_of(command)?, of));
        if of.is_empty() {
            // The lights are numbered from 1; a value that stands alone has no number.
            return [0, 1].into_iter().filter_map(cell).find(|&cell| self.mouse.has(cell));
        }
        cell(u8::from_str_radix(of, 16).ok()?).filter(|&cell| self.mouse.has(cell))
    }
}

#[cfg(feature = "recorded")]
fn time_of(milliseconds: &str) -> Option<std::time::Duration> {
    milliseconds.parse().ok().map(std::time::Duration::from_millis)
}

/// `05/84` as a command. Its data size says nothing about which one it is.
#[cfg(feature = "recorded")]
pub(crate) fn command_of(text: &str) -> Option<myelin_core::command::Command> {
    let (class, id) = text.split_once('/')?;
    let byte = |text| u8::from_str_radix(text, 16).ok();
    Some(myelin_core::command::Command::new(byte(class)?, byte(id)?, 0))
}

/// Bytes in hexadecimal, with or without spaces between them.
#[cfg(feature = "recorded")]
pub(crate) fn bytes_of(words: &[&str]) -> Option<Vec<u8>> {
    let digits = words.concat();
    if digits.is_empty() || digits.len() % 2 != 0 || !digits.is_ascii() {
        return None;
    }
    (0..digits.len()).step_by(2).map(|at| u8::from_str_radix(&digits[at..at + 2], 16).ok()).collect()
}

#[cfg(feature = "recorded")]
pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02X}");
        text
    })
}

/// The name of the pipe of the process with this id.
#[must_use]
pub fn pipe_name(process: u32) -> String {
    format!(r"\\.\pipe\MyelinMouse.{process}")
}

/// Answers through the pipe from now on, until the process ends.
pub fn listen(steer: Steer) -> io::Result<()> {
    for _ in 0..AT_ONCE {
        let pipe = new_pipe()?;
        let steer = steer.clone();
        std::thread::Builder::new().name("steering".into()).spawn(move || serve(&pipe, &steer))?;
    }
    Ok(())
}

fn new_pipe() -> io::Result<OwnedHandle> {
    let name: Vec<u16> = pipe_name(std::process::id()).encode_utf16().chain([0]).collect();
    // SAFETY: the name is NUL-terminated and outlives the call; no security attributes means the default ones, with
    // which only this person's programs can write to it. The handle is owned from here on and closed once.
    unsafe {
        let pipe = CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            AT_ONCE,
            4096,
            4096,
            0,
            std::ptr::null(),
        );
        if pipe == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(OwnedHandle::from_raw_handle(pipe))
    }
}

/// Serves one after another on this pipe.
fn serve(pipe: &OwnedHandle, steer: &Steer) {
    loop {
        // SAFETY: the handle is an open pipe; without an overlapped structure the call waits for somebody to connect.
        let connected = unsafe {
            ConnectNamedPipe(pipe.as_raw_handle(), std::ptr::null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED
        };
        if !connected {
            return;
        }
        let _ = answer_all(pipe, steer);
        // SAFETY: the handle is an open pipe. Whoever was connected has read the answers or is gone.
        unsafe { DisconnectNamedPipe(pipe.as_raw_handle()) };
    }
}

fn answer_all(pipe: &OwnedHandle, steer: &Steer) -> io::Result<()> {
    let mut answers = std::fs::File::from(pipe.try_clone()?);
    for line in BufReader::new(std::fs::File::from(pipe.try_clone()?)).lines() {
        answers.write_all(format!("{}\n", steer.does(&line?)).as_bytes())?;
    }
    Ok(())
}
