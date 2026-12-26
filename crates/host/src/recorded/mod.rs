//! A mouse without a mouse, for tests: a small one in memory, below the core's transport. It is given the same reports
//! as the real one and answers with the bytes of `docs/PROTOCOL.md`, so the session, the write guard, the retries, the
//! log and the worker above it are the real ones. It holds bytes, not values: a wrong byte in a write is stored as it
//! came, and shows when it is read back.
//!
//! Nothing in it happens by itself: a test says what happens next. It answers at once, unless a test gives it the times
//! of a real one ([`Recorded::takes`], [`Recorded::busy_after_write`], [`Recorded::reopens_after`]). What PROTOCOL.md
//! does not know is marked *made up*.

mod bluetooth;
mod kept;
mod memory;
mod receiver;

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use myelin_core::command::Command;
use myelin_core::features::identity;
use myelin_core::mouse::{self, MouseFile};
use myelin_core::report::Report;
use myelin_core::session::Over;
use myelin_core::transport::{Exchange as _, Link, Transport};
use myelin_core::{Error, Registry, Result, Session};

use crate::connect::Connect;
pub use memory::Cell;
use memory::{Memory, Trouble};

/// Stands in every build that holds the recorded mouse, so that a release can be searched for it.
#[used]
static MARK: [u8; 21] = *b"MYELIN-RECORDED-MOUSE";

/// The longest a write waits inside the mouse for [`Recorded::go`]: a test that forgot it fails instead of hanging.
const LONGEST_STOP: Duration = Duration::from_secs(20);

/// The receiver's status for a mouse that does not answer.
const NO_ANSWER: u8 = 0x04;

/// Which of its settings a mouse lost to the factory's by falling asleep on Bluetooth while it was storing a write
/// (PROTOCOL.md saw both). *Made up:* that a test chooses which; when it is which is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lost {
    /// The buttons, the brightness and the lighting effect.
    Buttons,
    /// The low power level.
    LowPower,
}

/// One exchange as the mouse saw it, over Bluetooth too as the receiver's command that was translated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub command: Command,
    /// The argument bytes the command carries.
    pub args: Vec<u8>,
    pub status: u8,
}

struct Mouse {
    memory: Memory,
    trouble: Trouble,
    /// Whether the receiver with this mouse is plugged in.
    receiver: bool,
    /// Whether Windows knows the mouse over Bluetooth.
    paired: bool,
    /// Which of the two the mouse answers on. *Made up:* a real one is switched to one of them; both serve the test of
    /// which is looked for first.
    answers: Vec<Over>,
    /// Grows whenever the receiver is taken out, so a connection opened before stays dead after it is back.
    plugged: u32,
    asleep: bool,
    /// It falls asleep once it has answered this many exchanges more.
    sleeps_after: Option<u32>,
    /// Windows finds it and does not open it.
    unopenable: bool,
    seen: Vec<Seen>,
    looks: usize,
    /// So many milliseconds before it is read the battery counts as read.
    read_earlier: u64,
    /// So long an exchange takes.
    takes: Duration,
    /// So long after another program let its Bluetooth service go Windows does not open it, and when one last did.
    reopens_after: Duration,
    let_go: Option<Instant>,
    /// The next write waits inside the mouse until `go`.
    stop_at_write: bool,
    /// A write waits there now.
    stopped: bool,
}

impl Mouse {
    /// Stores what a write carried, or what a test said is stored instead. False for a cell the mouse has not.
    fn store(&mut self, cell: Cell, bytes: Vec<u8>) -> bool {
        self.trouble.stores();
        let instead = self.trouble.instead.take_if(|(of, _)| *of == cell).map(|(_, other)| other);
        self.memory.put(cell, &instead.unwrap_or(bytes))
    }
}

struct Shared {
    mouse: Mutex<Mouse>,
    changed: Condvar,
}

/// The handle a test holds. Clones are the same mouse.
#[derive(Clone)]
pub struct Recorded {
    shared: Arc<Shared>,
    file: Arc<MouseFile>,
}

