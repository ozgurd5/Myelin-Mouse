//! Device: what the mouse says about itself, whether Razer's software is there, the way back to how everything was,
//! and the exchanges with the mouse.

use std::collections::VecDeque;

use myelin_core::features::identity;
use myelin_core::report::Status;
use myelin_core::transport::{Answer, LogEntry, LOG_CAPACITY};
use myelin_core::Value;
use myelin_host::system::System;
use myelin_host::{Connection, Event, Worker};

use crate::controls::node::{Action, Id, Tone, What};
use crate::controls::ui::Ui;
use crate::frame::{Feature, Later, Screen, ScreenId};
use crate::model::{words, Model};

const COPY_ALL: Id = Id("copy_all", 0);
const OPEN: Id = Id("exchanges.open", 0);
const COPY: Id = Id("exchanges.copy", 0);
const CLEAR: Id = Id("exchanges.clear", 0);
/// Each exchange that is shown has a number of its own.
const EXCHANGE: &str = "exchange";
const UNDO_ALL: Id = Id("undo_all", 0);
#[cfg(feature = "dev-faults")]
const FAIL: &str = "fail";

const NO_EXCHANGES: &str = "No exchanges yet.";
/// How wide the names of the facts are.
const NAMES: i32 = 128;

#[derive(Default)]
pub struct Device {
    /// Razer's drivers in use, once Windows was asked: it is asked anew when the page comes into sight.
    drivers: Option<Vec<String>>,
    exchanges: Exchanges,
}

/// What the mouse says about itself: names and values.
fn facts(model: &Model) -> Vec<(&'static str, String)> {
    let Some(mouse) = model.mouse() else { return Vec::new() };
    let (firmware, serial, mode) = match model.value(identity::SETTING) {
        Some(Value::Identity(own)) => (own.firmware.as_str(), own.serial.as_str(), own.mode.as_str()),
        _ => ("", "", ""),
    };
    let known = |text: &str| if text.is_empty() { words::UNKNOWN } else { text }.to_owned();
    let mode = match mode {
        "normal" => "Normal",
        "driver" => "Driver",
        other => other,
    };
    vec![
        ("Model", mouse.name.clone()),
        ("Ids", format!("{:04X}:{:04X}", mouse.vendor_id, mouse.product_id)),
        ("Serial number", known(serial)),
        ("Firmware", known(firmware)),
        ("Connection", words::link(mouse).to_owned()),
        ("Mode", known(mode)),
    ]
}

/// The facts for a report, and which program says them.
fn facts_as_text(facts: &[(&str, String)]) -> String {
    let mut lines: Vec<String> = facts.iter().map(|(name, value)| format!("{name}: {value}")).collect();
    lines.push(concat!("Myelin Mouse ", env!("CARGO_PKG_VERSION")).into());
    lines.join("\n")
}

/// The exchanges with the mouse, while they are open to be seen.
#[derive(Default)]
struct Exchanges {
    /// Somebody wants to see them. It stays so while other pages are open.
    open: bool,
    /// The worker tells of new ones.
    watched: bool,
    /// The worker's list was just taken over. News of its last ones may still be on the way.
    taken_over: bool,
    /// With their numbers, the newest last.
    log: VecDeque<(u16, LogEntry)>,
    next: u16,
    chosen: Option<u16>,
}

/// Whether they are one and the same.
fn same(one: &LogEntry, other: &LogEntry) -> bool {
    (one.at_ms, &one.command, &one.sent) == (other.at_ms, &other.command, &other.sent)
}

impl Exchanges {
    /// Takes over what the worker has. The chosen one stays chosen while it is there; else it is the newest.
    fn show(&mut self, worker: &Worker) {
        if self.watched {
            return;
        }
        worker.watch_diagnostics(true);
        let was = self.chosen.and_then(|chosen| self.log.iter().find(|(number, _)| *number == chosen)).cloned();
        self.log.clear();
        self.add(worker.diagnostics());
        let same_again = was.and_then(|(_, was)| self.log.iter().find(|(_, entry)| same(entry, &was)));
        self.chosen = same_again.or(self.log.back()).map(|(number, _)| *number);
        (self.watched, self.taken_over) = (true, true);
    }

