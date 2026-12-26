//! The real pointer and the real keyboard, for `seen.rs` alone: on the visible screen, and only on what is the
//! program's own.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetSystemMetrics, WindowFromPoint, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WHEEL_DELTA,
};

use super::parts::Part;
use super::*;

pub const SOMEBODY: &str = "somebody moved the mouse";

pub struct Hand<'a> {
    pub app: &'a App,
    /// Where it left the pointer.
    last: Cell<POINT>,
    /// Everything that somebody could use where it has been, and what of that it has used.
    met: RefCell<BTreeSet<String>>,
    tried: RefCell<BTreeSet<String>>,
}

pub fn pointer() -> POINT {
    let mut p = POINT::default();
    // SAFETY: the place is written to and lives here.
    unsafe { GetCursorPos(&mut p) }.expect("the pointer");
    p
}

pub fn mouse(p: POINT, what: MOUSE_EVENT_FLAGS, data: i32) {
    // SAFETY: no parameters but numbers, and the structure lives until the call returns.
    unsafe {
        let metric = |which| GetSystemMetrics(which);
        let (left, top) = (metric(SM_XVIRTUALSCREEN), metric(SM_YVIRTUALSCREEN));
        let (wide, high) = (metric(SM_CXVIRTUALSCREEN), metric(SM_CYVIRTUALSCREEN));
        let part = |of: i32, whole: i32| ((i64::from(of) * 65536 + i64::from(whole) / 2) / i64::from(whole)) as i32;
        let input = MOUSEINPUT {
            dx: part(p.x - left, wide),
            dy: part(p.y - top, high),
            mouseData: data as u32,
            dwFlags: what | MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            ..Default::default()
        };
        SendInput(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: input } }], size_of::<INPUT>() as i32);
    }
}

/// Places on the keyboard, as it tells them; those from `0xE000` on are the ones that came later, with a sign before.
pub const CTRL: u16 = 0x1D;
pub const SHIFT: u16 = 0x2A;
pub const ALT_GR: u16 = 0xE038;
pub const WIN: u16 = 0xE05B;
pub const NUM_LOCK: u16 = 0xE045;

/// One stroke, as every keyboard tells it.
fn stroke(place: u16, down: bool) {
    let mut flags = KEYEVENTF_SCANCODE;
    if place >= 0xE000 {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    given(KEYBDINPUT { wScan: place & 0xFF, dwFlags: flags, ..Default::default() });
}

fn given(input: KEYBDINPUT) {
    let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: input } };
    // SAFETY: the structure lives until the call returns.
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

/// Where this key is on the keyboard that is set in Windows.
fn place_of(key: VIRTUAL_KEY) -> u16 {
    let later = [VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_DELETE, VK_INSERT];
    // SAFETY: only numbers are passed.
    let place = unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) } as u16;
    place | if later.contains(&key) { 0xE000 } else { 0 }
}

/// Whether Num Lock is on. A thread learns that when it first asks and then only from its own messages.
pub fn num_lock() -> bool {
    // SAFETY: only a number is passed.
    thread::spawn(|| unsafe { GetKeyState(i32::from(VK_NUMLOCK.0)) } & 1 != 0).join().expect("an answer")
}

