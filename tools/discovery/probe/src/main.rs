// Finds out what a Razer mouse answers through its receiver or cable, for a mouse Myelin Mouse does not know yet
// (docs/ADD_YOUR_MOUSE.md). Close Razer Synapse first, and move the mouse now and then so it stays awake.
//
//   probe list                                    every Razer HID interface attached
//   probe find <product>                          the interface and transaction id that answer the firmware read
//   probe snapshot <product> <file>               every read that answers, and every button's mapping, into a file
//   probe diff <before> <after>                   the lines that differ between two snapshots
//   probe read <product> <CC/II> <size> [args]    one read: class and id, data size, arguments, all in hexadecimal
//   probe same <product> <CC/II> <size> [args]    what a write of the value already there would send; add --write to
//                                                 send it, then read it back and compare
//
// <product> is the product id in hexadecimal, as `list` shows it. Every command but `same --write` only reads.
// --interface <n> and --transaction <hex> skip the search `find` does. A snapshot leaves the serial number out.
use std::collections::BTreeMap;
use std::process::ExitCode;

use myelin_core::command::Command;
use myelin_core::error::Error;
use myelin_core::features::identity;
use myelin_core::report::Status;
use myelin_core::transport::{self, Exchange, HidTransport, Link};

type Result<T> = std::result::Result<T, String>;