    fn hide(&mut self, worker: &Worker) {
        worker.watch_diagnostics(false);
        self.watched = false;
    }

    fn add(&mut self, new: Vec<LogEntry>) {
        for entry in new {
            self.log.push_back((self.next, entry));
            self.next = self.next.wrapping_add(1);
        }
        let too_many = self.log.len().saturating_sub(LOG_CAPACITY);
        self.log.drain(..too_many);
        if self.log.iter().all(|(number, _)| Some(*number) != self.chosen) {
            self.chosen = None;
        }
    }

    /// New ones, unless they were there when the worker's list was taken over.
    fn news(&mut self, mut new: Vec<LogEntry>) {
        if std::mem::take(&mut self.taken_over) {
            let ends_with = |long: &usize| {
                let last = self.log.iter().skip(self.log.len() - long).map(|(_, entry)| entry);
                last.zip(&new).all(|(one, other)| same(one, other))
            };
            let known = (0..=new.len().min(self.log.len())).rev().find(ends_with).unwrap_or(0);
            new.drain(..known);
        }
        self.add(new);
    }

    fn lay(&self, model: &Model, ui: &mut Ui) {
        let none = self.log.is_empty();
        ui.head_of(OPEN, "Show the exchanges", self.open, "Diagnostics", |line| {
            line.gap(4);
            line.help(
                "Diagnostics",
                "Every message sent to the mouse and its answer. Useful for bug reports and for adding a new mouse.",
            );
            if self.open {
                line.end(|line| {
                    for (id, name) in [(COPY, "Copy"), (CLEAR, "Clear")] {
                        let button = line.button(id, name).usable(!none);
                        if none {
                            button.helped(NO_EXCHANGES);
                        }
                        line.gap(if id == COPY { 4 } else { 0 });
                    }
                });
            }
        });
        if !self.open {
            return;
        }
        if none {
            return ui.words(NO_EXCHANGES, Tone::Muted);
        }
        let rows = self.log.iter().rev().map(|(number, entry)| {
            let ok = matches!(entry.answer, Answer::Received { status: Status::Ok, .. });
            let cells = vec![
                (clock(entry, model.system()), Tone::Text),
                (what(&entry.command), Tone::Text),
                (status(&entry.answer), if ok { Tone::Text } else { Tone::Notice }),
                (beginning(&written(&entry.sent)), Tone::Text),
            ];
            (*number, cells)
        });
        let rows: Vec<_> = rows.collect();
        let columns = [(80, "Time"), (200, "What"), (120, "Status"), (0, "Sent")];
        let chosen = self.log.iter().find(|(number, _)| Some(*number) == self.chosen);
        ui.table(EXCHANGE, "Exchanges", &columns, &rows, self.chosen, |ui| {
            if let Some((_, entry)) = chosen {
                for (name, bytes) in [("Sent", written(&entry.sent)), ("Received", received(&entry.answer))] {
                    ui.words(name, Tone::Muted);
                    ui.words(&bytes, Tone::Text);
                }
            }
        });
    }
}

/// The first bytes of a message. The rest of nearly all of them are zeros.
fn beginning(bytes: &str) -> String {
    const SHOWN: usize = 10;
    let mut parts = bytes.split(' ');
    let first = parts.by_ref().take(SHOWN).collect::<Vec<_>>().join(" ");
    if parts.next().is_some() {
        first + "..."
    } else {
        first
    }
}

