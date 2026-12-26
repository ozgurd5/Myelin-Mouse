//! A command: the class and id that name it, and the data size the report declares.

use serde::Serialize;

/// The "store it in the mouse's memory" selector used by most settings.
pub const VARSTORE: u8 = 0x01;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct Command {
    pub class: u8,
    pub id: u8,
    /// The data size written into the report. For most commands it is the size of the arguments; the lighting effect
    /// declares its own (PROTOCOL.md).
    pub size: u8,
}

impl Command {
    #[must_use]
    pub const fn new(class: u8, id: u8, size: u8) -> Self {
        Self { class, id, size }
    }

    /// Ids with bit 7 set are reads. An unknown read answers "not supported" and changes nothing.
    #[must_use]
    pub const fn is_read(self) -> bool {
        self.id & 0x80 != 0
    }

    /// The same command, whatever data size it declares.
    #[must_use]
    pub const fn same_as(self, other: Self) -> bool {
        self.class == other.class && self.id == other.id
    }
}

impl std::fmt::Display for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02X}/{:02X}", self.class, self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_seven_marks_a_read() {
        assert!(Command::new(0x00, 0x81, 0x02).is_read(), "firmware version is a read");
        assert!(!Command::new(0x00, 0x05, 0x01).is_read(), "report rate set is a write");
    }

    #[test]
    fn the_data_size_does_not_change_which_command_it_is() {
        assert!(Command::new(0x0F, 0x02, 0x06).same_as(Command::new(0x0F, 0x02, 0x09)));
        assert!(!Command::new(0x0F, 0x02, 0x06).same_as(Command::new(0x0F, 0x04, 0x06)));
    }
}