const RAZER: u16 = 0x1532;
/// The transaction ids Razer's mice are known to use, this project's own mouse's first.
const TRANSACTIONS: [u8; 4] = [0x1F, 0x3F, 0xFF, 0x08];
/// How a read is asked until it answers: its data size and arguments. The verified mouse answers alike whatever the size;
/// the second is the largest known command's, for one that might not. Some reads want the store and the light, or the
/// store and the stage: `01 01`.
const FORMS: [(u8, &[u8]); 3] = [(0x01, &[]), (0x26, &[]), (0x03, &[0x01, 0x01])];
const SERIAL: (u8, u8) = (0x00, 0x82);
const INVENTORY: Command = Command::new(0x02, 0x84, 0x10);
const MAPPING: Command = Command::new(0x02, 0x8C, 0x0A);
/// Writes never sent, and why.
const REFUSED: [(u8, u8, &str); 5] = [
    (0x00, 0x01, "firmware"),
    (0x00, 0x02, "the serial number"),
    (0x00, 0x04, "device mode: driver mode stops buttons working"),
    (0x02, 0x0C, "a mapping reads back a shorter length than it must be written with (docs/PROTOCOL.md)"),
    (0x02, 0x0D, "a mapping reads back a shorter length than it must be written with (docs/PROTOCOL.md)"),
];

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    match run(&mut args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("{reason}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &mut Vec<String>) -> Result<()> {
    let write = args.iter().position(|a| a == "--write").map(|at| args.remove(at)).is_some();
    let interface = option(args, "--interface")?.map(|v| v.parse::<i32>().map_err(|e| e.to_string())).transpose()?;
    let transaction = option(args, "--transaction")?.map(|v| byte(&v)).transpose()?;
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let open = |product: &str| connect(product, interface, transaction);
    match words.as_slice() {
        ["list"] => list(),
        ["find", product] => open(product).map(|_| ()),
        ["snapshot", product, file] => {
            let mut link = open(product)?;
            let text = snapshot(&mut link)?;
            std::fs::write(file, &text).map_err(|e| format!("{file}: {e}"))?;
            println!("{} lines in {file}", lines(&text).len());
            Ok(())
        }
        ["diff", before, after] => {
            let load = |file: &str| std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"));
            let changed = diff(&load(before)?, &load(after)?);
            if changed.is_empty() {
                println!("nothing differs");
            }
            for (name, was, is) in changed {
                println!("{name}\n  before  {was}\n  after   {is}");
            }
            Ok(())
        }
        ["read", product, command, size, rest @ ..] => {
            let (command, payload) = (parse_command(command, size)?, bytes(rest)?);
            if !command.is_read() {
                return Err(format!("{command} is a write: a read's id is 80 or higher"));
            }
            let answer = open(product)?.exchange(command, &payload).map_err(|e| e.to_string())?;
            println!("{command}  size {:02X}  {}", answer.command().size, spaced(shown(command, answer.args())));
            Ok(())
        }
        ["same", product, command, size, rest @ ..] => {
            let (command, payload) = (parse_command(command, size)?, bytes(rest)?);
            same(&mut open(product)?, command, &payload, write)
        }
        _ => {
            Err("usage: probe list | find | snapshot | diff | read | same (the top of src/main.rs explains each)"
                .into())
        }
    }
}

fn list() -> Result<()> {
    let api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
    let mut any = false;
    for d in api.device_list().filter(|d| d.vendor_id() == RAZER) {
        any = true;
        println!(
            "product {:04X}  interface {}  usage {:04X}/{:04X}  {}",
            d.product_id(),
            d.interface_number(),
            d.usage_page(),
            d.usage(),
            d.product_string().unwrap_or("(no name)")
        );
    }
    if any {
        Ok(())
    } else {
        Err("no Razer device is attached".into())
    }
}

/// Opens the interface that answers the firmware read, trying each interface with each transaction id.
fn connect(product: &str, interface: Option<i32>, transaction: Option<u8>) -> Result<Link> {
    let product = u16::from_str_radix(product.trim_start_matches("0x"), 16).map_err(|e| format!("{product}: {e}"))?;
    let found = transport::candidates(RAZER).map_err(|e| e.to_string())?;
    let mut tried = Vec::new();
    let transactions = transaction.map_or_else(|| TRANSACTIONS.to_vec(), |t| vec![t]);
    for candidate in found.iter().filter(|c| c.product_id == product && interface.is_none_or(|i| c.interface == i)) {
        for &id in &transactions {
            let name = format!("interface {} transaction {id:02X}", candidate.interface);
            let hid = match HidTransport::open(candidate) {
                Ok(hid) => hid,
                Err(error) => {
                    tried.push(format!("  {name}: {error}"));
                    break;
                }
            };
            let mut link = Link::new(Box::new(hid), id);
            match link.exchange(identity::FIRMWARE, &[]) {
                Ok(answer) => {
                    println!("{name}: firmware {}.{}", answer.args()[0], answer.args()[1]);
                    return Ok(link);
                }
                Err(error) => tried.push(format!("  {name}: {error}")),
            }
        }
    }
    if tried.is_empty() {
        return Err(format!("no Razer device {product:04X} is attached (probe list shows what is)"));
    }
    Err(format!("nothing answered the firmware read; move the mouse and try again\n{}", tried.join("\n")))
}

/// Every read of classes 00 to 0F, ids 80 to 8F, that answers, then every control's mapping on both layers.
fn snapshot(link: &mut Link) -> Result<String> {
    let mut out = String::from("# Every read this mouse answers. The serial number is left out.\n");
    for class in 0x00..=0x0F {
        eprintln!("class {class:02X} of 0F");
        for id in 0x80..=0x8F {
            out += &sweep(link, class, id)?;
        }
    }
    eprintln!("the buttons");
    if let Some(inventory) = ask(link, INVENTORY, &[])?.answer() {
        let count = usize::from(inventory[0]).min(inventory.len() - 1);
        for layer in [0, 1] {
            for &control in &inventory[1..=count] {
                if let Some(args) = ask(link, MAPPING, &[1, control, layer])?.answer() {
                    out += &format!("control {control:02X} layer {layer}  {}\n", spaced(&args[..10]));
                }
            }
        }
    }
    Ok(out)
}

/// One read's line, or nothing. "Not supported" settles it at once. "Failed" may mean the read wants arguments, but the
/// verified mouse also says it to ids it does not know in some classes (04, 05, 0B, 0F), so such a read is left out.
fn sweep(link: &mut Link, class: u8, id: u8) -> Result<String> {
    for (size, with) in FORMS {
        let command = Command::new(class, id, size);
        match ask(link, command, with)? {
            Said::Answer(args) => {
                let asked = if with.is_empty() { String::new() } else { format!(" with {}", spaced(with)) };
                return Ok(format!("{command} size {size:02X}{asked}  {}\n", spaced(shown(command, &args))));
            }
            Said::Unknown => break,
            Said::Failed => {}
        }
    }
    Ok(String::new())
}

enum Said {
    Answer(Vec<u8>),
    /// The mouse does not know the command.
    Unknown,
    /// It will not answer it asked like this.
    Failed,
}

impl Said {
    fn answer(self) -> Option<Vec<u8>> {
        match self {
            Self::Answer(args) => Some(args),
            Self::Unknown | Self::Failed => None,
        }
    }
}

/// Asks one read. Stops when the mouse itself is gone.
fn ask(link: &mut Link, command: Command, args: &[u8]) -> Result<Said> {
    match link.exchange(command, args) {
        Ok(answer) => Ok(Said::Answer(answer.args().to_vec())),
        Err(Error::Refused { status: Status::NotSupported, .. }) => Ok(Said::Unknown),
        Err(Error::Refused { status: Status::Failed, .. }) => Ok(Said::Failed),
        Err(error) => match link.exchange(identity::FIRMWARE, &[]) {
            Ok(_) => Ok(Said::Failed),
            Err(_) => Err(format!("{command}: {error}; the mouse stopped answering, so nothing was saved")),
        },
    }
}

/// Proves a write command exists by sending it the value the mouse already holds.
fn same(link: &mut Link, command: Command, args: &[u8], write: bool) -> Result<()> {
    let read = Command::new(command.class, command.id | 0x80, command.size);
    let target = Command::new(command.class, command.id & 0x7F, command.size);
    if let Some((_, _, why)) = REFUSED.iter().find(|(class, id, _)| (*class, *id) == (target.class, target.id)) {
        return Err(format!("{target} is never sent: {why}"));
    }
    let size = usize::from(command.size);
    if size == 0 || size > myelin_core::report::ARGS_LEN {
        return Err(format!("{size} is not a data size to write back"));
    }
    let before = link.exchange(read, args).map_err(|e| format!("{read}: {e}"))?.args()[..size].to_vec();
    println!("{read} holds       {}", spaced(&before));
    if !write {
        println!("{target} would send  {}\nnothing was written; add --write to send it", spaced(&before));
        return Ok(());
    }
    let status = link.exchange(target, &before).map_err(|e| format!("{target}: {e}"))?.status();
    println!("{target} answered    {status:?}");
    let after = link.exchange(read, args).map_err(|e| format!("{read}: {e}"))?.args()[..size].to_vec();
    println!("{read} holds now   {}", spaced(&after));
    if before == after {
        Ok(())
    } else {
        Err("THE VALUE CHANGED: the write takes its arguments in another form than the read gives them".into())
    }
}

/// Snapshot lines by name: what a line holds follows its first double space.
fn lines(text: &str) -> BTreeMap<&str, &str> {
    text.lines().filter(|line| !line.starts_with('#')).filter_map(|line| line.split_once("  ")).collect()
}

fn diff(before: &str, after: &str) -> Vec<(String, String, String)> {
    let (a, b) = (lines(before), lines(after));
    let mut names: Vec<&str> = a.keys().chain(b.keys()).copied().collect();
    names.sort_unstable();
    names.dedup();
    let value = |map: &BTreeMap<&str, &str>, name: &str| map.get(name).copied().unwrap_or("(no answer)").to_owned();
    names
        .into_iter()
        .filter(|name| a.get(name) != b.get(name))
        .map(|name| (name.to_owned(), value(&a, name), value(&b, name)))
        .collect()
}

/// An answer's arguments without the zeros at its end; never the serial number, as snapshots get shared.
fn shown(command: Command, args: &[u8]) -> &[u8] {
    if (command.class, command.id) == SERIAL {
        return &[];
    }
    let end = args.iter().rposition(|b| *b != 0).map_or(1, |at| at + 1);
    &args[..end.min(args.len())]
}

fn spaced(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "(left out)".into();
    }
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

fn parse_command(command: &str, size: &str) -> Result<Command> {
    let (class, id) = command.split_once('/').ok_or_else(|| format!("{command}: write it as class/id, like 04/85"))?;
    Ok(Command::new(byte(class)?, byte(id)?, byte(size)?))
}

fn byte(text: &str) -> Result<u8> {
    u8::from_str_radix(text.trim_start_matches("0x"), 16).map_err(|e| format!("{text}: {e}"))
}

fn bytes(words: &[&str]) -> Result<Vec<u8>> {
    words.iter().map(|word| byte(word)).collect()
}

fn option(args: &mut Vec<String>, name: &str) -> Result<Option<String>> {
    let Some(at) = args.iter().position(|a| a == name) else { return Ok(None) };
    args.remove(at);
    if at < args.len() {
        Ok(Some(args.remove(at)))
    } else {
        Err(format!("{name} needs a value"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diff_names_what_changed_and_what_appeared() {
        let before = "# a note\n00/85 size 01  01\n04/85 size 07  01 06 40\n";
        let after = "# another note\n00/85 size 01  02\n04/85 size 07  01 06 40\n0F/80 size 03  01\n";
        let changed = diff(before, after);
        assert_eq!(changed.len(), 2);
        assert_eq!(changed[0], ("00/85 size 01".into(), "01".into(), "02".into()));
        assert_eq!(changed[1].1, "(no answer)");
    }

    #[test]
    fn the_serial_number_is_never_shown() {
        assert_eq!(spaced(shown(Command::new(0x00, 0x82, 0x16), b"PM1234")), "(left out)");
        assert_eq!(spaced(shown(Command::new(0x07, 0x80, 0x02), &[0, 0x66, 0, 0])), "00 66");
        assert_eq!(spaced(shown(Command::new(0x07, 0x80, 0x02), &[0, 0, 0])), "00");
    }

    #[test]
    fn commands_are_written_as_the_protocol_document_writes_them() {
        assert_eq!(parse_command("0F/84", "03"), Ok(Command::new(0x0F, 0x84, 0x03)));
        assert!(parse_command("0F84", "03").is_err());
    }
}