/// The verified commands (PROTOCOL.md): what each of them reads, and sets with the first bit of its number away.
const COMMANDS: [(u8, u8, &str); 12] = [
    (0x00, 0x81, "firmware"),
    (0x00, 0x82, "serial number"),
    (0x00, 0x84, "device mode"),
    (0x00, 0x85, "report rate"),
    (0x04, 0x85, "DPI"),
    (0x04, 0x86, "stages"),
    (0x02, 0x8C, "button"),
    (0x0F, 0x84, "brightness"),
    (0x0F, 0x82, "lighting effect"),
    (0x07, 0x80, "battery"),
    (0x07, 0x83, "sleep timer"),
    (0x07, 0x81, "low power mode"),
];
/// Those of them that are only read.
const ONLY_READ: [&str; 4] = ["firmware", "serial number", "device mode", "battery"];

/// What an exchange was: "sleep timer · set". A command that is not among the verified ones is only its number.
fn what(command: &str) -> String {
    let known = COMMANDS.iter().find_map(|&(class, read, name)| {
        if command == format!("{class:02X}/{read:02X}") {
            Some(format!("{name} · read"))
        } else if command == format!("{class:02X}/{:02X}", read & 0x7F) && !ONLY_READ.contains(&name) {
            Some(format!("{name} · set"))
        } else {
            None
        }
    });
    known.unwrap_or_else(|| command.to_owned())
}

/// What came back, in a word.
fn status(answer: &Answer) -> String {
    let word = match answer {
        Answer::NoReport { .. } => "no answer",
        Answer::Received { status, .. } => match status {
            Status::Ok => "ok",
            Status::Busy => "busy",
            Status::Failed => "failed",
            Status::NotSupported => "not supported",
            Status::NoAnswer => "asleep",
            Status::New => "0x00",
            Status::Unknown(byte) => return format!("0x{byte:02X}"),
        },
    };
    word.to_owned()
}

/// Bytes as PROTOCOL.md writes them.
fn written(bytes: &str) -> String {
    bytes.to_ascii_uppercase()
}

/// Every byte that came back, or why there is none.
fn received(answer: &Answer) -> String {
    match answer {
        Answer::Received { bytes, .. } => written(bytes),
        Answer::NoReport { reason } => reason.clone(),
    }
}

/// What the clock here showed then.
fn clock(entry: &LogEntry, system: &dyn System) -> String {
    let (hour, minute, second) = system.local_time(entry.at_ms);
    format!("{hour:02}:{minute:02}:{second:02}")
}

/// All of them with all their bytes for a report, in the order they happened.
fn log_as_text<'e>(log: impl Iterator<Item = &'e LogEntry>, system: &dyn System) -> String {
    let each = log.map(|entry| {
        let LogEntry { command, sent, answer, .. } = entry;
        let sent = written(sent);
        let (clock, what, status, received) = (clock(entry, system), what(command), status(answer), received(answer));
        format!("{clock}  {command}  {what}  {status}\n  sent      {sent}\n  received  {received}")
    });
    each.collect::<Vec<_>>().join("\n")
}

impl Device {
    fn this_mouse(model: &Model, ui: &mut Ui) {
        ui.head("This mouse", |line| {
            line.end(|line| {
                line.button(COPY_ALL, "Copy all");
            });
        });
        for (name, value) in facts(model) {
            ui.fact(NAMES, name, &value);
        }
    }

    fn razer(&mut self, model: &Model, ui: &mut Ui) {
        ui.heading("Razer software");
        let runs = model.connection() == Connection::SynapseRunning;
        ui.fact(NAMES, "Razer Synapse", if runs { "Running" } else { "Not running" });
        let drivers = self.drivers.get_or_insert_with(|| model.system().razer_drivers());
        let names = if drivers.is_empty() { "None".into() } else { drivers.join(", ") };
        ui.fact(NAMES, "Drivers in use", &names);
    }