impl Default for Recorded {
    fn default() -> Self {
        Self::new()
    }
}

impl Recorded {
    /// The Razer Basilisk V3 X HyperSpeed, awake, on its receiver, as [`memory::Memory::shipped`] says.
    #[must_use]
    pub fn new() -> Self {
        let file = mouse::embedded()
            .expect("the mouse files parse")
            .into_iter()
            .find(|f| (f.header.vendor_id, f.header.product_id) == (0x1532, 0x00B9))
            .expect("the verified mouse has a file");
        let mouse = Mouse {
            memory: Memory::shipped(),
            trouble: Trouble::default(),
            receiver: true,
            paired: false,
            answers: vec![Over::Receiver],
            plugged: 0,
            asleep: false,
            sleeps_after: None,
            unopenable: false,
            seen: Vec::new(),
            looks: 0,
            read_earlier: 0,
            takes: Duration::ZERO,
            reopens_after: Duration::ZERO,
            let_go: None,
            stop_at_write: false,
            stopped: false,
        };
        std::hint::black_box(&MARK);
        Self { shared: Arc::new(Shared { mouse: Mutex::new(mouse), changed: Condvar::new() }), file: Arc::new(file) }
    }

    /// What finds this mouse instead of a real one.
    #[must_use]
    pub fn connect(&self) -> Box<dyn Connect> {
        Box::new(Finds(self.clone()))
    }

    fn mouse(&self) -> MutexGuard<'_, Mouse> {
        self.shared.mouse.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    // ---- what happens to the mouse

    /// It falls asleep: the receiver answers for it that it does not.
    pub fn sleep(&self) {
        self.mouse().asleep = true;
    }

    /// It falls asleep once it has answered `n` exchanges more.
    pub fn sleep_after(&self, n: u32) {
        self.mouse().sleeps_after = Some(n);
    }

    pub fn wake(&self) {
        self.mouse().asleep = false;
    }

    /// It wakes with some of its settings at the factory's.
    pub fn wake_having_lost(&self, lost: Lost) {
        let mut mouse = self.mouse();
        mouse.memory.lose(lost);
        mouse.asleep = false;
    }

    /// The mouse is switched to one of its connections, or to both. Windows knows it over Bluetooth from then on; the
    /// receiver stays as it is, plugged in or not.
    pub fn answers_on(&self, over: &[Over]) {
        let mut mouse = self.mouse();
        mouse.paired |= over.contains(&Over::Bluetooth);
        mouse.answers = over.to_vec();
    }

    /// Windows no longer knows it over Bluetooth, or its Bluetooth is off.
    pub fn unpair(&self) {
        self.mouse().paired = false;
    }

    /// The receiver is taken out.
    pub fn unplug(&self) {
        let mut mouse = self.mouse();
        mouse.receiver = false;
        mouse.plugged += 1;
    }

    pub fn plug_in(&self) {
        self.mouse().receiver = true;
    }

    /// Whether Windows finds it and does not open it, as while another program holds it.
    pub fn unopenable(&self, on: bool) {
        self.mouse().unopenable = on;
    }

    /// Changes a cell behind the back of the program, as the mouse's own button does with the active stage.
    pub fn hold(&self, cell: Cell, bytes: &[u8]) {
        self.mouse().memory.put(cell, bytes);
    }

    /// What a cell holds now.
    #[must_use]
    pub fn holds(&self, cell: Cell) -> Vec<u8> {
        self.mouse().memory.get(cell).map(<[u8]>::to_vec).unwrap_or_default()
    }

    /// Whether the mouse has this cell.
    #[must_use]
    pub fn has(&self, cell: Cell) -> bool {
        self.mouse().memory.get(cell).is_some()
    }

    /// Begins with what this file holds, if it is there, and keeps every later change of a cell in it, so that the
    /// recorded mouse of the next program is the same one. Only one program at a time may do so. Whether the mouse
    /// sleeps, how it is connected and its battery are not kept.
    pub fn keep_in(&self, path: PathBuf) -> std::result::Result<(), String> {
        self.mouse().memory.keep_in(path)
    }

