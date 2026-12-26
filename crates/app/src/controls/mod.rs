//! What a person can use, drawn by the program itself: what there is (`node`), how a page is laid out (`ui`, `note`),
//! the numbers of a slider (`range`), several of which one is chosen (`group`), what pointer and keyboard do to it all
//! (`surface`), how it looks (`paint`, `sizes`), and the drawing of the mouse (`drawing`).

pub mod drawing;
pub mod group;
pub mod mouse;
pub mod node;
pub mod note;
pub mod paint;
pub mod range;
pub mod recorder;
pub mod sizes;
pub mod surface;
pub mod ui;
