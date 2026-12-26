//! Finds what stands in the window by its role and its name, as a screen reader is told them, and does with it what a
//! person does.
//!
//! ```ignore
//! let app = App::on(&home, "Lighting");
//! app.group("Effect").choose("Spectrum");
//! app.message("Wheel light set to Spectrum").button("Undo").click();
//! ```
//!
//! What is asked for is waited for. If it does not come, the test fails with what is there instead.

use std::cell::Cell;
use std::fmt;
use std::time::Instant;

use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_RETURN, VK_TAB};
use windows::Win32::UI::WindowsAndMessaging::{
    SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP, WM_CHAR, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_VSCROLL,
};

use super::menu::Menu;
use super::*;

thread_local! {
    /// So long something may take to come.
    static PATIENCE: Cell<Duration> = const { Cell::new(Duration::from_secs(10)) };
}

/// From now on this test waits only so long for a part, where it is about one that never comes.
pub fn wait_only(so_long: Duration) {
    PATIENCE.set(so_long);
}

/// Something in the main window or on its page. It stays the same one when its name or its place changes, and
/// everything it is asked is asked of the program anew.
#[derive(Clone)]
pub struct Part<'a> {
    app: &'a App,
    window: String,
    id: String,
    /// How it was found.
    called: String,
}

impl fmt::Debug for Part<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.called)
    }
}

fn words<'j>(part: &'j Json, which: &str) -> &'j str {
    part[which].as_str().unwrap_or("")
}

/// How a failure names it.
fn called(part: &Json) -> String {
    let grey = if part["enabled"] == true { "" } else { ", grey" };
    format!("{} {:?}{grey}", words(part, "role"), words(part, "name"))
}

fn list(parts: &[Json]) -> String {
    parts.iter().map(|part| format!("\n  {}", called(part))).collect()
}

impl App {
    /// The program with this screen open, as somebody comes to it from Overview.
    #[track_caller]
    pub fn on(home: &Home, screen: &str) -> Self {
        Self::on_outside(home, screen, "")
    }

    /// The same with another mouse or another Windows around it, in the words of the host's `steer`.
    #[track_caller]
    pub fn on_outside(home: &Home, screen: &str, outside: &str) -> Self {
        let app = Self::of(start_this(Path::new(program()), home, &["--quiet"], outside));
        until_so("the mouse is read", || app.is_read());
        app.settle();
        app.go_to(screen);
        app
    }

    /// Opens a screen with its row in the list.
    #[track_caller]
    pub fn go_to(&self, screen: &str) {
        self.list("Screens").choose(screen);
        until_so("the screen", || self.state()["screen"] == screen);
    }

    /// Everything there is now for a person: nothing that is only drawn.
    #[track_caller]
    pub fn parts(&self) -> Vec<Json> {
        let Json::Array(mut parts) = self.asks("parts") else { panic!("no list of parts") };
        parts.retain(|part| part["told"] == true);
        parts
    }

    /// The only one that `fits`, as soon as it is there.
    #[track_caller]
    fn find(&self, wanted: &str, fits: impl Fn(&Json) -> bool) -> Part<'_> {
        let end = Instant::now() + PATIENCE.get();
        loop {
            let parts = self.parts();
            let found: Vec<Json> = parts.iter().filter(|part| fits(part)).cloned().collect();
            match found.as_slice() {
                [part] => {
                    let (window, id) = (words(part, "window").into(), words(part, "id").into());
                    return Part { app: self, window, id, called: wanted.into() };
                }
                [] => assert!(Instant::now() < end, "there is no {wanted}, but{}", list(&parts)),
                several => panic!("{wanted} is not the only one:{}", list(several)),
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[track_caller]
    pub fn part(&self, role: &str, name: &str) -> Part<'_> {
        self.find(&format!("{role} {name:?}"), |part| part["role"] == role && part["name"] == name)
    }

    /// Whether it is there at this moment, however often.
    #[track_caller]
    pub fn has(&self, role: &str, name: &str) -> bool {
        self.parts().iter().any(|part| part["role"] == role && part["name"] == name)
    }

    #[track_caller]
    pub fn button(&self, name: &str) -> Part<'_> {
        self.part("button", name)
    }