    /// The levels the next battery reads give, one each; the last one stays.
    pub fn battery(&self, levels: &[u8]) {
        self.mouse().memory.battery = levels.iter().copied().collect();
    }

    /// From now on the battery counts as read this long before it is: how old a reading is can be seen without waiting.
    pub fn battery_read_earlier(&self, ms: u64) {
        self.mouse().read_earlier = ms;
    }

    // ---- the times of a real one

    /// So long every exchange takes from now on.
    pub fn takes(&self, time: Duration) {
        self.mouse().takes = time;
    }

    /// From now on the mouse is busy with storing a write for a while: `after` it was written, and `so_long`. Whatever
    /// comes meanwhile is answered busy, and a write is stored all the same if `kept`. Seen through the receiver only.
    /// *Made up:* that it is so after every write; a real one does it now and then.
    pub fn busy_after_write(&self, after: Duration, so_long: Duration, kept: bool) {
        self.mouse().trouble.storing = Some((after..after + so_long, kept));
    }

    /// Windows opens the Bluetooth service again only so long after another program let it go.
    pub fn reopens_after(&self, time: Duration) {
        self.mouse().reopens_after = time;
    }

    /// Another program lets the Bluetooth service go now.
    pub fn let_go(&self) {
        self.mouse().let_go = Some(Instant::now());
    }

    // ---- what goes wrong

    /// The next `n` reads are answered busy, with no value.
    pub fn busy_reads(&self, n: u32) {
        self.mouse().trouble.busy_reads = n;
    }

    /// The next `n` writes are answered busy; they are stored all the same when `kept`.
    pub fn busy_writes(&self, n: u32, kept: bool) {
        let mut mouse = self.mouse();
        mouse.trouble.busy_writes = n;
        mouse.trouble.busy_kept = kept;
    }

    /// The next `n` writes of this command are answered busy and not stored, whatever else is written meanwhile.
    pub fn drops(&self, command: Command, n: u32) {
        self.mouse().trouble.drops = Some((command, n));
    }

    /// A command is answered "not supported" from now on, or no longer.
    pub fn refuses(&self, command: Command, on: bool) {
        let refused = &mut self.mouse().trouble.refused;
        refused.retain(|c| !c.same_as(command));
        if on {
            refused.push(command);
        }
    }

    /// The next write to this cell is accepted, and these bytes are stored instead of its own.
    pub fn stores_instead(&self, cell: Cell, bytes: &[u8]) {
        self.mouse().trouble.instead = Some((cell, bytes.to_vec()));
    }

    /// The next write waits inside the mouse, received and not yet answered, until [`go`](Self::go).
    pub fn stop_at_write(&self) {
        self.mouse().stop_at_write = true;
    }

    /// Waits until a write is inside the mouse. False when none came.
    #[must_use]
    pub fn stopped(&self) -> bool {
        let mouse = self.mouse();
        let (mouse, _) = self
            .shared
            .changed
            .wait_timeout_while(mouse, LONGEST_STOP, |m| !m.stopped)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        mouse.stopped
    }

    /// Lets the write inside the mouse go on.
    pub fn go(&self) {
        self.mouse().stopped = false;
        self.shared.changed.notify_all();
    }

    // ---- what the mouse saw

    /// Every exchange so far.
    #[must_use]
    pub fn seen(&self) -> Vec<Seen> {
        self.mouse().seen.clone()
    }

    /// The writes so far.
    #[must_use]
    pub fn writes(&self) -> Vec<Seen> {
        self.seen().into_iter().filter(|s| !s.command.is_read()).collect()
    }

    /// Every exchange since this was last asked, or [`forget`](Self::forget) called.
    #[must_use]
    pub fn take_seen(&self) -> Vec<Seen> {
        std::mem::take(&mut self.mouse().seen)
    }

    /// Forgets the exchanges so far.
    pub fn forget(&self) {
        self.mouse().seen.clear();
    }