    fn undo_all(model: &Model, ui: &mut Ui) {
        ui.head("Undo all changes", |line| {
            line.gap(4);
            line.help(
                "Undo all changes",
                "Puts back every setting as it was before Myelin Mouse first changed the mouse since it opened.",
            );
            line.gap(12);
            line.writing(model.is_undoing_all());
        });
        let says = model.undo_all_says();
        ui.line(32, |line| {
            line.end(|line| {
                line.gap(12);
                line.button(UNDO_ALL, "Undo all changes...").usable(model.undo_all_question().is_some()).helped(&says);
            });
            line.rest(&says, Tone::Muted);
        });
    }

    #[cfg(feature = "dev-faults")]
    fn development(ui: &mut Ui) {
        ui.heading("Development");
        ui.words("Only in development builds: makes the next write fail before anything is sent.", Tone::Muted);
        ui.line(36, |line| {
            line.button(Id(FAIL, 0), "Next write: mouse not answering");
            line.gap(8);
            line.button(Id(FAIL, 1), "Next write: refused");
        });
    }
}

impl Screen for Device {
    fn id(&self) -> ScreenId {
        ScreenId::Device
    }

    fn layout(&mut self, model: &Model, ui: &mut Ui) {
        ui.sentence("What the mouse says about itself, and what Myelin Mouse has done.");
        Self::this_mouse(model, ui);
        self.razer(model, ui);
        Self::undo_all(model, ui);
        self.exchanges.lay(model, ui);
        #[cfg(feature = "dev-faults")]
        Self::development(ui);
    }

    fn action(&mut self, action: Action, model: &mut Model, worker: &Worker, later: &mut Later) {
        match (action.id, action.what) {
            (COPY_ALL, What::Pressed) => later.copy(facts_as_text(&facts(model))),
            (OPEN, What::Pressed) => {
                let exchanges = &mut self.exchanges;
                exchanges.open = !exchanges.open;
                if exchanges.open {
                    exchanges.chosen = None; // the newest
                    exchanges.show(worker);
                } else {
                    exchanges.hide(worker);
                }
            }
            (Id(EXCHANGE, number), What::Pressed) => self.exchanges.chosen = Some(number),
            (COPY, What::Pressed) => {
                later.copy(log_as_text(self.exchanges.log.iter().map(|(_, entry)| entry), model.system()));
            }
            (CLEAR, What::Pressed) => {
                worker.clear_diagnostics();
                self.exchanges.log.clear();
                self.exchanges.chosen = None;
            }
            (UNDO_ALL, What::Pressed) => {
                if let Some(question) = model.undo_all_question() {
                    later.ask_model(question);
                }
            }
            #[cfg(feature = "dev-faults")]
            (Id(FAIL, which), What::Pressed) => {
                use myelin_core::session::Fault;
                worker.fail_next_write(if which == 0 { Fault::Unreachable } else { Fault::Refused });
                later.say("The next write will fail.");
            }
            _ => {}
        }
    }

    fn event(&mut self, event: &Event, _model: &Model) {
        if let Event::Diagnostics(new) = event {
            self.exchanges.news(new.clone());
        }
    }

    fn seen(&mut self, yes: bool, _model: &Model, worker: &Worker) {
        if yes {
            self.drivers = None;
            if self.exchanges.open {
                self.exchanges.show(worker);
            }
        } else {
            self.exchanges.hide(worker);
        }
    }

