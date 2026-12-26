//! Everything the window shows and what an input makes of it. Nothing in here calls Windows in a way that could send a
//! message back: what has to be done there is noted as a `Do` and done when nothing is held any more.

mod passing;

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use myelin_host::{Connection, Event, Worker};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_DOWN, VK_END, VK_ESCAPE, VK_F4, VK_HOME, VK_NEXT, VK_PRIOR, VK_RETURN, VK_TAB, VK_UP,
};

use super::draw::{Kit, Side};
use super::keys::{self, Command, With};
use super::menu::Row;
use super::theme::Theme;
use super::{away, bar, features, win, Background, Feature, Later, Question, Request, Screen, ScreenId};
use crate::controls::group;
use crate::controls::node::{holds, Action, Id, Look, Node, Role, Value, What};
use crate::controls::paint::OUTSIDE;
use crate::controls::recorder::{Recorder, Stroke};
use crate::controls::sizes::{KNOB, LINE, ROW};
use crate::controls::surface::{Done, Surface};
use crate::controls::ui::{AtHand, Page, Ui};
use crate::model::notices::Kind;
use crate::model::{self, Asks, Model};
use crate::screens::also;

/// The windows that are full of nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// Bar, list and strip.
    Main,
    /// The page of the screen, inside the main one.
    Page,
    Features,
}

/// The timers of the main window.
pub const TIP_TIMER: usize = 1;
pub const NOTE_TIMER: usize = 2;
pub const SAVE_TIMER: usize = 3;
pub const HELP_TIMER: usize = 4;
pub const AGAIN_TIMER: usize = 5;
pub const STEP_TIMER: usize = 6;
/// So long the pointer rests on "?" until its text comes, which lies over what somebody may be on the way to, and so
/// long the text waits for the pointer on its way over to it. In milliseconds.
const HELP_AFTER: u32 = 150;
const HELP_TIME: u32 = 300;
const FEATURES: &str = "menu.features";
const COPIED: &str = "Copied";
const NOT_COPIED: &str = "Couldn't copy. Another program is using the clipboard.";
/// What every mouse has a screen for.
const ALWAYS: [ScreenId; 3] = [ScreenId::Overview, ScreenId::Performance, ScreenId::Device];

pub enum Input {
    /// The host has something to tell.
    Wake,
    /// A size, a scale or what is shown changed.
    LayOut,
    /// The mouse may have come or gone.
    LookNow,
    Sized(Which, i32, i32),
    Scale(Which, u32),
    Moved(Which, i32, i32),
    Rested(Which, i32, i32),
    Left(Which),
    Pressed(Which, i32, i32),
    Released(Which, i32, i32),
    PointerLost(Which),
    /// On a field of Windows, or away from it.
    OnField(Option<Id>),
    /// On the text behind "?", or away from it.
    OnExplanation(bool),
    /// Somebody presses on its text.
    ExplanationPressed,
    /// Turned by so much, in the parts Windows counts in.
    Wheel(Which, i32),
    ScrollTo(Which, i32),
    Timer(usize),
    /// A field of Windows got the keyboard.
    InField(Id),
    /// Somebody did something with a node by other means than pointer and keyboard.
    Acted(Which, Action),
    Focus(Which, Option<Id>),
    KeyUp(VIRTUAL_KEY),
    /// The window lost the keyboard, or a menu takes the keys: what is held down will not be heard to come up.
    KeysGone,
    /// A message for the tray that came while the state was held.
    ToBackground(u32, WPARAM, LPARAM),
    /// Chosen in the menu; `None` when it only closed.
    MenuClosed(Asker, Option<Id>),
    Answered(Asker, Action),
    /// Whether what somebody wanted copied is on the clipboard.
    Copied(bool),
    Theme(Theme),
    Close,
    /// Windows or the setup ends the program, whatever is open; so long it may take.
    End(Duration),
    ToFront(bool),
}

#[cfg(feature = "recorded")]
impl Input {
    /// As far as it can move the keyboard.
    fn name(&self) -> String {
        match self {
            Self::Focus(which, id) => format!("given to {which:?} {id:?}"),
            Self::Pressed(which, x, y) => format!("pressed in {which:?} at {x}, {y}"),
            Self::Acted(which, action) => format!("{which:?} {:?} used", action.id),
            Self::InField(id) => format!("in the field {id:?}"),
            Self::LayOut => "laid out".into(),
            Self::Wake => "news of the host".into(),
            Self::Timer(number) => format!("timer {number}"),
            _ => "another input".into(),
        }
    }
}

/// Who gets the answer to a question, or what was chosen in a menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asker {
    Window,
    Screen(ScreenId),
    Background,
    /// The model, whose question this is.
    Model(Asks),
}

/// What is to be done with Windows, once nothing is held.
pub enum Do {
    Title(String),
    /// Where the page is, and the place of the confirmation that lies over it.
    PlacePage(RECT, Option<RECT>),
    ScrollBar(Which),
    Fields,
    Focus(Which, Option<Id>),
    /// The same when nobody asked for it: Features keeps the keyboard while it is in front.
    FocusByItself(Which, Id),
    Capture(HWND),
    Release,
    Track(HWND),
    Tip(Option<Id>),
    /// The text behind this "?" of the page.
    Explain(Option<Id>),
    ShowFeatures(bool),
    Themed,
    /// What stands in the field is meant.
    TakeField(Id),
    /// The field shows again what holds.
    ResetField(Id),
    Tell(Vec<Told>),
    Copy(String),
    OpenWindow,
    CloseWindow,
    Leave(Duration),
    Menu(Asker, Vec<Row>, POINT, Side),
    Ask(Asker, Question),
}

impl Do {
    /// Those that wait for the person: everything else is done first.
    fn waits(&self) -> bool {
        matches!(self, Do::Menu(..) | Do::Ask(..) | Do::Leave(_))
    }
}

/// What a screen reader has to hear of.
#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    Value(Which, Id),
    Name(Which, Id),
    Enabled(Which, Id),
    Chosen(Which, Id),
    Said {
        which: Which,
        id: Id,
        text: String,
        urgent: bool,
    },
    /// Others are there now.
    Changed(Which),
    Focus(Which, Id),
}

pub struct Main {
    pub window: HWND,
    pub page_window: HWND,
    pub kit: Kit,
    pub top: Surface,
    pub page: Surface,
    pub size: (i32, i32),
    pub page_place: RECT,
    /// The confirmation over the page.
    card: Option<RECT>,
    title: String,
    /// The page says something about the one of this name that is meant.
    asked: Option<&'static str>,
}

pub struct Second {
    pub window: HWND,
    pub kit: Kit,
    pub surface: Surface,
    pub width: i32,
}