fn a_while(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

impl<'a> Hand<'a> {
    pub fn of(app: &'a App) -> Self {
        Self { app, last: pointer().into(), met: RefCell::default(), tried: RefCell::default() }
    }

    pub fn undisturbed_now(&self) -> bool {
        let (now, last) = (pointer(), self.last.get());
        (now.x - last.x).abs() <= 2 && (now.y - last.y).abs() <= 2
    }

    #[track_caller]
    fn undisturbed(&self) {
        assert!(self.undisturbed_now(), "{SOMEBODY}");
    }

    /// Lets go of the button after a failure, and goes on from where the pointer is.
    pub fn lets_go(&self) {
        mouse(pointer(), MOUSEEVENTF_LEFTUP, 0);
        self.last.set(pointer());
    }

    /// Goes there as a hand does, over what lies between.
    #[track_caller]
    pub fn go(&self, (x, y): (i32, i32)) {
        self.undisturbed();
        let from = pointer();
        for step in 1..=10 {
            let p = POINT { x: from.x + (x - from.x) * step / 10, y: from.y + (y - from.y) * step / 10 };
            mouse(p, Default::default(), 0);
            a_while(8);
        }
        self.last.set(pointer());
    }

    /// Fails when what lies there is not the program's.
    #[track_caller]
    pub fn is_ours(&self, p: POINT) {
        // SAFETY: only numbers are passed, and the number lives here.
        let process = unsafe {
            let mut process = 0;
            GetWindowThreadProcessId(WindowFromPoint(p), Some(&mut process));
            process
        };
        assert_eq!(process, self.app.id(), "another program lies at {}, {}", p.x, p.y);
    }

    /// Presses or lets go where the pointer is.
    #[track_caller]
    pub fn button(&self, down: bool) {
        self.undisturbed();
        if down {
            self.is_ours(pointer());
        }
        mouse(pointer(), if down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP }, 0);
        a_while(50);
    }

    #[track_caller]
    pub fn click(&self, at: (i32, i32)) {
        self.click_to_end(at);
        self.app.settle();
    }

    /// A click after which there may be no program any more that could be asked whether it is done.
    #[track_caller]
    pub fn click_to_end(&self, at: (i32, i32)) {
        self.go(at);
        self.button(true);
        self.button(false);
        a_while(80);
    }

    #[track_caller]
    pub fn right_click(&self) {
        self.undisturbed();
        self.is_ours(pointer());
        mouse(pointer(), MOUSEEVENTF_RIGHTDOWN, 0);
        a_while(50);
        mouse(pointer(), MOUSEEVENTF_RIGHTUP, 0);
    }

    #[track_caller]
    pub fn drag(&self, from: (i32, i32), to: (i32, i32)) {
        self.go(from);
        self.button(true);
        self.go(to);
        self.button(false);
        a_while(100);
    }

    #[track_caller]
    pub fn wheel(&self, by: i32) {
        self.undisturbed();
        self.is_ours(pointer());
        mouse(pointer(), MOUSEEVENTF_WHEEL, by * WHEEL_DELTA as i32);
        a_while(150);
    }

    /// Presses a key by its place, while these are held.
    #[track_caller]
    pub fn places(&self, held: &[u16], place: u16) {
        assert!(self.front().is_some(), "another program is in front");
        held.iter().for_each(|&held| stroke(held, true));
        stroke(place, true);
        stroke(place, false);
        held.iter().rev().for_each(|&held| stroke(held, false));
        a_while(60);
    }

    /// The same for a key by what it means.
    #[track_caller]
    pub fn keys(&self, held: &[VIRTUAL_KEY], key: VIRTUAL_KEY) {
        let held: Vec<u16> = held.iter().map(|&held| place_of(held)).collect();
        self.places(&held, place_of(key));
    }

    /// The one key whose effect outlives the program, so whoever turns it turns it back; every window may have it.
    pub fn switches_num_lock(&self) {
        stroke(NUM_LOCK, true);
        stroke(NUM_LOCK, false);
        a_while(100);
    }

    /// Presses twice as quickly as a hand can.
    #[track_caller]
    pub fn click_twice(&self, at: (i32, i32)) {
        self.go(at);
        for down in [true, false, true, false] {
            self.button(down);
        }
    }

    /// `Pause` comes from no place that can be told so: a keyboard sends three numbers for it, and Windows makes this.
    #[track_caller]
    pub fn pause(&self) {
        assert!(self.front().is_some(), "another program is in front");
        for flags in [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP] {
            given(KEYBDINPUT { wVk: VK_PAUSE, wScan: 0x45, dwFlags: flags, ..Default::default() });
        }
        a_while(60);
    }

    #[track_caller]
    pub fn key(&self, key: VIRTUAL_KEY) {
        self.keys(&[], key);
    }

    /// Types digits and capital letters in the place of what stands in the field that has the keyboard.
    #[track_caller]
    pub fn types(&self, text: &str) {
        self.keys(&[VK_CONTROL], VK_A);
        text.bytes().for_each(|letter| self.key(VIRTUAL_KEY(letter.into())));
    }

    /// The window in front, when it is the program's.
    pub fn front(&self) -> Option<HWND> {
        // SAFETY: the number lives here.
        unsafe {
            let (front, mut process) = (GetForegroundWindow(), 0);
            GetWindowThreadProcessId(front, Some(&mut process));
            (process == self.app.id()).then_some(front)
        }
    }

    /// What a report calls a part: with its screen, and without what changes behind a name.
    fn called(&self, part: &Json) -> String {
        let (role, name) = (part["role"].as_str().unwrap_or(""), part["name"].as_str().unwrap_or(""));
        let short = if part["chosen"].is_boolean() { name.split([':', ',']).next().unwrap_or(name) } else { name };
        format!("{}: {role} {short:?}", self.app.state()["screen"].as_str().unwrap_or("?"))
    }

    /// Takes note of everything here that somebody could use.
    pub fn takes_note(&self) {
        let usable = ["button", "link", "check", "slider", "field", "recorder", "drop", "choice", "option", "row"];
        for part in self.app.parts() {
            let is_used = usable.iter().any(|role| part["role"] == *role) && part["enabled"] == true;
            // The exchanges are as many as there were, and all alike.
            let is_exchange = part["parent"].as_str().is_some_and(|parent| parent.starts_with("log"));
            if is_used && !is_exchange && part["window"] == "page" {
                self.met.borrow_mut().insert(self.called(&part));
            }
        }
    }

    /// What it met and never used.
    pub fn not_tried(&self) -> Vec<String> {
        self.met.borrow().difference(&self.tried.borrow()).cloned().collect()
    }

    /// Where a part lies on the screen, once it is in sight. Whoever asks is about to use it.
    #[track_caller]
    pub fn place(&self, part: &Part) -> RECT {
        self.tried.borrow_mut().insert(self.called(&part.told()));
        let [left, top, right, bottom] = part.corners();
        let window = inside(part.owner());
        RECT {
            left: window.left + left,
            top: window.top + top,
            right: window.left + right,
            bottom: window.top + bottom,
        }
    }

    #[track_caller]
    pub fn on(&self, part: &Part) {
        let r = self.place(part);
        self.go(((r.left + r.right) / 2, (r.top + r.bottom) / 2));
    }

    #[track_caller]
    pub fn press(&self, part: &Part) {
        assert!(!part.is_grey(), "{part:?} is grey");
        self.on(part);
        self.button(true);
        self.button(false);
        a_while(60);
        self.app.settle();
    }
}