    fn features(&self) -> &'static [Feature] {
        &[
            Feature {
                name: "Copy all",
                commands: &[],
                text: "Copies the mouse's name, serial number and firmware for a report.",
            },
            Feature {
                name: "Razer software",
                commands: &[],
                text: "Says whether Razer Synapse runs and which of Razer's drivers are in use.",
            },
            Feature {
                name: "Undo all changes",
                commands: &[],
                text: "Puts every setting back to how it was when Myelin Mouse opened. Also in the menu.",
            },
            Feature { name: "Diagnostics", commands: &[], text: "The last 200 messages to the mouse and its answers." },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The commands of the table in PROTOCOL.md: what it calls them, how they are read, and how they are set.
    fn verified() -> Vec<(&'static str, &'static str, Option<&'static str>)> {
        let all = include_str!("../../../../docs/PROTOCOL.md");
        let table = &all[all.find("| Firmware version | `00/81`").expect("the table of the commands")..];
        let rows = table.lines().take_while(|line| line.starts_with('|')).map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let command = |cell: &'static str| cell.strip_prefix('`').and_then(|cell| cell.strip_suffix('`'));
            (cells[1], command(cells[2]).expect("each can be read"), command(cells[3]))
        });
        rows.collect()
    }

    #[test]
    fn every_verified_command_has_its_name_and_no_other_has_one() {
        let verified = verified();
        assert_eq!(verified.len(), COMMANDS.len(), "{verified:#?}");
        let mut named = Vec::new();
        for (name, read, set) in verified {
            let called = what(read).strip_suffix(" · read").map(String::from).unwrap_or_else(|| panic!("{name}"));
            if let Some(set) = set {
                assert_eq!(what(set), format!("{called} · set"), "{name}");
            }
            named.extend([Some(read), set].into_iter().flatten());
        }
        for number in 0..=u16::MAX {
            let command = format!("{:02X}/{:02X}", number >> 8, number & 0xFF);
            assert_eq!(what(&command) == command, !named.contains(&command.as_str()), "{command}");
        }
    }

    #[test]
    fn what_came_back_is_told_in_a_word() {
        let came = |byte| Answer::Received { status: Status::from_byte(byte), bytes: "02 1f".into() };
        let words = [(1, "busy"), (2, "ok"), (3, "failed"), (4, "asleep"), (5, "not supported"), (0x1C, "0x1C")];
        for (byte, word) in words {
            assert_eq!(status(&came(byte)), word);
            assert_eq!(received(&came(byte)), "02 1F");
        }
        let none = Answer::NoReport { reason: "the report could not be read".into() };
        assert_eq!((status(&none).as_str(), received(&none).as_str()), ("no answer", "the report could not be read"));
    }

    fn exchange(at_ms: u64) -> LogEntry {
        let answer = Answer::NoReport { reason: String::new() };
        LogEntry { at_ms, command: "07/80".into(), sent: "00 1f".into(), answer }
    }

    /// While the list is taken over, news of its last ones may be on the way.
    #[test]
    fn what_is_told_again_after_the_list_was_taken_over_stands_there_once() {
        let new = |times: &[u64]| times.iter().map(|at_ms| exchange(*at_ms)).collect::<Vec<_>>();
        let after = |told: &[&[u64]]| {
            let mut exchanges = Exchanges { taken_over: true, ..Exchanges::default() };
            exchanges.add(new(&[1, 2, 3]));
            told.iter().for_each(|times| exchanges.news(new(times)));
            exchanges.log.iter().map(|(_, entry)| entry.at_ms).collect::<Vec<_>>()
        };
        assert_eq!(after(&[&[2, 3], &[4]]), [1, 2, 3, 4]);
        assert_eq!(after(&[&[3, 4]]), [1, 2, 3, 4]);
        assert_eq!(after(&[&[1, 2, 3]]), [1, 2, 3]);
        assert_eq!(after(&[&[4], &[4]]), [1, 2, 3, 4, 4], "only what comes first can be told again");
    }

    #[test]
    fn the_numbers_go_on_from_the_beginning_and_a_chosen_one_that_is_gone_is_chosen_no_more() {
        let mut exchanges = Exchanges { next: u16::MAX - 1, ..Exchanges::default() };
        exchanges.add((0..LOG_CAPACITY as u64).map(exchange).collect());
        let first = exchanges.log[0].0;
        exchanges.chosen = Some(first);
        exchanges.add(vec![exchange(1000)]);
        assert_eq!((exchanges.log.len(), exchanges.chosen), (LOG_CAPACITY, None));
        let numbers: std::collections::BTreeSet<u16> = exchanges.log.iter().map(|(number, _)| *number).collect();
        assert_eq!(numbers.len(), LOG_CAPACITY);
    }
}