pub struct State {
    pub model: Model,
    pub worker: Option<Worker>,
    pub events: Receiver<Event>,
    pub screens: Vec<Box<dyn Screen>>,
    pub background: Option<Box<dyn Background>>,
    pub now: ScreenId,
    pub theme: Theme,
    pub main: Option<Main>,
    pub features: Option<Second>,
    pub focus: (Which, Id),
    /// The keyboard was used last, not the pointer: where it is, is shown.
    pub by_keyboard: bool,
    /// The page is laid out anew, and nobody moves the keyboard.
    by_itself: bool,
    pub asking: bool,
    /// Somebody reads the window through UI Automation.
    pub is_read: bool,
    /// Tests put the pointer somewhere, and Windows does not take it back.
    pub pretended_pointer: bool,
    /// Tests take a screen away, as a mouse does that has nothing for it.
    pub without: Option<ScreenId>,
    /// How often the tray was given each message.
    #[cfg(feature = "recorded")]
    pub given: std::collections::BTreeMap<u32, isize>,
    /// What moved the keyboard, for a test that finds it at another place.
    #[cfg(feature = "recorded")]
    pub moves: Vec<String>,
    /// The button whose menu is open.
    pub menu: Option<Id>,
    /// The one that was open last, and when it closed, in Windows' milliseconds.
    menu_closed: Option<(Id, u32)>,
    /// While a press of the pointer is dealt with: when it was made.
    pressed_at: Option<u32>,
    /// The key that moves a slider.
    slid_by: Option<VIRTUAL_KEY>,
    /// The one that has the keyboard, and what it has heard so far.
    recorder: Option<(Id, Recorder)>,
    /// What had the keyboard when the mouse went: it gets it again when the mouse is back.
    parted: Option<Id>,
    on_field: bool,
    pub explained: Option<Id>,
    on_explanation: bool,
    /// The one that was closed with `Esc`, as long as it is still meant.
    refused: Option<Id>,
    tip: Option<Id>,
    pub tracking: Option<Which>,
    shown: Option<passing::Shown>,
    pointer: Option<(Which, i32, i32)>,
    todo: Vec<Do>,
}

impl State {
    pub fn new(
        model: Model,
        (worker, events): (Worker, Receiver<Event>),
        screens: Vec<Box<dyn Screen>>,
        background: Box<dyn Background>,
        theme: Theme,
    ) -> Self {
        Self {
            model,
            worker: Some(worker),
            events,
            screens,
            background: Some(background),
            now: ScreenId::Overview,
            theme,
            main: None,
            features: None,
            focus: (Which::Main, Id(bar::ROWS, ScreenId::Overview as u16)),
            by_keyboard: false,
            by_itself: false,
            asking: false,
            is_read: false,
            pretended_pointer: false,
            without: None,
            #[cfg(feature = "recorded")]
            given: Default::default(),
            #[cfg(feature = "recorded")]
            moves: Vec::new(),
            menu: None,
            menu_closed: None,
            pressed_at: None,
            slid_by: None,
            recorder: None,
            parted: None,
            on_field: false,
            explained: None,
            on_explanation: false,
            refused: None,
            tip: None,
            tracking: None,
            shown: None,
            pointer: None,
            todo: Vec::new(),
        }
    }

    pub fn new_main(&mut self, window: HWND, page_window: HWND, kit: Kit) {
        self.now = ScreenId::Overview;
        self.focus = (Which::Main, Id(bar::ROWS, ScreenId::Overview as u16));
        (self.by_keyboard, self.tracking, self.tip, self.pointer) = (false, None, None, None);
        (self.slid_by, self.parted, self.explained, self.refused) = (None, None, None, None);
        (self.on_field, self.on_explanation, self.recorder) = (false, false, None);
        // A confirmation is for who was there when it came. Its time ran in the last window, and ended with that.
        self.shown = None;
        let notices = self.model.notices().iter();
        let done: Vec<u16> = notices.filter(|n| n.kind == Kind::Done).map(|n| n.id).collect();
        for id in done {
            self.model.close(id);
        }
        self.main = Some(Main {
            window,
            page_window,
            kit,
            top: Surface::default(),
            page: Surface::default(),
            size: (0, 0),
            page_place: RECT::default(),
            card: None,
            title: String::new(),
            asked: None,
        });
    }

    /// What is to be done now, those last that wait for the person.
    pub fn take_todo(&mut self) -> Vec<Do> {
        let mut todo = std::mem::take(&mut self.todo);
        todo.sort_by_key(Do::waits);
        todo
    }

    pub fn note(&mut self, what: Do) {
        self.todo.push(what);
    }

    pub fn surface(&self, which: Which) -> Option<&Surface> {
        match which {
            Which::Main => self.main.as_ref().map(|m| &m.top),
            Which::Page => self.main.as_ref().map(|m| &m.page),
            Which::Features => self.features.as_ref().map(|f| &f.surface),
        }
    }

    fn surface_mut(&mut self, which: Which) -> Option<(&mut Surface, &Kit, HWND)> {
        match which {
            Which::Main => self.main.as_mut().map(|m| (&mut m.top, &m.kit, m.window)),
            Which::Page => self.main.as_mut().map(|m| (&mut m.page, &m.kit, m.page_window)),
            Which::Features => self.features.as_mut().map(|f| (&mut f.surface, &f.kit, f.window)),
        }
    }

    pub fn kit(&self, which: Which) -> Option<&Kit> {
        match which {
            Which::Features => self.features.as_ref().map(|f| &f.kit),
            _ => self.main.as_ref().map(|m| &m.kit),
        }
    }

    pub fn window(&self, which: Which) -> Option<HWND> {
        match which {
            Which::Main => self.main.as_ref().map(|m| m.window),
            Which::Page => self.main.as_ref().map(|m| m.page_window),
            Which::Features => self.features.as_ref().map(|f| f.window),
        }
    }

    /// Whether what the bar and the first page show of the mouse was read.
    pub fn has_first_values(&self) -> bool {
        self.model.has_first_values()
    }

    pub fn node(&self, which: Which, id: Id) -> Option<&Node> {
        self.surface(which)?.node(id)
    }

    pub fn take(&mut self, input: Input) {
        #[cfg(feature = "recorded")]
        let (was, by) = (self.focus, input.name());
        self.take_it(input);
        #[cfg(feature = "recorded")]
        if self.focus != was {
            self.moves.push(format!("{by}: {was:?} to {:?}", self.focus));
        }
    }