    /// How often the mouse was looked for.
    #[must_use]
    pub fn looks(&self) -> usize {
        self.mouse().looks
    }
}

/// Finds the recorded mouse as `Session::connect` finds a real one: in the same order, with the same first exchange and
/// the same errors.
struct Finds(Recorded);

impl Finds {
    fn open(&self, over: Over, registry: &Registry) -> Result<Session> {
        let file = MouseFile::clone(&self.0.file);
        let transaction_id = file.header.transaction_id;
        let (transport, first): (Box<dyn Transport>, Command) = {
            let mouse = self.0.mouse();
            let known = if over == Over::Receiver { mouse.receiver } else { mouse.paired };
            if !known {
                return Err(Error::NoMouse);
            }
            if mouse.unopenable {
                return Err(Error::OpenFailed("the recorded mouse is held by another program".into()));
            }
            if over == Over::Bluetooth && mouse.let_go.is_some_and(|at| at.elapsed() < mouse.reopens_after) {
                return Err(Error::OpenFailed("another program let the recorded mouse go moments ago".into()));
            }
            match over {
                Over::Receiver => {
                    let receiver = receiver::Receiver::new(self.0.clone(), mouse.plugged, transaction_id);
                    (Box::new(receiver), identity::FIRMWARE)
                }
                Over::Bluetooth => (Box::new(bluetooth::Bluetooth::new(self.0.clone())), identity::SERIAL),
            }
        };
        let mut link = Link::new(transport, transaction_id);
        link.exchange(first, &[])?;
        Session::with_link_over(file, registry, link, over)
    }
}

impl Connect for Finds {
    fn read_earlier(&self) -> u64 {
        self.0.mouse().read_earlier
    }

    fn connect(&mut self, registry: &Registry) -> Result<Session> {
        self.0.mouse().looks += 1;
        let receiver = match self.open(Over::Receiver, registry) {
            Err(error) => error,
            found => return found,
        };
        match self.open(Over::Bluetooth, registry) {
            Err(Error::NoMouse) => Err(receiver),
            Err(error) if matches!(error, Error::OpenFailed(_)) || matches!(receiver, Error::NoMouse) => Err(error),
            Err(_) => Err(receiver),
            found => found,
        }
    }
}

impl Recorded {
    /// The time of one exchange. Whoever steers the mouse is not kept waiting by it.
    fn pause(&self) {
        let takes = self.mouse().takes;
        if !takes.is_zero() {
            std::thread::sleep(takes);
        }
    }

    /// One exchange, whichever way it came: a write may be stopped inside the mouse, the mouse may sleep, and what it
    /// saw is noted. `there` says whether the connection still stands, `answer` what an awake mouse answers.
    fn exchange(
        &self,
        request: &Report,
        over: Over,
        there: impl Fn(&Mouse) -> Result<()>,
        answer: impl FnOnce(&mut Mouse) -> (u8, Vec<u8>),
    ) -> Result<Report> {
        let command = request.command();
        self.pause();
        let mut mouse = self.mouse();
        there(&mouse)?;
        if !command.is_read() && !mouse.asleep && std::mem::take(&mut mouse.stop_at_write) {
            mouse.stopped = true;
            self.shared.changed.notify_all();
            (mouse, _) = self
                .shared
                .changed
                .wait_timeout_while(mouse, LONGEST_STOP, |m| m.stopped)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            there(&mouse)?;
        }
        match mouse.sleeps_after {
            Some(0) if !mouse.asleep => {
                mouse.asleep = true;
                mouse.sleeps_after = None;
            }
            Some(n) if !mouse.asleep => mouse.sleeps_after = Some(n - 1),
            _ => {}
        }
        let (status, args) =
            if mouse.asleep || !mouse.answers.contains(&over) { (NO_ANSWER, Vec::new()) } else { answer(&mut mouse) };
        let carried = usize::from(command.size).min(request.args().len());
        mouse.seen.push(Seen { command, args: request.args()[..carried].to_vec(), status });
        Ok(Report::answer_to(request, status, &args))
    }
}
