//! The frame: the hidden window that lives as long as the program, the window with its bar, list, strip and page, the
//! menu, the Features window, and how the program starts and ends.
//!
//! Windows can send a message in the middle of almost every call. So the state is held only while it is changed or
//! read; what has to be done with Windows is done afterwards, and an input that comes while it is held waits its turn.

pub mod ask;
#[cfg(any(feature = "recorded", feature = "dev-faults"))]
pub mod asked;
mod away;
pub mod bar;
pub mod curves;
pub mod draw;
mod explain;
mod features;
pub mod hidden;
pub mod keys;
mod menu;
#[cfg(feature = "recorded")]
pub mod pretend;
mod speak;
pub mod state;
pub mod theme;
mod tip;
pub mod win;
mod window;

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use myelin_host::{Connection, Event, System, Worker};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE, WM_KEYDOWN, WM_KEYUP, WM_MOUSEMOVE,
    WM_SYSKEYDOWN, WM_SYSKEYUP,
};

pub use features::Feature;
pub use menu::Row;
use state::{Input, State, Which};
use theme::Theme;

use crate::controls::node::{Action, Id};
use crate::controls::recorder::Stroke;
use crate::controls::ui::Ui;
use crate::model::notices::About;
use crate::model::{self, Model};
use crate::screens::First;

pub const NAME: &str = "Myelin Mouse";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenId {
    Overview,
    Performance,
    Buttons,
    Lighting,
    Power,
    Device,
}

impl ScreenId {
    pub const ALL: [Self; 6] =
        [Self::Overview, Self::Performance, Self::Buttons, Self::Lighting, Self::Power, Self::Device];

    pub fn name(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Performance => "Performance",
            Self::Buttons => "Buttons",
            Self::Lighting => "Lighting",
            Self::Power => "Power",
            Self::Device => "Device",
        }
    }

    /// Of Windows' own font of signs.
    pub fn sign(self) -> char {
        match self {
            Self::Overview => '\u{E80F}',
            Self::Performance => '\u{EC4A}',
            Self::Buttons => '\u{E962}',
            Self::Lighting => '\u{E706}',
            Self::Power => '\u{E945}',
            Self::Device => '\u{E950}',
        }
    }
}

/// A question that somebody has to answer before anything goes on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// The answer comes back under it.
    pub id: Id,
    pub title: String,
    pub text: String,
    /// Each says what it does. Cancel is always there besides, and is where the keyboard begins.
    pub buttons: Vec<String>,
}

/// What a part of the program wants from the frame. It is done when that part has returned: a menu or a question lets
/// other messages in, and nothing may be held then.
#[derive(Debug, Default)]
pub struct Later(Vec<Request>);

#[derive(Debug)]
enum Request {
    Ask(Question),
    AskModel(model::Question),
    Menu(Vec<Row>, i32, i32),
    MenuAt(Id, Vec<Row>),
    #[cfg(feature = "dev-faults")]
    Say(String),
    Copy(String),
    OpenWindow,
    Go(ScreenId),
    Quit,
}

impl Later {
    pub fn ask(&mut self, question: Question) {
        self.0.push(Request::Ask(question));
    }

    /// A question of the model: it is answered to the model itself, whoever asked.
    pub fn ask_model(&mut self, question: model::Question) {
        self.0.push(Request::AskModel(question));
    }

    /// A menu with its upper right corner there, on the screen.
    pub fn menu(&mut self, rows: Vec<Row>, x: i32, y: i32) {
        self.0.push(Request::Menu(rows, x, y));
    }

    /// The menu of a control of the page, below it. What is chosen comes back as pressed.
    pub fn menu_at(&mut self, id: Id, rows: Vec<Row>) {
        self.0.push(Request::MenuAt(id, rows));
    }

    #[cfg(feature = "dev-faults")]
    pub fn say(&mut self, text: impl Into<String>) {
        self.0.push(Request::Say(text.into()));
    }

    /// Puts it on the clipboard and says so. Its lines end with "\n".
    pub fn copy(&mut self, text: String) {
        self.0.push(Request::Copy(text));
    }

    pub fn open_window(&mut self) {
        self.0.push(Request::OpenWindow);
    }

    pub fn go(&mut self, screen: ScreenId) {
        self.0.push(Request::Go(screen));
    }

    pub fn quit(&mut self) {
        self.0.push(Request::Quit);
    }
}

/// A page of the window.
pub trait Screen {
    fn id(&self) -> ScreenId;

    /// Lays the whole page out anew, each time something changed. What a person is in the middle of (the keyboard, a
    /// drag, half-typed text) stays with the `Id` of its control.
    fn layout(&mut self, model: &Model, ui: &mut Ui);