    fn take_it(&mut self, input: Input) {
        match input {
            Input::Wake => self.hear(),
            Input::LayOut => self.lay_out(),
            Input::LookNow => {
                if let Some(worker) = &self.worker {
                    worker.look_now();
                }
            }
            Input::Sized(Which::Features, width, height) => {
                if let Some(side) = &mut self.features {
                    (side.width, side.surface.seen) = (width, height);
                    self.lay_features_out();
                }
            }
            Input::Sized(_, width, height) => {
                if let Some(main) = self.main.as_mut().filter(|m| m.size != (width, height)) {
                    main.size = (width, height);
                    self.lay_out();
                }
            }
            Input::Scale(which, dpi) => self.scale(which, dpi),
            Input::Moved(which, x, y) => self.moved(which, x, y),
            Input::Rested(which, x, y) => self.rested(which, x, y),
            Input::Left(which) => self.left(which),
            Input::Pressed(which, x, y) => {
                self.pressed_at = Some(win::message_time());
                self.pressed(which, x, y);
                self.pressed_at = None;
            }
            Input::Released(which, x, y) => self.released(which, x, y),
            Input::PointerLost(which) => {
                if let Some((surface, _, window)) = self.surface_mut(which) {
                    surface.lost();
                    win::redraw(window, None);
                }
            }
            Input::OnField(Some(id)) => {
                if let Some(main) = &mut self.main {
                    let before = main.page.hot.replace(id);
                    self.on_field = true;
                    self.redraw_node(Which::Page, before);
                    self.redraw_node(Which::Page, Some(id));
                    self.explain(true);
                }
            }
            Input::OnField(None) => {
                if std::mem::take(&mut self.on_field) {
                    self.left(Which::Page);
                }
            }
            Input::OnExplanation(on) => {
                if !on && self.pretended_pointer {
                    return;
                }
                self.on_explanation = on;
                self.explain(true);
            }
            Input::ExplanationPressed => {
                // Until "?" is meant anew, as with `Esc`.
                self.refused = self.explained;
                self.hide_explanation();
            }
            Input::Wheel(which, by) => {
                // Above the list and the bar it turns the page as well.
                let which = if which == Which::Main { Which::Page } else { which };
                let Some((surface, kit, _)) = self.surface_mut(which) else { return };
                let (line, page) = (kit.px(LINE), surface.seen);
                // For so many lines that they are more than a page, or for a whole page, it turns one page.
                let step = win::wheel_lines().map_or(page / line, |lines| lines.min(page / line)).max(0);
                let to = surface.down - surface.wheel(by, step) * line;
                self.scroll(which, to);
            }
            Input::ScrollTo(which, to) => self.scroll(which, to),
            Input::Timer(TIP_TIMER) => self.hide_tip(),
            Input::Timer(NOTE_TIMER) => {
                if let Some(shown) = self.shown.take() {
                    self.close_note(shown.id);
                }
            }
            Input::Timer(STEP_TIMER) => self.draw_time(),
            Input::Timer(HELP_TIMER) => self.explain(false),
            Input::Timer(AGAIN_TIMER) => self.lay_out(),
            Input::Timer(_) => {
                self.model.store().save_waiting();
            }
            Input::InField(id) => self.focus_on(Which::Page, Some(id)),
            Input::Acted(which, action) => self.act(which, action),
            Input::Focus(which, id) => self.focus_on(which, id),
            Input::KeyUp(key) => {
                if self.slid_by == Some(key) {
                    self.let_go();
                }
            }
            Input::KeysGone => self.let_go(),
            Input::ToBackground(message, wp, lp) => {
                self.tell_background(message, wp, lp);
            }
            Input::MenuClosed(asker, chosen) => {
                self.menu_closed = self.menu.take().map(|id| (id, win::now()));
                self.lay_out();
                match (asker, chosen) {
                    (_, None) => {}
                    (Asker::Window, Some(id)) => self.chosen(id),
                    (_, Some(id)) => self.answer(asker, Action { id, what: What::Pressed }),
                }
            }
            Input::Answered(asker, action) => self.answer(asker, action),
            Input::Copied(done) => {
                if done {
                    self.model.say(COPIED.into());
                } else {
                    self.model.say_failed(NOT_COPIED.into());
                }
                self.lay_out();
            }
            Input::Theme(theme) => {
                if theme != self.theme {
                    self.theme = theme;
                    self.hide_tip();
                    self.note(Do::Themed);
                }
            }
            Input::Close => {
                if !self.asking {
                    self.let_go();
                    let stays = self.background.as_ref().is_some_and(|b| b.stays(&self.model));
                    self.note(if stays { Do::CloseWindow } else { Do::Leave(Duration::from_secs(10)) });
                }
            }
            Input::End(within) => {
                self.let_go();
                self.note(Do::Leave(within));
            }
            Input::ToFront(front) => {
                if front {
                    self.seen(true);
                    self.look_at_windows();
                } else {
                    self.let_go();
                    self.hide_tip(); // it would lie over the other program
                    self.hide_explanation();
                }
            }
        }
    }

    /// A message of the hidden window that is the tray's.
    pub fn tell_background(&mut self, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        #[cfg(feature = "recorded")]
        {
            *self.given.entry(message).or_default() += 1;
        }
        let mut later = Later::default();
        let answer = self.background.as_mut()?.message(message, wp, lp, &self.model, &mut later);
        self.wanted(Asker::Background, later);
        answer
    }

    fn answer(&mut self, asker: Asker, action: Action) {
        self.with_worker(asker, |s, worker, later| match asker {
            Asker::Screen(id) => {
                if let Some(screen) = s.screens.iter_mut().find(|screen| screen.id() == id) {
                    screen.action(action, &mut s.model, worker, later);
                }
            }
            Asker::Background => {
                if let Some(background) = &mut s.background {
                    background.action(action, &mut s.model, worker, later);
                }
            }
            // Its first button does it.
            Asker::Model(asks) if action.what == What::Answered(Some(0)) => s.model.answered(worker, asks),
            Asker::Model(_) | Asker::Window => {}
        });
    }

    // --- What there is

    fn hear(&mut self) {
        let events: Vec<Event> = self.events.try_iter().collect();
        self.heard(&events);
    }

    /// All that waited, one after the other, and then what came of it: in between it may be only half true.
    pub fn heard(&mut self, events: &[Event]) {
        for event in events {
            self.model.apply(event);
            let mut later = Later::default();
            if let Some(screen) = self.screens.iter_mut().find(|screen| screen.id() == self.now) {
                screen.event(event, &self.model);
            }
            if let Some(background) = &mut self.background {
                background.event(event, &self.model, &mut later);
            }
            self.wanted(Asker::Background, later);
        }
        if let Some(worker) = self.worker.as_ref().filter(|_| !events.is_empty()) {
            self.model.catch_up(worker);
            self.changed();
        }
    }

