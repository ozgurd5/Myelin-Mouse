//! What stands instead of a screen while there is no mouse to speak of. It is the same for all of them, so no screen
//! needs a line for it.

use myelin_host::contract::SupportedMouse;
use myelin_host::Connection;

use crate::controls::node::Tone;
use crate::controls::ui::Ui;
use crate::frame::theme::Ink;

/// Above a page whose mouse stopped answering.
pub const LOST: &str =
    "The mouse stopped answering. Checking again every 2 seconds; the values below are the last ones read.";

const WIDE: i32 = 560;
const AGAIN: &str = "Checking again every 2 seconds.";

struct Words {
    sign: char,
    title: &'static str,
    text: &'static str,
    why: Option<&'static str>,
    then: &'static str,
}

/// Lays it out and says so, or leaves the page to the screen.
pub fn lay_out(ui: &mut Ui, connection: Connection, supported: &[SupportedMouse]) -> bool {
    let words = match connection {
        Connection::Ready | Connection::Lost => return false,
        Connection::Looking => {
            looking(ui);
            return true;
        }
        Connection::NoMouse => Words {
            sign: '\u{E88E}',
            title: "No supported mouse found",
            text: "Plug in the receiver, or switch the mouse on.",
            why: None,
            then: "Myelin Mouse notices when it is there.",
        },
        Connection::Asleep => Words {
            sign: '\u{E708}',
            title: "The mouse isn't answering",
            text: "Move it or press a button to wake it.",
            why: None,
            then: AGAIN,
        },
        Connection::SynapseRunning => Words {
            sign: '\u{E769}',
            title: "Razer Synapse is running",
            text: "Myelin Mouse and Synapse use the same channel to the mouse, and their messages mix. Close Synapse, \
                   including its tray icon, and Myelin Mouse carries on.",
            why: Some(
                "Why Myelin Mouse waits: it ignores an answer meant for Synapse, but Synapse could take one of its \
                 answers for its own and write that wrong value back to the mouse, which keeps it after both \
                 programs close. So while Synapse runs, Myelin Mouse sends the mouse nothing.",
            ),
            then: AGAIN,
        },
    };
    ui.gap(56);
    ui.centered(WIDE, |ui| {
        ui.large_sign(words.sign);
        ui.gap(16);
        ui.title(words.title);
        ui.gap(10);
        ui.words(words.text, Tone::Text);
        ui.gap(10);
        if let Some(why) = words.why {
            ui.words(why, Tone::Muted);
            ui.gap(10);
        }
        ui.words(words.then, Tone::Muted);
        if connection == Connection::NoMouse && !supported.is_empty() {
            ui.gap(22);
            ui.words("Supported mice", Tone::Muted);
            for mouse in supported {
                ui.gap(10);
                ui.line(18, |line| {
                    line.words(&mouse.name, Tone::Text);
                    line.gap(8);
                    line.words(&format!("{:04X}:{:04X}", mouse.vendor_id, mouse.product_id), Tone::Muted);
                });
            }
        }
    });
    true
}

/// The outline of a screen without its values.
fn looking(ui: &mut Ui) {
    ui.sentence("Reading the mouse...");
    for high in [150, 90, 90] {
        ui.free(high, |free| {
            let wide = free.width();
            free.fill(0, 0, wide, high, Ink::Bar);
            for (row, part) in [30, 70, 55].into_iter().enumerate() {
                free.fill(18, 18 + row as i32 * 28, (wide - 36) * part / 100, 14, Ink::Hot);
            }
        });
        ui.gap(16);
    }
}