    /// A button that opens a menu.
    #[track_caller]
    pub fn drop_down(&self, name: &str) -> Part<'_> {
        self.part("drop", name)
    }

    #[track_caller]
    pub fn link(&self, name: &str) -> Part<'_> {
        self.part("link", name)
    }

    #[track_caller]
    pub fn check(&self, name: &str) -> Part<'_> {
        self.part("check", name)
    }

    #[track_caller]
    pub fn slider(&self, name: &str) -> Part<'_> {
        self.part("slider", name)
    }

    #[track_caller]
    pub fn field(&self, name: &str) -> Part<'_> {
        self.part("field", name)
    }

    #[track_caller]
    pub fn recorder(&self, name: &str) -> Part<'_> {
        self.part("recorder", name)
    }

    /// Choices of which one is chosen. See [`Part::choose`] and [`Part::chosen`].
    #[track_caller]
    pub fn group(&self, name: &str) -> Part<'_> {
        self.part("group", name)
    }

    #[track_caller]
    pub fn list(&self, name: &str) -> Part<'_> {
        self.part("list", name)
    }

    /// Whether a text stands there.
    #[track_caller]
    pub fn says(&self, text: &str) -> bool {
        self.has("words", text)
    }

    /// A message with exactly this text, above the page or on it. Its buttons are found with [`Part::button`].
    #[track_caller]
    pub fn message(&self, text: &str) -> Part<'_> {
        self.part("note", text)
    }

    /// Every message that stands there.
    #[track_caller]
    pub fn messages(&self) -> Vec<String> {
        let parts = self.parts();
        parts.iter().filter(|part| part["role"] == "note").map(|part| words(part, "name").into()).collect()
    }

    /// Waits until the mouse holds these bytes: `until_mouse_holds("07/83", "0258")`.
    #[track_caller]
    pub fn until_mouse_holds(&self, value: &str, bytes: &str) {
        let end = Instant::now() + PATIENCE.get();
        loop {
            let holds = self.steer(&format!("holds {value}"));
            if holds == bytes {
                return;
            }
            assert!(Instant::now() < end, "{value} is {holds} in the mouse, not {bytes}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Does this, waits until nothing is being written any more, and gives every write that reached the mouse, with
    /// its bytes: `["07/03 0258"]`. Empty when nothing was sent.
    #[track_caller]
    pub fn writes(&self, act: impl FnOnce()) -> Vec<String> {
        self.steer("exchanges");
        act();
        self.settle();
        until_so("everything is written", || self.state()["writing"].as_object().is_some_and(|all| all.is_empty()));
        let sent: Vec<(String, String, Json)> =
            serde_json::from_str(&self.steer("exchanges")).expect("command, bytes, answer");
        // The highest bit of a command says that it reads.
        let reads = |command: &str| {
            let number = command.split_once('/').and_then(|(_, number)| u8::from_str_radix(number, 16).ok());
            number.unwrap_or_else(|| panic!("no command: {command}")) & 0x80 != 0
        };
        sent.into_iter()
            .filter(|(command, ..)| !reads(command))
            .map(|(command, bytes, _)| format!("{command} {bytes}"))
            .collect()
    }
}

impl<'a> Part<'a> {
    /// All the program tells of it; the words are those of `src/frame/asked.rs`.
    #[track_caller]
    pub fn told(&self) -> Json {
        let parts = self.app.parts();
        let found = parts.iter().find(|part| part["id"] == self.id.as_str() && part["window"] == self.window.as_str());
        found.cloned().unwrap_or_else(|| panic!("{self:?} is gone; there are{}", list(&parts)))
    }

    pub fn is_there(&self) -> bool {
        self.app.parts().iter().any(|part| part["id"] == self.id.as_str() && part["window"] == self.window.as_str())
    }

    #[track_caller]
    pub fn name(&self) -> String {
        words(&self.told(), "name").into()
    }

    /// The text behind "?", or why it is grey.
    #[track_caller]
    pub fn help(&self) -> String {
        words(&self.told(), "help").into()
    }

    #[track_caller]
    pub fn is_grey(&self) -> bool {
        self.told()["enabled"] != true
    }

    #[track_caller]
    pub fn has_keyboard(&self) -> bool {
        self.told()["keyboard"] == true
    }

    #[track_caller]
    fn is(&self, what: &str) -> bool {
        self.told()[what].as_bool().unwrap_or_else(|| panic!("{self:?} is nothing that can be {what}"))
    }

    #[track_caller]
    pub fn is_ticked(&self) -> bool {
        self.is("ticked")
    }

    #[track_caller]
    pub fn is_chosen(&self) -> bool {
        self.is("chosen")
    }

    #[track_caller]
    pub fn is_open(&self) -> bool {
        self.is("open")
    }

    /// Where a slider stands.
    #[track_caller]
    pub fn number(&self) -> f64 {
        self.told()["number"]["at"].as_f64().unwrap_or_else(|| panic!("{self:?} has no number"))
    }

    /// What stands in a field at this moment, also what is only typed so far; of anything else its value in words.
    #[track_caller]
    pub fn text(&self) -> String {
        let told = self.told();
        let field = told["field"].as_u64().map(|window| text(HWND(window as *mut _)));
        field.unwrap_or_else(|| words(&told, "value").into())
    }

    // --- What is in it

    #[track_caller]
    fn inside(&self, wanted: &str, fits: impl Fn(&Json) -> bool) -> Part<'a> {
        let within = |part: &Json| part["parent"] == self.id.as_str() && part["window"] == self.window.as_str();
        self.app.find(&format!("{wanted} in {self:?}"), |part| within(part) && fits(part))
    }

    /// A button of a message.
    #[track_caller]
    pub fn button(&self, name: &str) -> Part<'a> {
        self.inside(&format!("button {name:?}"), |part| part["role"] == "button" && part["name"] == name)
    }

    /// One of the choices of a group, or a row of a list.
    #[track_caller]
    pub fn choice(&self, name: &str) -> Part<'a> {
        self.inside(&format!("choice {name:?}"), |part| part["chosen"].is_boolean() && part["name"] == name)
    }

    /// The same by how its name begins, where the rest tells what changes: `"Top button: "`.
    #[track_caller]
    pub fn choice_beginning(&self, with: &str) -> Part<'a> {
        let begins = |part: &Json| part["chosen"].is_boolean() && words(part, "name").starts_with(with);
        self.inside(&format!("choice {with:?}..."), begins)
    }

    #[track_caller]
    fn members(&self) -> Vec<Json> {
        self.told();
        let mut parts = self.app.parts();
        parts.retain(|part| {
            part["parent"] == self.id.as_str() && part["window"] == self.window.as_str() && part["chosen"].is_boolean()
        });
        parts
    }

    /// Every choice, in order.
    #[track_caller]
    pub fn choices(&self) -> Vec<String> {
        self.members().iter().map(|part| words(part, "name").into()).collect()
    }

    /// The name of the one that is chosen.
    #[track_caller]
    pub fn chosen(&self) -> Option<String> {
        let members = self.members();
        assert!(!members.is_empty(), "{self:?} has no choices");
        let chosen: Vec<&Json> = members.iter().filter(|part| part["chosen"] == true).collect();
        assert!(chosen.len() < 2, "in {self:?} more than one is chosen: {chosen:#?}");
        chosen.first().map(|part| words(part, "name").into())
    }

    #[track_caller]
    pub fn choose(&self, name: &str) {
        self.choice(name).click();
    }

    // --- What a person does with it

    /// The window it is in.
    pub fn owner(&self) -> HWND {
        if self.window == "main" {
            self.app.window
        } else {
            self.app.page()
        }
    }

    /// Its left, top, right and bottom in the window it is in, once it was scrolled into sight.
    #[track_caller]
    pub fn corners(&self) -> [i32; 4] {
        let window = inside(self.owner());
        let high = window.bottom - window.top;
        for _ in 0..50 {
            let told = self.told();
            let place = |i: usize, from: i32| told["place"][i].as_i64().expect("a place") as i32 - from;
            let r = [place(0, window.left), place(1, window.top), place(2, window.left), place(3, window.top)];
            // What is higher than the page is in sight when its middle is.
            let (top, bottom) = if r[3] - r[1] > high { ((r[1] + r[3]) / 2, (r[1] + r[3]) / 2) } else { (r[1], r[3]) };
            if self.window == "main" || (top >= 0 && bottom <= high) {
                return r;
            }
            // What lies across an edge is only a few lines away; a whole page would lead past it.
            let way = match (top < 0, bottom > 0 && top < high) {
                (true, true) => SB_LINEUP,
                (false, true) => SB_LINEDOWN,
                (true, false) => SB_PAGEUP,
                (false, false) => SB_PAGEDOWN,
            };
            send(self.owner(), WM_VSCROLL, way.0 as usize, 0);
            self.app.settle();
        }
        panic!("{self:?} never comes into sight");
    }

    #[track_caller]
    fn middle(&self) -> (i32, i32) {
        let [left, top, right, bottom] = self.corners();
        ((left + right) / 2, (top + bottom) / 2)
    }

    #[track_caller]
    fn usable(&self) {
        assert!(!self.is_grey(), "{self:?} is grey. To show that a press does nothing there is click_though_grey()");
    }

    /// Presses it and lets go. A recorder has the keyboard then.
    #[track_caller]
    pub fn click(&self) {
        self.usable();
        // Asked before, as a press can take the button away with it.
        let records = self.told()["role"] == "recorder";
        self.click_though_grey();
        if records {
            until_so("the keyboard is in the recorder", || self.has_keyboard());
        }
    }

    #[track_caller]
    pub fn click_though_grey(&self) {
        let (x, y) = self.middle();
        self.app.click(self.owner(), x, y);
    }

    /// The pointer goes there and stays.
    #[track_caller]
    pub fn point_at(&self) {
        let (x, y) = self.middle();
        self.app.pretend(Pretend::Pointer(self.window != "main", x, y));
    }

    /// Goes there with `Tab`, and inside a group on with the arrow.
    #[track_caller]
    pub fn focus(&self) {
        self.usable();
        let told = self.told();
        let is_member = told["chosen"].is_boolean();
        // Where the arrows choose at once, going there would do more than it says.
        assert!(
            told["stop"] == true || (is_member && told["role"] != "row"),
            "{self:?} is no stop of Tab, and an arrow would choose it at once"
        );
        let most = self.app.parts().len();
        let mut keys = 0;
        while !self.has_keyboard() {
            assert!(keys <= 2 * most, "the keyboard never comes to {self:?}");
            let parts = self.app.parts();
            let near = is_member && parts.iter().any(|p| p["keyboard"] == true && p["parent"] == told["parent"]);
            self.app.press(if near { VK_DOWN } else { VK_TAB }, &[]);
            keys += 1;
        }
    }

    /// Takes the knob of a slider, moves it until it stands at this number and lets go. Fails when no place on the
    /// line gives this number.
    #[track_caller]
    pub fn drag_to(&self, to: f64) {
        self.usable();
        let [left, top, right, bottom] = self.corners();
        let (page, y) = (self.owner(), (top + bottom) / 2);
        self.app.down(page, (left + right) / 2, y);
        let (mut low, mut high) = (left, right);
        while low <= high {
            let x = (low + high) / 2;
            self.app.pretend(Pretend::Pointer(self.window != "main", x, y));
            let at = self.number();
            if at == to {
                return self.app.up(page, x, y);
            } else if at < to {
                low = x + 1;
            } else {
                high = x - 1;
            }
        }
        panic!("no place on the line of {self:?} gives {to}; the nearest is {}. Type it, or use keys", self.number());
    }

    /// Replaces what stands in a field, and leaves the keyboard in it. Nothing is taken yet.
    #[track_caller]
    pub fn type_text(&self, to: &str) {
        const EM_SETSEL: u32 = 0x00B1;
        self.usable();
        self.corners();
        let field = self.told()["field"].as_u64().unwrap_or_else(|| panic!("{self:?} is no field"));
        let window = HWND(field as *mut _);
        let r = inside(window);
        let (x, y) = ((r.right - r.left) / 2, (r.bottom - r.top) / 2);
        self.app.click(window, x, y);
        until_so(&format!("the keyboard is in {self:?}"), || self.app.focus() == Some(window));
        // Posted as the click was: what is sent comes before it when the program is slow, and the click takes the
        // selection away again.
        post(window, EM_SETSEL, 0, -1);
        if to.is_empty() {
            post(window, WM_CHAR, 0x08, 1);
        }
        for unit in to.encode_utf16() {
            post(window, WM_CHAR, unit as usize, 1);
        }
        self.app.settle();
        let end = Instant::now() + patience();
        while self.text() != to {
            assert!(Instant::now() < end, "typed {to:?} in {self:?}, and {:?} stands there", self.text());
            thread::sleep(Duration::from_millis(3));
        }
    }

    /// Types it and presses `Enter`.
    #[track_caller]
    pub fn enter(&self, to: &str) {
        self.type_text(to);
        self.app.press(VK_RETURN, &[]);
    }

    /// Opens the menu of a button.
    #[track_caller]
    pub fn menu(&self) -> Menu<'a> {
        self.usable();
        let (x, y) = self.middle();
        // The menu is there on the press, and gets everything after it.
        post(self.owner(), WM_LBUTTONDOWN, 1, at(x, y));
        let menu = Menu::opened(self.app);
        post(self.owner(), WM_LBUTTONUP, 0, at(x, y));
        self.app.settle();
        menu
    }
}