    /// The model may say something else now.
    fn changed(&mut self) {
        if let Some(background) = &mut self.background {
            background.changed(&self.model);
        }
        self.lay_out();
    }

    /// Somebody may have been in Windows' own settings meanwhile.
    fn look_at_windows(&mut self) {
        self.model.look_at_windows();
        self.lay_out();
    }

    /// The page that is open came into sight, or is gone.
    pub fn seen(&mut self, yes: bool) {
        let screen = self.screens.iter_mut().find(|screen| screen.id() == self.now);
        if let Some((worker, screen)) = self.worker.as_ref().zip(screen) {
            screen.seen(yes, &self.model, worker);
        }
    }

    /// Lets a part of the program do something, with the worker at hand, then shows what came of it.
    fn with_worker(&mut self, asker: Asker, what: impl FnOnce(&mut Self, &Worker, &mut Later)) {
        // It is taken out for that time, so that everything else can be lent too.
        let Some(worker) = self.worker.take() else { return };
        let mut later = Later::default();
        what(self, &worker, &mut later);
        self.worker = Some(worker);
        self.wanted(asker, later);
        self.changed();
    }

    /// What a part of the program asked for, to be done when it has returned.
    pub fn wanted(&mut self, asker: Asker, later: Later) {
        for request in later.0 {
            match request {
                Request::Ask(question) => self.ask(asker, question),
                Request::AskModel(question) => self.ask_model(question),
                #[cfg(feature = "dev-faults")]
                Request::Say(text) => self.model.say(text),
                Request::Copy(text) => self.note(Do::Copy(text)),
                Request::OpenWindow => self.note(Do::OpenWindow),
                Request::Go(screen) => self.go(screen),
                Request::Quit => self.take(Input::End(Duration::from_secs(10))),
                Request::Menu(rows, x, y) => self.note(Do::Menu(asker, rows, POINT { x, y }, Side::Right)),
                Request::MenuAt(id, rows) => {
                    let place = self.node(Which::Page, id).map(|n| n.place).zip(self.window(Which::Page));
                    let down = self.surface(Which::Page).map_or(0, |page| page.down);
                    if let Some((r, window)) = place {
                        self.menu_below(id, asker, rows, win::on_screen(window, r.left, r.bottom - down), Side::Left);
                    }
                }
            }
        }
    }

    fn ask(&mut self, asker: Asker, question: Question) {
        self.let_go();
        self.hide_explanation();
        self.note(Do::Ask(asker, question));
    }

    fn ask_model(&mut self, question: model::Question) {
        let model::Question { asks, title, text, button } = question;
        self.ask(Asker::Model(asks), Question { id: Id("model", 0), title, text, buttons: vec![button] });
    }

    /// Opens the menu of a button, unless the press of the pointer only closed it.
    fn menu_below(&mut self, id: Id, asker: Asker, rows: Vec<Row>, at: POINT, side: Side) {
        // What counts is when it was made: a busy computer may come to it much later. The clock goes round to 0.
        let closed_it = self
            .pressed_at
            .zip(self.menu_closed)
            .is_some_and(|(pressed, (of, closed))| of == id && (pressed.wrapping_sub(closed) as i32) < 100);
        if closed_it || self.asking {
            return;
        }
        self.let_go();
        self.hide_explanation();
        self.menu = Some(id);
        self.lay_out();
        self.note(Do::Menu(asker, rows, at, side));
    }

    fn is_shown(&self, id: ScreenId) -> bool {
        // Until the first mouse is found nobody knows what it will have, and there is a row for each.
        let unknown = self.model.mouse().is_none()
            && !ScreenId::ALL.into_iter().any(|id| !ALWAYS.contains(&id) && self.model.has_screen(id));
        Some(id) != self.without && (unknown || self.model.has_screen(id))
    }

    pub fn go(&mut self, screen: ScreenId) {
        if self.now == screen {
            return;
        }
        self.let_go();
        if let Some(main) = &mut self.main {
            main.page.down = 0;
            self.seen(false);
            self.now = screen;
            self.seen(true);
        }
        self.now = screen;
        if self.focus.1 .0 == bar::ROWS || self.focus.0 == Which::Page {
            self.focus = (Which::Main, Id(bar::ROWS, screen as u16));
        }
        self.parted = None;
        self.lay_out();
        self.focus_changed();
    }

    /// Lays everything out anew from the model.
    pub fn lay_out(&mut self) {
        let before = std::mem::replace(&mut self.by_itself, true);
        self.lay_all_out();
        self.by_itself = before;
    }