    fn action(&mut self, action: Action, model: &mut Model, worker: &Worker, later: &mut Later);

    fn event(&mut self, event: &Event, model: &Model);

    /// The control that this message is about: the keyboard goes there once its button was pressed. `None` when it
    /// stands on another page. The page is laid out again before the keyboard goes there, so what is closed by now can
    /// be opened here.
    fn control(&mut self, _about: &About) -> Option<Id> {
        None
    }

    /// `true`: the page came into sight, by its row, by a link or with the window, or the window came to the front
    /// again; so it can come several times in a row, and a window that opens says it twice. `false`: the page or the
    /// window is gone; it comes once for all of them. Also while a message stands in the place of the page, because no
    /// mouse answers. A minimized window is not told. The page is laid out afterwards.
    fn seen(&mut self, _yes: bool, _model: &Model, _worker: &Worker) {}

    fn features(&self) -> &'static [Feature];
}

/// What goes on without the window: the tray. It is dropped when the program ends, and takes its icon away then.
pub trait Background {
    fn event(&mut self, event: &Event, model: &Model, later: &mut Later);

    /// A message of the hidden window that the frame has no use for.
    fn message(&mut self, message: u32, wp: WPARAM, lp: LPARAM, model: &Model, later: &mut Later) -> Option<LRESULT>;

    /// Something may be different in the model now, whoever changed it: a screen, the answer to a question, the
    /// mouse. It comes often, so what is shown already is not shown again.
    fn changed(&mut self, model: &Model);

    /// Its rows in the menu behind the three dots.
    fn menu_rows(&self, model: &Model) -> Vec<Row>;

    /// One of its rows was chosen, or its question was answered.
    fn action(&mut self, action: Action, model: &mut Model, worker: &Worker, later: &mut Later);

    /// Closing the window leaves the program in the tray.
    fn stays(&self, model: &Model) -> bool;

    /// Its rows in the list of everything the program does.
    fn features(&self) -> &'static [Feature];
}

/// One of Windows' own fields on the page, the text it was given, and the name that a screen reader finds at it.
struct Field {
    id: Id,
    window: HWND,
    text: String,
    named: String,
}

pub struct Frame {
    state: RefCell<State>,
    waiting: RefCell<VecDeque<Input>>,
    fields: RefCell<Vec<Field>>,
    tip: RefCell<tip::Tip>,
    explanation: RefCell<explain::Explanation>,
    /// Buttons that a screen reader wants pressed.
    soon: RefCell<Vec<(Which, Id)>>,
    /// Asked for in the middle of everything, so they stand outside of the state.
    hidden: Cell<HWND>,
    colors: Cell<Theme>,
    dpi: Cell<u32>,
    family: &'static str,
    /// `--dark` and `--light`: Windows is not asked.
    forced: Cell<Option<bool>>,
    /// The window goes to its last place, which is right as it is.
    placing: Cell<bool>,
    /// The window that is shown next comes behind one that goes at that moment.
    #[cfg(feature = "recorded")]
    behind_none: Cell<bool>,
    system: Arc<dyn System>,
}

thread_local! {
    static FRAME: OnceCell<&'static Frame> = const { OnceCell::new() };
}

/// `None` before the program has made it, and on other threads.
fn frame() -> Option<&'static Frame> {
    FRAME.with(|f| f.get().copied())
}

/// How the program was started.
#[derive(Debug, Clone, Copy, Default)]
pub struct Started {
    pub bench: bool,
    pub quiet: bool,
    /// Only the tray, as at sign-in.
    pub tray: bool,
    pub dark: Option<bool>,
    pub first: First,
    /// For tests: as if Windows did not have the font.
    pub without_font: bool,
}

