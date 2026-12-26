//! Draws the pictures of README.md: the program with the recorded mouse, on the desktop that nobody sees.
//! `tools\pictures.ps1` starts this and puts them into `docs`.

mod common;

use std::path::Path;

use common::picture::Picture;
use common::{hidden, program, start_this, until, until_so, App, Home};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_F1;

/// The recorded mouse, with a battery at 78% (a level of 255), a shortcut on a thumb button, and a light that has a color
/// and a speed.
const MOUSE: &str = "battery 199;hold 02/8C:05 02020106000000;hold 0F/82 0500020144D62C000000";

fn main() {
    hidden();
    let home = Home::new();
    // As large as it opens, wherever that would be here.
    home.remember("last_place = 0 0 960 640\n");
    // Without the word for the page that the other tests have in the place of Overview.
    let app = App::of(start_this(Path::new(program()), &home, &["--quiet"], MOUSE));
    until_so("the mouse is read", || app.is_read());
    let keep = |window: HWND, name: &str| {
        app.settle();
        Picture::of(window, true).keep(name);
    };
    for screen in ["Performance", "Buttons", "Lighting", "Power"] {
        app.go_to(screen);
        keep(app.window, &screen.to_lowercase());
    }
    app.go_to("Overview");
    keep(app.window, "screenshot");
    app.press(VK_F1, &[]);
    keep(until("Features", || app.features()), "features");
}