    fn lay_all_out(&mut self) {
        // Another mouse may have nothing for the screen that is open.
        if self.now != ScreenId::Overview && !self.is_shown(self.now) {
            return self.go(ScreenId::Overview);
        }
        let shown: Vec<ScreenId> = ScreenId::ALL.into_iter().filter(|id| self.is_shown(*id)).collect();
        let Some(main) = &mut self.main else { return };
        if main.size.0 <= 0 || main.size.1 <= 0 {
            return;
        }
        let (kit, model) = (&main.kit, &self.model);
        let (width, height) = main.size;

        let page_left = kit.px(bar::LIST);
        // The room of the scroll bar is always left free, so that nothing jumps when it comes.
        let (left, right) = (kit.px(20), width - page_left - kit.px(17) - kit.px(12));
        let focus = Some(self.focus).filter(|(which, _)| *which == Which::Page).map(|(_, id)| id);
        let mut ui = Ui::new(kit, left, right, AtHand { hot: main.page.hot, focus });
        let lost = model.connection() == Connection::Lost;
        if !away::lay_out(&mut ui, model.connection(), &model.snapshot().supported) {
            if let Some(screen) = self.screens.iter_mut().find(|screen| screen.id() == self.now) {
                screen.layout(model, &mut ui);
            }
            also::lay_out(&mut ui, model, self.now);
        }
        let mut done = ui.done();
        let (strip, strip_high) = bar::strip(kit, width, &done.sentence, model.notices(), lost);
        let page_top = (kit.px(bar::BAR) + strip_high).min(height);
        done.reach_down(height - page_top);
        let Page { nodes: mut page, high, asked, again, .. } = done;
        if lost {
            // The last values stay to be read, but nothing can be done with them.
            for node in &mut page {
                (node.resting, node.enabled, node.stop) = (node.looks_usable(), false, false);
            }
        }
        group::settle(&mut page, focus);
        if let Some(node) = page.iter_mut().find(|n| Some(n.id) == self.menu) {
            node.value = Value::Open(true);
        }

        let mut top = bar::bar(kit, width, model, self.features.is_some(), self.menu == Some(bar::MENU));
        top.extend(bar::list(kit, height, shown.into_iter(), self.now));
        top.extend(strip);
        let place = RECT { left: page_left.min(width), top: page_top, right: width, bottom: height };
        let card = model.notices().iter().find(|n| n.kind == Kind::Done).map(|notice| {
            let room =
                RECT { left: place.left + left, right: place.left + right, bottom: height - kit.px(12), ..place };
            let known = self.shown.as_ref().filter(|shown| shown.id == notice.id).map(|shown| shown.aside);
            // Whoever goes on where they are, or with the next row of a list, must not find it there.
            let in_use = |card: &RECT| {
                let near = kit.px(2 * ROW);
                let r = &RECT {
                    left: card.left - near,
                    top: card.top - near,
                    right: card.right + near,
                    bottom: card.bottom + near,
                };
                let on_page = |which: Which| which == Which::Page;
                let pointed = self
                    .pointer
                    .filter(|p| on_page(p.0))
                    .is_some_and(|(_, x, y)| holds(r, x + main.page_place.left, y + main.page_place.top));
                let down = place.top - main.page.down;
                let typed = Some(self.focus).filter(|focus| self.by_keyboard && on_page(focus.0));
                let typed = typed.and_then(|(_, id)| page.iter().find(|n| n.id == id)).map(|n| n.place);
                pointed
                    || typed.is_some_and(|n| {
                        n.left + place.left < r.right
                            && r.left < n.right + place.left
                            && n.top + down < r.bottom
                            && r.top < n.bottom + down
                    })
            };
            let (nodes, card, aside) = bar::confirmed(kit, (room, notice), |r| known.unwrap_or_else(|| in_use(r)));
            top.extend(nodes);
            if known.is_none() {
                self.shown = Some(passing::Shown::new(notice.id, aside));
            }
            card
        });

        let mut told = Vec::new();
        if self.is_read {
            told = compared(Which::Main, &main.top.nodes, &top);
            told.extend(compared(Which::Page, &main.page.nodes, &page));
        }

        let before = [stops(&main.top), stops(&main.page)];
        main.top.nodes = top;
        main.page.nodes = page;
        main.asked = asked;
        if main.page.drag.is_some_and(|(id, _)| !main.page.node(id).is_some_and(Node::is_usable)) {
            main.page.lost();
        }
        (main.page.high, main.page.seen) = (high, height - page_top);
        main.page.down = main.page.scrolled(main.page.down);
        if (main.page_place, main.card) != (place, card) {
            (main.page_place, main.card) = (place, card);
            self.todo.push(Do::PlacePage(place, card));
        }
        self.todo.push(Do::ScrollBar(Which::Page));
        self.todo.push(Do::Fields);
        // Not before the fields are there: whoever hears of it may look at once.
        if !told.is_empty() {
            self.todo.push(Do::Tell(told));
        }

        let title = model.title();
        if title != main.title {
            main.title.clone_from(&title);
            self.todo.push(Do::Title(title));
        }
        win::redraw(main.window, None);
        win::redraw(main.page_window, None);

        match again {
            // Not a moment too early: it would only be the same again. Windows takes no longer time than this one.
            Some(after) => {
                win::timer(main.window, AGAIN_TIMER, (after.as_millis() + 1).min(i32::MAX as u128) as u32);
            }
            None => win::stop_timer(main.window, AGAIN_TIMER),
        }

        self.keep_focus(before);
        self.explain(false);
        self.time_note();
    }

    /// What had the keyboard may be gone, or grey.
    fn keep_focus(&mut self, before: [Vec<Id>; 2]) {
        let Some(main) = &self.main else { return };
        let row = (Which::Main, Id(bar::ROWS, self.now as u16));
        let (which, id) = self.focus;
        let [top, page] = [stops(&main.top), stops(&main.page)];
        let ready = self.model.connection() == Connection::Ready;
        if let Some(back) = self.parted.filter(|id| self.focus == row && page.contains(id)) {
            (self.parted, self.focus) = (None, (Which::Page, back));
            return self.focus_changed();
        }
        let (before, now) = if which == Which::Page { (&before[1], page) } else { (&before[0], top) };
        if now.contains(&id) {
            return;
        }
        if which == Which::Page && !ready {
            self.parted = Some(id);
            self.focus = row;
        } else {
            // To what stands at its place now, else to the one before.
            let at = before.iter().position(|stop| *stop == id);
            let to = at.and_then(|at| now.get(at).or(now.last()));
            self.focus = to.map_or(row, |to| (which, *to));
        }
        self.focus_changed();
    }