impl Frame {
    /// Makes the frame; it lasts as long as the program, and Windows takes everything back at its end.
    pub fn make(state: State, system: Arc<dyn System>, family: &'static str, started: Started) -> &'static Self {
        let colors = state.theme;
        let frame: &'static Self = Box::leak(Box::new(Self {
            state: RefCell::new(state),
            waiting: RefCell::default(),
            fields: RefCell::default(),
            tip: RefCell::default(),
            explanation: RefCell::default(),
            soon: RefCell::default(),
            hidden: Cell::default(),
            colors: Cell::new(colors),
            dpi: Cell::new(96),
            family,
            forced: Cell::new(started.dark),
            placing: Cell::new(false),
            #[cfg(feature = "recorded")]
            behind_none: Cell::new(false),
            system,
        }));
        FRAME.with(|f| {
            let _ = f.set(frame);
        });
        frame
    }

    /// The messages, until the first page shows the mouse and is drawn: it does once everything was read, not with the
    /// first values. False when that takes longer.
    pub fn run_until_read(&self, within: Duration) -> bool {
        let end = Instant::now() + within;
        let read = |s: &State| s.has_first_values() && s.model.connection() != Connection::Looking;
        while self.read(read) != Some(true) {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            win::wait_for_message(left);
            let mut message = MSG::default();
            // SAFETY: the structure lives here, and Windows fills it in.
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                // SAFETY: a message that Windows just gave.
                unsafe { DispatchMessageW(&message) };
            }
        }
        if let Some(window) = self.read(|s| s.window(Which::Main)).flatten() {
            win::draw_now(window);
        }
        true
    }

    /// The messages, until the program ends.
    pub fn run(&self) {
        let mut message = MSG::default();
        // SAFETY: the structure lives here, and Windows fills it in.
        while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
            if self.key(&message) {
                continue;
            }
            // SAFETY: a message that Windows just gave.
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }

    /// Changes the state, then does with Windows what came of it, then takes what has arrived meanwhile. `None` when
    /// the state is held further up: whoever holds it will take what waits.
    fn with<R>(&self, change: impl FnOnce(&mut State) -> R) -> Option<R> {
        let (result, todo) = {
            let mut state = self.state.try_borrow_mut().ok()?;
            let result = change(&mut state);
            (result, state.take_todo())
        };
        for what in todo {
            self.perform(what);
        }
        loop {
            let next = self.waiting.borrow_mut().pop_front();
            let Some(input) = next else { return Some(result) };
            self.input(input);
        }
    }

    /// Takes an input, now or as soon as nothing is held any more. Never panics on what is held.
    fn input(&self, input: Input) {
        if self.state.try_borrow_mut().is_ok() {
            self.with(|state| state.take(input));
        } else {
            self.waiting.borrow_mut().push_back(input);
        }
    }

    /// Reads the state. `None` while it is being changed.
    fn read<R>(&self, look: impl FnOnce(&State) -> R) -> Option<R> {
        self.state.try_borrow().ok().map(|state| look(&state))
    }

    /// Whether a key was dealt with before its window hears of it. A key that comes up, and a pointer over a field of
    /// Windows, is only noted.
    fn key(&self, message: &MSG) -> bool {
        const WM_MOUSELEAVE: u32 = 0x02A3;
        match message.message {
            WM_KEYUP | WM_SYSKEYUP => self.input(Input::KeyUp(VIRTUAL_KEY(message.wParam.0 as u16))),
            WM_MOUSEMOVE | WM_MOUSELEAVE => {
                if let Some(field) = self.field_of(message.hwnd) {
                    let on = message.message == WM_MOUSEMOVE;
                    if on {
                        win::track(message.hwnd);
                    }
                    self.input(Input::OnField(on.then_some(field)));
                }
            }
            _ => {}
        }
        let down = matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN);
        if !down && !matches!(message.message, WM_KEYUP | WM_SYSKEYUP) {
            return false;
        }
        let Some(which) = self.window_of(message.hwnd) else { return false };
        if which != Which::Features {
            let (key, bits) = (VIRTUAL_KEY(message.wParam.0 as u16), message.lParam.0);
            let extended = if bits & (1 << 24) != 0 { 0xE000 } else { 0 };
            let place = match (bits >> 16 & 0xFF) as u16 {
                0 => win::place_of_key(key), // made by a program that knows only what the key means
                scan => extended | scan,
            };
            let stroke = Stroke { place, down, again: down && bits & (1 << 30) != 0, time: message.time };
            let system = matches!(message.message, WM_SYSKEYDOWN | WM_SYSKEYUP);
            if self.with(|state| state.record(key, system, stroke)) == Some(true) {
                return true;
            }
        }
        if !down {
            return false;
        }
        let with =
            keys::With { ctrl: win::is_held(VK_CONTROL), shift: win::is_held(VK_SHIFT), alt: win::is_held(VK_MENU) };
        let held = message.lParam.0 & (1 << 30) != 0;
        self.with(|state| state.key(which, VIRTUAL_KEY(message.wParam.0 as u16), with, held)).unwrap_or(true)
    }

    fn field_of(&self, window: HWND) -> Option<Id> {
        self.fields.try_borrow().ok()?.iter().find(|f| f.window == window).map(|f| f.id)
    }

    fn window_of(&self, window: HWND) -> Option<Which> {
        if self.field_of(window).is_some() {
            return Some(Which::Page);
        }
        self.read(|state| {
            [Which::Main, Which::Page, Which::Features].into_iter().find(|&which| state.window(which) == Some(window))
        })
        .flatten()
    }
}
