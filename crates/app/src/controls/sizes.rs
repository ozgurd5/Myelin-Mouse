//! Every size of the controls, in units of 1/96 inch: those of `design/README.md`. The scale of the window makes pixels
//! of them.

/// Of the lines of a text.
pub const LINE: i32 = 18;
pub const HEADING: i32 = 28;
/// Between two sections of a page, and below the last one.
pub const SECTION: i32 = 16;
pub const LAST: i32 = 8;
/// Button, field, drop-down, swatch, slider.
pub const CONTROL: i32 = 28;
/// Beside the word of a button.
pub const PADDING: i32 = 10;
/// Row of a list, radio button, check box, and the box of the last two.
pub const ROW: i32 = 26;
pub const BOX: i32 = 16;
/// Between a box or a sign and its word.
pub const GAP: i32 = 8;
/// A button that is a sign.
pub const SIGN: (i32, i32) = (32, 30);
/// "?" and the area it is pressed in.
pub const HELP: i32 = 18;
pub const HELP_AREA: i32 = 24;
pub const LINK: i32 = 24;
/// A row of choices with one line in each.
pub const LOW_CHOICE: i32 = 32;
/// Half of a slider's knob, and its line.
pub const KNOB: (i32, i32) = (5, 10);
pub const RAIL: i32 = 4;
pub const HUE_RAIL: i32 = 12;
/// The strip in the accent beside what is chosen, and beside a message.
pub const STRIP: i32 = 3;
/// The line at the lower edge of a confirmation, as long as what is left of its time.
pub const TIME_LINE: i32 = 3;
/// The frame around what has the keyboard, and how far outside of the control it begins.
pub const RING: (i32, i32) = (2, 1);
pub const BATTERY: (i32, i32) = (64, 12);
pub const LARGE_BATTERY: (i32, i32) = (180, 16);
pub const WHEEL: (i32, i32) = (26, 44);
/// The label of a control of the mouse, and how high the drawing is below the top of the lowest one.
pub const LABEL: i32 = 160;
pub const LABELS: i32 = 58;
/// What records a key: room for two lines.
pub const RECORDER: i32 = 48;
/// A number box, and the unit behind it.
pub const NUMBER: i32 = 72;
pub const UNIT: i32 = 28;
/// The explanation behind "?": as wide as this at most, and what is free around its text.
pub const EXPLANATION: i32 = 380;
pub const AROUND: (i32, i32) = (11, 8);