    pub fn tray_features(&self) -> &'static [Feature] {
        self.background.as_ref().map_or(&[], |background| background.features())
    }

    pub fn lay_features_out(&mut self) {
        let tray = self.tray_features();
        let Some(side) = &mut self.features else { return };
        let (nodes, high) = features::layout(&side.kit, side.width, &self.screens, tray);
        side.surface.nodes = nodes;
        side.surface.high = high;
        side.surface.down = side.surface.scrolled(side.surface.down);
        win::redraw(side.window, None);
        self.todo.push(Do::ScrollBar(Which::Features));
    }

    fn scale(&mut self, which: Which, dpi: u32) {
        self.hide_tip();
        if which == Which::Features {
            if let Some(side) = &mut self.features {
                side.kit = Kit::new(dpi, side.kit.family);
                self.lay_features_out();
            }
        } else if let Some(main) = &mut self.main {
            main.kit = Kit::new(dpi, main.kit.family);
            self.lay_out();
        }
    }

    fn scroll(&mut self, which: Which, to: i32) {
        let Some((surface, _, window)) = self.surface_mut(which) else { return };
        let to = surface.scrolled(to);
        if to != surface.down {
            surface.down = to;
            win::redraw(window, None);
            self.note(Do::ScrollBar(which));
            if which == Which::Page {
                self.note(Do::Fields);
            }
            // Something else is under the pointer now.
            if let Some((_, x, y)) = self.pointer.filter(|(on, ..)| *on == which && !self.on_field) {
                self.moved(which, x, y);
            }
            if self.explained.is_some() {
                self.note(Do::Explain(self.explained));
            }
        }
    }

    /// The number a slider shows: where its knob is while it is moved, otherwise what holds.
    pub fn number(&self, which: Which, id: Id) -> Option<(f64, String)> {
        let surface = self.surface(which)?;
        let Value::Range(range) = &surface.node(id)?.value else { return None };
        let at = surface.drag.filter(|(of, _)| *of == id).map_or(range.at, |(_, at)| at);
        Some((at, (range.say.0)(at)))
    }

    /// The knob stands somewhere else, and so does the number beside it.
    fn slid(&mut self, id: Id) {
        self.redraw_node(Which::Page, Some(id));
        if self.node(Which::Page, id).is_some_and(|n| n.shown_in.is_some()) {
            self.note(Do::Fields);
        }
        if self.is_read {
            self.note(Do::Tell(vec![Told::Value(Which::Page, id)]));
        }
    }

    /// The key that moved a slider came up, or will not be heard any more: now the value is meant.
    fn let_go(&mut self) {
        if let Some((id, what)) = self.recorder.as_mut().and_then(|(id, recorder)| Some((*id, recorder.gone()?))) {
            self.act(Which::Page, Action { id, what });
        }
        self.slid_by = None;
        let Some(page) = self.main.as_mut().map(|m| &mut m.page).filter(|page| page.pressed.is_none()) else { return };
        let Some((id, to)) = page.drag.take() else { return };
        let action = page.slid(id, to);
        self.slid(id);
        if let Some(action) = action {
            self.act(Which::Page, action);
        }
    }

    // --- The text behind "?"

    /// Shows or hides it by where pointer and keyboard are. `grace`: the pointer may be on its way, past "?" or to the
    /// text.
    fn explain(&mut self, grace: bool) {
        let Some(main) = &self.main else { return };
        let is_help = |id: &Id| main.page.node(*id).is_some_and(|n| matches!(n.look, Look::Help(_)));
        let pointed = main.page.hot.filter(is_help);
        let read = self.explained.filter(|id| self.on_explanation && is_help(id));
        let (which, id) = self.focus;
        let focused = Some(id).filter(|id| self.by_keyboard && which == Which::Page && is_help(id));
        let mut wanted = pointed.or(read).or(focused).filter(|_| self.menu.is_none() && !self.asking);
        if wanted != self.refused {
            self.refused = None;
        } else {
            wanted = None;
        }
        if grace && self.explained.is_none() && wanted.is_some() && wanted == pointed {
            win::timer(main.window, HELP_TIMER, HELP_AFTER);
        } else if wanted == self.explained || wanted.is_some() {
            win::stop_timer(main.window, HELP_TIMER);
            if wanted.is_some() || self.explained.is_some() {
                self.explained = wanted;
                self.note(Do::Explain(wanted));
            }
        } else if grace {
            win::timer(main.window, HELP_TIMER, HELP_TIME);
        } else {
            self.hide_explanation();
        }
    }

    fn hide_explanation(&mut self) {
        if self.explained.take().is_some() {
            self.on_explanation = false;
            self.note(Do::Explain(None));
        }
    }

    // --- Messages

    fn close_note(&mut self, id: u16) {
        self.model.close(id);
        self.lay_out();
    }

    // --- The pointer

    fn redraw_node(&self, which: Which, id: Option<Id>) {
        let (Some(surface), Some(window)) = (self.surface(which), self.window(which)) else { return };
        let Some(kit) = self.kit(which) else { return };
        // A part of the drawing changes with its label.
        for node in id.into_iter().flat_map(|id| [id, id.part()]).filter_map(|id| surface.node(id)) {
            let mut r = node.place;
            (r.top, r.bottom) = (r.top - surface.down, r.bottom - surface.down);
            let out = kit.px(OUTSIDE);
            let r = RECT { left: r.left - out, top: r.top - out, right: r.right + out, bottom: r.bottom + out };
            win::redraw(window, Some(r));
        }
    }

    fn moved(&mut self, which: Which, x: i32, y: i32) {
        self.pointer = Some((which, x, y));
        self.on_field = false;
        if std::mem::take(&mut self.on_explanation) {
            self.explain(true);
        }
        let Some((surface, kit, window)) = self.surface_mut(which) else { return };
        let before = (surface.hot, surface.pressed, surface.drag);
        let changed = surface.moved(x, y, kit.px(KNOB.0));
        let (now, drag) = (surface.hot, surface.drag);
        if changed {
            self.redraw_node(which, before.0);
            self.redraw_node(which, before.1);
            self.redraw_node(which, now);
        }
        if let Some((id, _)) = drag.filter(|_| drag != before.2) {
            self.slid(id);
        }
        if before.0 != now && which == Which::Page {
            self.meant([before.0, now]);
            self.explain(true);
        }
        if before.0 != now && self.tip.is_some() {
            // From one button to the next it changes without waiting.
            match now.filter(|&id| self.node(which, id).is_some_and(|n| n.tip.is_some())) {
                Some(id) => self.show_tip(id),
                None => self.hide_tip(),
            }
        }
        if before.0 != now || self.tracking != Some(which) {
            self.tracking = Some(which);
            self.note(Do::Track(window)); // the time until its tip begins
        }
        self.time_note();
    }

    /// The pointer or the keyboard went from one to another: a page that says something about them says it anew.
    fn meant(&mut self, both: [Option<Id>; 2]) {
        let asked = self.main.as_ref().and_then(|m| m.asked);
        if both.into_iter().flatten().any(|id| Some(id.0) == asked) {
            self.lay_out();
        }
    }

    fn rested(&mut self, which: Which, x: i32, y: i32) {
        let Some(surface) = self.surface(which) else { return };
        let on = surface.at(x, y).filter(|n| n.tip.is_some()).map(|n| n.id);
        if let Some(id) = on.filter(|_| surface.pressed.is_none() && self.menu.is_none() && !self.asking) {
            self.show_tip(id);
        }
    }

    fn left(&mut self, which: Which) {
        // To a field of Windows it did not really leave.
        if self.pretended_pointer || (which == Which::Page && self.on_field) {
            return;
        }
        self.gone(which);
    }

    /// Windows may tell this only after the pointer has moved in the window it went to. Then it is there.
    pub fn gone(&mut self, which: Which) {
        self.tracking = self.tracking.filter(|on| *on != which);
        self.pointer = self.pointer.filter(|(on, ..)| *on != which);
        let Some((surface, ..)) = self.surface_mut(which) else { return };
        let hot = surface.hot.take();
        self.redraw_node(which, hot);
        self.hide_tip();
        if which == Which::Page {
            self.meant([hot, None]);
            self.explain(true);
        }
        self.time_note();
    }

    fn show_tip(&mut self, id: Id) {
        self.tip = Some(id);
        self.note(Do::Tip(Some(id)));
        if let Some(main) = &self.main {
            win::timer(main.window, TIP_TIMER, win::hover_time() * 10); // as long as Windows leaves its own
        }
    }

    fn hide_tip(&mut self) {
        if self.tip.take().is_some() {
            self.note(Do::Tip(None));
            if let Some(main) = &self.main {
                win::stop_timer(main.window, TIP_TIMER);
            }
        }
    }

    fn pressed(&mut self, which: Which, x: i32, y: i32) {
        self.hide_tip();
        self.let_go();
        if std::mem::take(&mut self.by_keyboard) {
            self.redraw_node(self.focus.0, Some(self.focus.1));
        }
        let Some((surface, kit, window)) = self.surface_mut(which) else { return };
        if let Some(field) = surface.at(x, y).filter(|n| n.is_typed_in()).map(|n| n.id) {
            // A recorder, or the edge of a field, where Windows' own does not reach.
            return self.focus_on(which, Some(field));
        }
        let action = surface.press(x, y, kit.px(KNOB.0));
        let (pressed, drag) = (surface.pressed, surface.drag);
        if pressed.is_some() {
            self.note(Do::Capture(window));
        }
        if let Some(id) = action.as_ref().map(|a| a.id).or(pressed) {
            self.focus_on(which, Some(id));
        }
        self.redraw_node(which, pressed);
        if let Some((id, _)) = drag {
            self.slid(id);
        }
        if let Some(action) = action {
            self.act(which, action);
        }
    }

    fn released(&mut self, which: Which, x: i32, y: i32) {
        let Some((surface, ..)) = self.surface_mut(which) else { return };
        let pressed = surface.pressed;
        let drag = surface.drag;
        let action = surface.release(x, y);
        if pressed.is_some() {
            self.note(Do::Release);
            self.redraw_node(which, pressed);
        }
        if let Some((id, _)) = drag {
            self.slid(id);
        }
        if let Some(action) = action {
            self.act(which, action);
        }
    }

    // --- The keyboard

    fn focus_on(&mut self, which: Which, id: Option<Id>) {
        let id = match id {
            Some(id) => id,
            // The window itself got the keyboard: whoever had it last gets it again.
            None => self.focus.1,
        };
        let takes = |n: &Node| n.enabled && (n.stop || group::is_member(n));
        if which == Which::Features || !self.node(which, id).is_some_and(takes) {
            return self.focus_changed();
        }
        let before = self.focus;
        if before != (which, id) {
            self.let_go();
            (self.focus, self.parted) = ((which, id), None);
            if let Some(main) = &mut self.main {
                group::settle(&mut main.page.nodes, (which == Which::Page).then_some(id));
            }
            self.redraw_node(before.0, Some(before.1));
            self.meant([Some(before.1), Some(id)]);
        }
        let records = self.node(which, id).is_some_and(|n| n.role == Role::Recorder);
        self.recorder = records.then(|| (id, Recorder::begin(win::modifiers_held())));
        self.focus_changed();
        self.explain(false);
        self.time_note();
    }

    /// A key that goes down or comes up while the keyboard is in a recorder. Whether it belongs to that.
    pub fn record(&mut self, key: VIRTUAL_KEY, system: bool, stroke: Stroke) -> bool {
        let (which, id) = self.focus;
        let records =
            which == Which::Page && self.node(which, id).is_some_and(|n| n.role == Role::Recorder && n.enabled);
        // `Tab` goes on, and `Alt+F4` closes the window, as everywhere.
        if !records || self.asking || key == VK_TAB || (system && key == VK_F4) {
            return false;
        }
        let (_, recorder) = self.recorder.get_or_insert_with(|| (id, Recorder::default()));
        if let Some(what) = recorder.takes(stroke) {
            self.act(which, Action { id, what });
        }
        true
    }

    fn focus_changed(&mut self) {
        let (which, id) = self.focus;
        self.redraw_node(which, Some(id));
        let to = if self.by_itself { Do::FocusByItself(which, id) } else { Do::Focus(which, Some(id)) };
        self.note(to);
        if which == Which::Page {
            // Where the keyboard goes has to be seen.
            let Some((surface, kit, _)) = self.surface_mut(which) else { return };
            let Some(place) = surface.node(id).map(|n| n.place) else { return };
            let room = kit.px(12);
            let to = surface.down.min(place.top - room).max(place.bottom + room - surface.seen);
            self.scroll(which, to);
        }
    }

    /// What a key does in a window. `held`: it was down already. Whether it is dealt with.
    pub fn key(&mut self, which: Which, key: VIRTUAL_KEY, with: With, held: bool) -> bool {
        let command = keys::command_for(key, with);
        if which == Which::Features {
            return self.key_in_features(key, with, held, command);
        }
        if let Some(command) = command {
            if !held {
                self.command(command);
            }
            return true;
        }
        let (at, id) = self.focus;
        let in_field = self.node(at, id).is_some_and(|n| n.role == Role::Field);
        if key == VK_ESCAPE {
            if self.explained.is_some() {
                self.refused = self.explained;
                self.hide_explanation();
            } else if let Some((moving, _)) = self.main.as_mut().and_then(|m| m.page.drag.take()) {
                self.slid_by = None;
                self.slid(moving);
                if self.main.as_mut().is_some_and(|m| m.page.pressed.take().is_some()) {
                    self.note(Do::Release);
                }
            } else if in_field {
                self.note(Do::ResetField(id));
            }
            return true;
        }
        if with.ctrl || with.alt {
            return false;
        }
        if key == VK_TAB {
            self.step(with.shift);
            return true;
        }
        if in_field {
            // Whoever typed capitals may still hold `Shift`.
            if key == VK_RETURN {
                if !held {
                    self.note(Do::TakeField(id));
                }
                return true;
            }
            return false;
        }
        if with.shift {
            return false;
        }
        if let Some(done) = self.surface(at).and_then(|surface| surface.key(id, key, held)) {
            self.by_keyboard = true;
            match done {
                Done::Moves(to) => self.focus_on(at, Some(to)),
                Done::Slides(to) => {
                    if let Some(page) = self.main.as_mut().map(|m| &mut m.page).filter(|p| p.pressed.is_none()) {
                        page.drag = Some((id, to));
                        self.slid_by = Some(key);
                        self.slid(id);
                    }
                }
                Done::Acts(action) => {
                    // In a list whose arrows choose, the keyboard goes along.
                    if at == Which::Page && action.id != id {
                        self.focus_on(at, Some(action.id));
                    }
                    self.act(at, action);
                }
            }
            return true;
        }
        // Keys that nobody wanted move the page.
        let slider = self.node(at, id).is_some_and(|n| n.role == Role::Slider);
        if at == Which::Page && !slider {
            return self.scroll_key(Which::Page, key);
        }
        false
    }

    fn key_in_features(&mut self, key: VIRTUAL_KEY, with: With, held: bool, command: Option<Command>) -> bool {
        if command == Some(Command::Features) {
            if !held {
                self.command(Command::Features);
            }
            return true;
        }
        if key == VK_ESCAPE {
            self.note(Do::ShowFeatures(false));
            return true;
        }
        with == With::default() && self.scroll_key(Which::Features, key)
    }

    fn scroll_key(&mut self, which: Which, key: VIRTUAL_KEY) -> bool {
        let Some((surface, kit, _)) = self.surface_mut(which) else { return false };
        let line = kit.px(LINE);
        let page = (surface.seen - line).max(line);
        let to = match key {
            VK_UP => surface.down - line,
            VK_DOWN => surface.down + line,
            VK_PRIOR => surface.down - page,
            VK_NEXT => surface.down + page,
            VK_HOME => 0,
            VK_END => surface.high,
            _ => return false,
        };
        self.scroll(which, to);
        true
    }

    /// To the next stop of `Tab`, around the ends.
    fn step(&mut self, back: bool) {
        self.by_keyboard = true;
        let Some(main) = &self.main else { return };
        let stops: Vec<(Which, Id)> = [(Which::Main, &main.top), (Which::Page, &main.page)]
            .iter()
            .flat_map(|(which, s)| s.nodes.iter().filter(|n| n.stop).map(|n| (*which, n.id)))
            .collect();
        let count = stops.len();
        if count == 0 {
            return;
        }
        let next = match stops.iter().position(|stop| *stop == self.focus) {
            Some(at) if back => (at + count - 1) % count,
            Some(at) => (at + 1) % count,
            None => 0,
        };
        self.focus_on(stops[next].0, Some(stops[next].1));
    }

    // --- What is done

    pub fn command(&mut self, command: Command) {
        self.hide_tip();
        match command {
            Command::Refresh => {
                if self.model.connection() == Connection::Ready {
                    if let Some(worker) = &self.worker {
                        worker.refresh();
                    }
                }
            }
            Command::Features => self.note(Do::ShowFeatures(self.features.is_none())),
            Command::Menu => self.open_menu(),
            Command::UndoAll => {
                if let Some(question) = self.model.undo_all_question() {
                    self.ask_model(question);
                }
            }
        }
    }

    fn open_menu(&mut self) {
        let Some((place, window)) = self.node(Which::Main, bar::MENU).map(|n| n.place).zip(self.window(Which::Main))
        else {
            return;
        };
        let ready = self.model.connection() == Connection::Ready;
        let row = |id: &'static str, command: Command| Row {
            key: keys::shown(command),
            ..Row::new(Id(id, 0), keys::name(command))
        };
        let mut rows = vec![Row { enabled: ready, ..row("menu.refresh", Command::Refresh) }, Row::line()];
        rows.extend(self.background.iter().flat_map(|b| b.menu_rows(&self.model)));
        rows.extend([
            Row::line(),
            Row {
                enabled: self.model.undo_all_question().is_some(),
                // As on its button: it asks before it does anything.
                text: format!("{}...", keys::name(Command::UndoAll)),
                ..row("menu.undo_all", Command::UndoAll)
            },
            Row::line(),
            row(FEATURES, Command::Features),
        ]);
        let at = win::on_screen(window, place.right, place.bottom);
        self.menu_below(bar::MENU, Asker::Window, rows, at, Side::Right);
    }

    fn chosen(&mut self, id: Id) {
        match id.0 {
            "menu.refresh" => self.command(Command::Refresh),
            "menu.undo_all" => self.command(Command::UndoAll),
            FEATURES => self.command(Command::Features),
            _ => self.with_worker(Asker::Background, |s, worker, later| {
                if let Some(background) = &mut s.background {
                    background.action(Action { id, what: What::Pressed }, &mut s.model, worker, later);
                }
            }),
        }
    }

    pub fn act(&mut self, which: Which, action: Action) {
        // A screen reader can ask for what is grey by now.
        if !self.node(which, action.id).is_some_and(|n| n.enabled) {
            return;
        }
        if which == Which::Page {
            // For the screen a slider and its box are one, and "?" is not its business.
            let action = Action { id: action.id.plain(), ..action };
            if self.node(which, action.id).is_some_and(|n| matches!(n.look, Look::Help(_))) {
                return;
            }
            if also::is_its(action.id) {
                return self.with_worker(Asker::Window, |s, worker, _| {
                    also::action(&action, &mut s.model, worker, s.now);
                });
            }
            return self.with_worker(Asker::Screen(self.now), |s, worker, later| {
                if let Some(screen) = s.screens.iter_mut().find(|screen| screen.id() == s.now) {
                    screen.action(action, &mut s.model, worker, later);
                }
            });
        }
        match action.id {
            bar::REFRESH => self.command(Command::Refresh),
            bar::FEATURES => self.command(Command::Features),
            bar::MENU => self.command(Command::Menu),
            Id(bar::ROWS, number) => {
                if let Some(screen) = ScreenId::ALL.into_iter().find(|id| *id as u16 == number) {
                    self.go(screen);
                }
            }
            Id(bar::CLOSE, id) => self.close_note(id),
            Id(bar::UNDO | bar::AGAIN, id) => {
                let about = self.model.notices().iter().find(|n| n.id == id).and_then(|n| n.about()).cloned();
                self.with_worker(Asker::Window, |s, worker, _| s.model.help(worker, id));
                // The keyboard goes back to what was changed. What only this mouse has is asked for first: a screen
                // may take a second light for its own.
                let screen = self.screens.iter_mut().find(|screen| screen.id() == self.now);
                let control = about
                    .and_then(|about| also::control(&about, &self.model, self.now).or_else(|| screen?.control(&about)));
                // The page may have opened something for it.
                self.lay_out();
                if let Some(id) = control.filter(|&id| self.node(Which::Page, id).is_some()) {
                    self.focus_on(Which::Page, Some(id));
                }
            }
            _ => {}
        }
    }
}

/// Where `Tab` stops, in its order.
fn stops(surface: &Surface) -> Vec<Id> {
    surface.nodes.iter().filter(|n| n.stop).map(|n| n.id).collect()
}

/// What is different for somebody who hears the window.
fn compared(which: Which, before: &[Node], now: &[Node]) -> Vec<Told> {
    let mut told = Vec::new();
    for node in now {
        let Some(old) = before.iter().find(|n| n.id == node.id) else {
            if matches!(node.role, Role::Note { .. } | Role::Status) {
                let urgent = node.role == Role::Note { urgent: true };
                told.push(Told::Said { which, id: node.id, text: node.name.clone(), urgent });
            }
            continue;
        };
        if old.value != node.value {
            told.push(match node.value {
                Value::Chosen(true) => Told::Chosen(which, node.id),
                Value::Chosen(false) => continue,
                _ => Told::Value(which, node.id),
            });
        }
        if old.name != node.name {
            told.push(Told::Name(which, node.id));
        }
        if old.enabled != node.enabled {
            told.push(Told::Enabled(which, node.id));
        }
    }
    if before.len() != now.len() || before.iter().zip(now).any(|(a, b)| a.id != b.id) {
        told.push(Told::Changed(which));
    }
    told
}
