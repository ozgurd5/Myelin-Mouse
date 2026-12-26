//! The windows that are seen: how they come and go, their messages, and what is done with Windows after the state
//! changed.

use std::time::Duration;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromRect, MonitorFromWindow, HDC, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::Threading::{ExitProcess, GetStartupInfoW, STARTF_USESHOWWINDOW, STARTUPINFOW};
use windows::Win32::UI::Controls::SetScrollInfo;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled, ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;

use myelin_host::settings::Place;
use myelin_host::Connection;

use super::ask::{self, No};
use super::draw::{self, Face, Kit};
use super::state::{Asker, Do, Input, Second, State, Which, SAVE_TIMER};
use super::win::{self, New};
use super::{bar, explain, frame, Field, Frame, Question, Started, NAME};
use crate::controls::node::{Action, Id, Look, Value, What};
use crate::controls::paint;
use crate::controls::range::Say;
use crate::controls::sizes::LINE;
use crate::controls::surface::Surface;

const MAIN: PCWSTR = w!("MyelinMouse");
const PAGE: PCWSTR = w!("MyelinMousePage");
const FEATURES: PCWSTR = w!("MyelinMouseFeatures");
const FEATURES_STYLE: WINDOW_STYLE =
    WINDOW_STYLE(WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_THICKFRAME.0 | WS_VSCROLL.0);
/// In units: the smallest and the first size of the whole window, and those of Features inside.
pub(super) const SMALLEST: (i32, i32) = (960, 600);
pub(super) const FIRST: (i32, i32) = (1080, 760);
pub(super) const FEATURES_SIZE: (i32, i32) = (720, 620);
pub(super) const FEATURES_SMALLEST: (i32, i32) = (460, 240);
/// What Windows sends when the mouse has left; it has no name in the crate's list of messages.
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_MOUSEHOVER: u32 = 0x02A1;
/// Marks a part of the text in a field.
const EM_SETSEL: u32 = 0x00B1;

/// A screen, and what of it no taskbar takes.
struct Area {
    whole: RECT,
    free: RECT,
}

impl Area {
    fn of(screen: HMONITOR) -> Self {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: the structure knows its size and lives here.
        let _ = unsafe { GetMonitorInfoW(screen, &mut info) };
        Self { whole: info.rcMonitor, free: info.rcWork }
    }

    /// The wanted place where it fits, otherwise the middle, never larger than what is free.
    fn place(&self, wanted: Option<RECT>, first: (i32, i32)) -> RECT {
        let (room_x, room_y) = (self.free.right - self.free.left, self.free.bottom - self.free.top);
        let (width, height) = wanted.map_or(first, |r| (r.right - r.left, r.bottom - r.top));
        if let Some(r) = wanted.filter(|_| width <= room_x && height <= room_y) {
            return r;
        }
        let (width, height) = (width.min(room_x), height.min(room_y));
        let (left, top) = (self.free.left + (room_x - width) / 2, self.free.top + (room_y - height) / 2);
        RECT { left, top, right: left + width, bottom: top + height }
    }

    /// In a WINDOWPLACEMENT Windows counts from the corner of what is free, as if that were the corner of the screen.
    fn as_placement(&self, r: RECT) -> RECT {
        moved(r, self.whole.left - self.free.left, self.whole.top - self.free.top)
    }

    fn as_on_screen(&self, r: RECT) -> RECT {
        moved(r, self.free.left - self.whole.left, self.free.top - self.whole.top)
    }
}

fn moved(r: RECT, x: i32, y: i32) -> RECT {
    RECT { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y }
}

/// How whoever started the program wants its window.
fn wanted_show(quiet: bool) -> SHOW_WINDOW_CMD {
    if quiet {
        return SW_SHOWNOACTIVATE;
    }
    let mut info = STARTUPINFOW::default();
    // SAFETY: the structure lives here, and Windows fills it in.
    unsafe { GetStartupInfoW(&mut info) };
    if info.dwFlags.contains(STARTF_USESHOWWINDOW) {
        SHOW_WINDOW_CMD(i32::from(info.wShowWindow))
    } else {
        SW_SHOWNORMAL
    }
}

impl Frame {
    pub fn register_windows() {
        win::register(MAIN, Some(main_proc));
        win::register(PAGE, Some(page_proc));
        win::register(FEATURES, Some(features_proc));
        explain::register();
        super::menu::draw_all();
    }

    /// Opens the window, or brings the open one to the front.
    pub fn open_window(&self, started: Option<Started>) {
        if let Some(window) = self.read(|s| s.window(Which::Main)).flatten() {
            // SAFETY: only numbers are passed.
            unsafe {
                if win::is_small(window) {
                    let _ = ShowWindow(window, SW_RESTORE);
                } else if !win::is_visible(window) {
                    // Windows can leave a window unseen that it was told to show, and nothing else would bring it back.
                    let _ = ShowWindow(window, SW_SHOW);
                }
                // While a question is open the window can't be used, and the question is what has to be seen.
                let is_locked = !IsWindowEnabled(window).as_bool();
                let _ = SetForegroundWindow(if is_locked { GetLastActivePopup(window) } else { window });
            }
            return;
        }
        let show = wanted_show(started.is_some_and(|s| s.quiet));
        let new = New {
            class: MAIN,
            title: NAME,
            style: WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            extra: WINDOW_EX_STYLE::default(),
            place: None,
            parent: None,
            number: 0,
        };
        let Some(window) = win::create(&new) else { return };
        let page = win::create(&New {
            class: PAGE,
            title: "",
            style: WS_CHILD | WS_VISIBLE | WS_VSCROLL | WS_CLIPCHILDREN,
            place: Some(RECT::default()),
            parent: Some(window),
            number: 1,
            ..new
        });
        let Some(page) = page else { return };
        // SAFETY: only a number is passed.
        let dpi = unsafe { GetDpiForWindow(window) };
        self.dpi.set(dpi);
        win::no_animation(window);
        self.with(|s| {
            s.new_main(window, page, Kit::new(dpi, self.family));
            s.seen(true);
        });
        self.theme_windows();
        let place = self.last_place(window, show);
        // Everything is in its place before the window is seen.
        win::show_drawn(window, || {
            self.placing.set(true);
            // SAFETY: the structure is filled in and lives until the call returns.
            let _ = unsafe { SetWindowPlacement(window, &place) };
            if !win::is_visible(window) {
                // It comes behind another program's window, which may be the shadow of an open menu. If that goes
                // before Windows has done it, Windows says yes and leaves this one unseen.
                // SAFETY: only numbers are passed.
                let _ = unsafe { ShowWindow(window, SHOW_WINDOW_CMD(place.showCmd as i32)) };
            }
            self.placing.set(false);
            // Shown minimized, it has no size of its own yet, and gets one when it is brought back.
            self.input(Input::LayOut);
        });
        if show != SW_SHOWNOACTIVATE {
            // SAFETY: only a number is passed.
            let _ = unsafe { SetForegroundWindow(window) };
        }
        self.with(|s| {
            if let Some(worker) = &s.worker {
                worker.window_open(true);
            }
        });
    }

    /// Where the window was when it was closed, or in the middle of the screen where that place is gone.
    fn last_place(&self, window: HWND, show: SHOW_WINDOW_CMD) -> WINDOWPLACEMENT {
        let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let last = self.read(|s| s.model.settings().place).flatten();
        let wanted = last.filter(|p| p.visible_on(&win::screens())).map(|p| RECT {
            left: p.left,
            top: p.top,
            right: p.left + p.width,
            bottom: p.top + p.height,
        });
        // SAFETY: the structures know their size and live here.
        let screen = unsafe {
            let _ = GetWindowPlacement(window, &mut place);
            Area::of(match &wanted {
                Some(r) => MonitorFromRect(r, MONITOR_DEFAULTTONEAREST),
                None => MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY),
            })
        };
        let dip = |units| draw::scaled(units, self.dpi.get());
        place.rcNormalPosition = screen.as_placement(screen.place(wanted, (dip(FIRST.0), dip(FIRST.1))));
        let maximized = last.is_some_and(|p| p.maximized);
        let small = [SW_SHOWMINIMIZED, SW_MINIMIZE, SW_SHOWMINNOACTIVE].contains(&show);
        place.showCmd = match show {
            SW_SHOWNORMAL | SW_SHOWDEFAULT if maximized => SW_SHOWMAXIMIZED.0 as u32,
            _ => show.0 as u32,
        };
        if maximized && small {
            // A shortcut may ask for a minimized window: that is maximized once it is brought back.
            place.flags |= WPF_RESTORETOMAXIMIZED;
        }
        place
    }

    fn remember_place(&self, window: HWND) {
        let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        // SAFETY: the structure knows its size and lives here.
        if unsafe { GetWindowPlacement(window, &mut place) }.is_err() {
            return;
        }
        // SAFETY: only a number is passed.
        let screen = Area::of(unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) });
        let r = screen.as_on_screen(place.rcNormalPosition);
        let small = place.showCmd == SW_SHOWMINIMIZED.0 as u32;
        let maximized =
            place.showCmd == SW_SHOWMAXIMIZED.0 as u32 || (small && place.flags.contains(WPF_RESTORETOMAXIMIZED));
        let place = Place { left: r.left, top: r.top, width: r.right - r.left, height: r.bottom - r.top, maximized };
        self.with(|s| s.model.store().remember_place(place));
    }

    /// Closes the window; the program goes on in the tray.
    pub fn close_window(&self) {
        let Some(window) = self.read(|s| s.window(Which::Main)).flatten() else { return };
        self.remember_place(window);
        win::hide(window); // gone at once
        let kept = self.with(|s| {
            s.model.store().save_waiting();
            s.seen(false);
            if let Some(worker) = &s.worker {
                worker.window_open(false);
            }
            (s.main.take(), s.features.take())
        });
        // SAFETY: only a number is passed. Its page, fields, tooltip and Features go with it.
        let _ = unsafe { DestroyWindow(window) };
        drop(kept);
        self.fields.borrow_mut().clear();
        self.tip.take();
        self.explanation.take();
    }

    /// The one way out: the window goes at once, then what is remembered is saved, a change that has begun is finished,
    /// and the icon goes.
    pub fn leave(&self, within: Duration) -> ! {
        // Whoever starts the program now does not find it any more, and waits for its end.
        win::set_text(self.hidden.get(), "");
        self.close_window();
        let ending = self.with(|s| {
            s.model.store().save_waiting();
            (s.worker.take(), s.background.take())
        });
        if let Some((worker, background)) = ending {
            drop(background);
            if let Some(worker) = worker {
                // What the mouse did not take in this time is lost; nobody is there any more who could be told.
                let _ = worker.finish(within);
            }
        }
        // SAFETY: nothing is left to be tidied that Windows does not take back anyway.
        unsafe { ExitProcess(0) }
    }

    /// The menu beside the clock can open before there is any window.
    pub fn color_menus(&self) {
        win::dark_menus(self.colors.get().dark);
    }

    /// Windows' own parts of the windows in the colors of the theme.
    fn theme_windows(&self) {
        let theme = self.read(|s| (s.theme, s.window(Which::Main), s.window(Which::Page), s.window(Which::Features)));
        let Some((theme, main, page, features)) = theme else { return };
        self.colors.set(theme);
        // In high contrast Windows colors its own parts itself.
        win::dark_menus(theme.dark);
        for window in [main, features].into_iter().flatten() {
            win::dark_title(window, theme.dark);
        }
        for window in [page, features].into_iter().flatten() {
            win::dark_parts(window, theme.dark);
        }
        if let Ok(fields) = self.fields.try_borrow() {
            for field in fields.iter() {
                win::redraw(field.window, None);
            }
        }
        for window in [main, page, features].into_iter().flatten() {
            win::redraw(window, None);
        }
    }

    pub(super) fn perform(&self, what: Do) {
        let window = |which| self.read(|s| s.window(which)).flatten();
        match what {
            Do::Title(title) => {
                if let Some(window) = window(Which::Main) {
                    win::set_text(window, &title);
                }
            }
            Do::PlacePage(place, note) => {
                if let Some(window) = window(Which::Page) {
                    win::move_child(window, place);
                    let size = SIZE { cx: place.right - place.left, cy: place.bottom - place.top };
                    win::open_at(window, size, note.map(|r| moved(r, -place.left, -place.top)));
                }
                if let Some(window) = window(Which::Main) {
                    win::redraw(window, None);
                }
            }
            Do::ScrollBar(which) => {
                let numbers = self.read(|s| s.surface(which).map(|s| (s.high, s.seen, s.down)).zip(s.window(which)));
                if let Some(((high, seen, down), window)) = numbers.flatten() {
                    // Features shows it always, grey when there is nothing to scroll; the page only when it is needed.
                    let always = if which == Which::Features { SIF_DISABLENOSCROLL } else { SCROLLINFO_MASK(0) };
                    let info = SCROLLINFO {
                        cbSize: size_of::<SCROLLINFO>() as u32,
                        fMask: SIF_PAGE | SIF_POS | SIF_RANGE | always,
                        nMin: 0,
                        nMax: high - 1,
                        nPage: seen.max(1) as u32,
                        nPos: down,
                        nTrackPos: 0,
                    };
                    // SAFETY: the structure knows its size and lives until the call returns.
                    unsafe { SetScrollInfo(window, SB_VERT, &info, true) };
                }
            }
            Do::Fields => self.place_fields(),
            Do::FocusByItself(which, id) => {
                // SAFETY: no parameters.
                let active = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() };
                if window(Which::Features).is_none_or(|features| features != active) {
                    self.perform(Do::Focus(which, Some(id)));
                }
            }
            Do::Focus(which, id) => {
                let Some(window) = window(which) else { return };
                let field =
                    id.and_then(|id| self.fields.try_borrow().ok()?.iter().find(|f| f.id == id).map(|f| f.window));
                // Only within the program: another one keeps the keyboard.
                let to = field.unwrap_or(window);
                // SAFETY: no parameters.
                if unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() } != to {
                    win::focus(to);
                }
                if let Some(id) = id {
                    self.tell_focus(which, id);
                }
            }
            Do::Capture(window) => {
                // SAFETY: only a number is passed.
                unsafe { SetCapture(window) };
            }
            Do::Release => {
                // SAFETY: no parameters.
                let _ = unsafe { ReleaseCapture() };
            }
            Do::Track(window) => win::track(window),
            Do::Tip(id) => self.show_tip(id),
            Do::Explain(id) => self.explain(id),
            Do::ShowFeatures(true) => self.open_features(),
            Do::ShowFeatures(false) => self.close_features(),
            Do::Themed => self.theme_windows(),
            Do::TakeField(id) => self.take_field(id),
            Do::ResetField(id) => {
                if let Some((window, text)) = self.field(id) {
                    win::set_text(window, &text);
                    win::send(window, EM_SETSEL, 0, -1);
                }
            }
            Do::Tell(told) => self.tell(told),
            Do::Copy(text) => self.input(Input::Copied(win::copy(self.hidden.get(), &text))),
            Do::OpenWindow => self.open_window(None),
            Do::CloseWindow => self.close_window(),
            Do::Leave(within) => self.leave(within),
            Do::Menu(asker, rows, at, side) => {
                let owner = match asker {
                    Asker::Background => None,
                    _ => window(Which::Main),
                };
                let owner = owner.unwrap_or_else(|| {
                    // A menu of the tray belongs to no window that is seen, and only closes by itself in the front.
                    // SAFETY: only a number is passed.
                    let _ = unsafe { SetForegroundWindow(self.hidden.get()) };
                    self.hidden.get()
                });
                let chosen = super::menu::choose(owner, &rows, at, side);
                if owner == self.hidden.get() {
                    // Windows wants it so for a menu beside the clock. The next one could close at once otherwise.
                    win::post(owner, WM_NULL, 0, 0);
                }
                self.input(Input::MenuClosed(asker, chosen));
            }
            Do::Ask(asker, question) => self.ask(asker, &question),
        }
    }

    // --- Windows' own fields

    /// One of Windows' fields for each on the page, there where the page has it now.
    fn place_fields(&self) {
        let wanted = self.read(|s| {
            let main = s.main.as_ref()?;
            let fields: Vec<_> = main
                .page
                .nodes
                .iter()
                .filter(|n| n.has_window())
                .map(|n| {
                    // While a slider is moved, its box shows where the knob is.
                    let moved = main.page.drag.and_then(|(id, to)| Some((main.page.node(id)?.shown_in?, to)));
                    let text = match (&n.value, moved) {
                        (_, Some(((id, Say(say)), to))) if id == n.id => say(to),
                        (Value::Words(text), _) => text.clone(),
                        _ => String::new(),
                    };
                    (n.id, n.place, text, n.look == Look::Field { number: true })
                })
                .collect();
            let high = main.kit.px(LINE);
            Some((main.page_window, main.page.down, fields, main.kit.font(Face::Words), high, main.kit.px(8)))
        });
        let Some((page, down, wanted, font, high, edge)) = wanted.flatten() else { return };
        // A field that comes, goes or is moved can send messages that lead here again.
        let Ok(mut fields) = self.fields.try_borrow_mut() else {
            self.waiting.borrow_mut().push_back(Input::LayOut);
            return;
        };
        fields.retain(|field| {
            let stays = wanted.iter().any(|(id, ..)| *id == field.id);
            if !stays {
                // SAFETY: only a number is passed.
                let _ = unsafe { DestroyWindow(field.window) };
            }
            stays
        });
        for (id, r, text, number) in wanted {
            let top = r.top - down + (r.bottom - r.top - high) / 2;
            let place = RECT { left: r.left + edge, top, right: r.right - edge, bottom: top + high };
            let at = fields.iter().position(|f| f.id == id).or_else(|| {
                let window = win::create(&New {
                    class: w!("EDIT"),
                    title: &text,
                    style: WS_CHILD
                        | WS_VISIBLE
                        | WINDOW_STYLE((if number { ES_AUTOHSCROLL | ES_RIGHT } else { ES_AUTOHSCROLL }) as u32),
                    extra: WINDOW_EX_STYLE::default(),
                    place: Some(place),
                    parent: Some(page),
                    number: 100 + fields.len(),
                })?;
                fields.push(Field { id, window, text: text.clone(), named: String::new() });
                Some(fields.len() - 1)
            });
            let Some(field) = at.map(|at| &mut fields[at]) else { continue };
            win::send(field.window, WM_SETFONT, font.0 as usize, 0);
            if win::place_of(field.window) != win_rect(page, place) {
                win::move_child(field.window, place);
            }
            // What is being typed stays until it is taken or given up.
            let untouched = win::text_of(field.window) == field.text;
            if text != field.text {
                field.text.clone_from(&text);
                if untouched {
                    win::set_text(field.window, &text);
                }
            }
        }
        drop(fields);
        if self.read(|s| s.is_read) == Some(true) {
            self.name_fields();
        }
    }

    fn field(&self, id: Id) -> Option<(HWND, String)> {
        self.fields.try_borrow().ok()?.iter().find(|f| f.id == id).map(|f| (f.window, f.text.clone()))
    }

    fn take_field(&self, id: Id) {
        let Some((window, before)) = self.field(id) else { return };
        let text = win::text_of(window);
        if text != before {
            // Until the answer comes the field shows what is so; a text that is none comes back to it that way too.
            win::set_text(window, &before);
            self.input(Input::Acted(Which::Page, Action { id, what: What::Typed(text) }));
        }
        win::send(window, EM_SETSEL, 0, -1);
    }

    // --- Tooltip, question

    fn show_tip(&self, id: Option<Id>) {
        let Some(owner) = self.read(|s| s.window(Which::Main)).flatten() else { return };
        // Windows measures and places it with messages of its own; none of them reaches the state while this is read.
        let Ok(mut tip) = self.tip.try_borrow_mut() else { return };
        self.read(|s| {
            let node = id.and_then(|id| s.node(Which::Main, id));
            let (Some(main), Some(node)) = (&s.main, node) else { return tip.hide(owner) };
            let r = node.place;
            let at = win::on_screen(owner, (r.left + r.right) / 2, r.bottom + main.kit.px(4));
            tip.show(owner, &main.kit, s.theme.dark, node.tip.as_deref().unwrap_or_default(), at);
        });
    }

    fn ask(&self, asker: Asker, question: &Question) {
        let owner = self.read(|s| (s.window(Which::Main), s.window(Which::Features)));
        let (main, features) = owner.unwrap_or_default();
        // One at a time: what else is asked meanwhile, as from the tray, is answered with no.
        if self.with(|s| std::mem::replace(&mut s.asking, true)) == Some(true) {
            let no = Action { id: question.id, what: What::Answered(None) };
            return self.input(Input::Answered(asker, no));
        }
        // Windows keeps only the owner from being used meanwhile.
        if let Some(window) = features {
            // SAFETY: only numbers are passed.
            let _ = unsafe { EnableWindow(window, false) };
        }
        let answer = ask::ask(main, &question.title, &question.text, &question.buttons, No::Cancel);
        if let Some(window) = features {
            // SAFETY: only numbers are passed.
            let _ = unsafe { EnableWindow(window, true) };
        }
        self.with(|s| s.asking = false);
        self.input(Input::Answered(asker, Action { id: question.id, what: What::Answered(answer) }));
    }

    // --- Features

    fn open_features(&self) {
        let Some(owner) = self.read(|s| s.window(Which::Main).filter(|_| s.features.is_none())).flatten() else {
            return;
        };
        let new = New {
            class: FEATURES,
            title: "Features",
            style: FEATURES_STYLE,
            extra: WINDOW_EX_STYLE::default(),
            place: Some(RECT::default()),
            parent: Some(owner),
            number: 0,
        };
        let Some(window) = win::create(&new) else { return };
        let dpi = self.dpi.get();
        let kit = Kit::new(dpi, self.family);
        let mut r = RECT { left: 0, top: 0, right: kit.px(FEATURES_SIZE.0), bottom: kit.px(FEATURES_SIZE.1) };
        // SAFETY: the rectangle lives here.
        let _ = unsafe { AdjustWindowRectExForDpi(&mut r, FEATURES_STYLE, false, WINDOW_EX_STYLE::default(), dpi) };
        let (o, size) = (win::place_of(owner), SIZE { cx: r.right - r.left, cy: r.bottom - r.top });
        self.with(|s| {
            s.features = Some(Second { window, kit, surface: Surface::default(), width: 0 });
            s.lay_out(); // its button is marked
        });
        self.theme_windows();
        let (left, top) = ((o.left + o.right - size.cx) / 2, (o.top + o.bottom - size.cy) / 2);
        win::place_whole(window, left, top, size, win::work_area(owner));
        win::no_animation(window);
        let front = win::is_front(owner);
        win::show_drawn(window, || {
            // SAFETY: only numbers are passed.
            let _ = unsafe { ShowWindow(window, if front { SW_SHOW } else { SW_SHOWNOACTIVATE }) };
        });
        win::focus(window);
    }

    fn close_features(&self) {
        let Some(side) = self.with(|s| s.features.take()).flatten() else { return };
        // SAFETY: only a number is passed.
        let _ = unsafe { DestroyWindow(side.window) };
        self.input(Input::LayOut);
        self.input(Input::Focus(Which::Main, None));
    }

    /// Presses a button for a screen reader, once its question is answered.
    pub(super) fn press_soon(&self, which: Which, id: Id) {
        self.soon.borrow_mut().push((which, id));
        win::post(self.hidden.get(), super::hidden::PRESS, 0, 0);
    }

    // --- Messages of all three

    fn paint(&self, window: HWND, which: Which) {
        let drawn = self.read(|s: &State| {
            let (Some(surface), focus) = (s.surface(which), s.focus) else { return false };
            let kit = match which {
                Which::Features => s.features.as_ref().map(|f| &f.kit),
                _ => s.main.as_ref().map(|m| &m.kit),
            };
            let Some(kit) = kit else { return false };
            let focus = (focus.0 == which && !s.asking).then_some((focus.1, s.by_keyboard));
            draw::paint(window, kit, surface.down, |c| {
                if which == Which::Main {
                    let size = s.main.as_ref().map_or((0, 0), |m| m.size);
                    bar::grounds(c, &s.theme, size.0, size.1);
                } else {
                    c.fill(c.part, s.theme.back);
                }
                let dimmed = which == Which::Page && s.model.connection() == Connection::Lost;
                let theme = if dimmed { &s.theme.dimmed() } else { &s.theme };
                paint::nodes(c, theme, surface, focus);
            });
            true
        });
        if drawn != Some(true) {
            // Nothing to draw with now. Asked again and again, Windows would not come to anything else.
            // SAFETY: only a number is passed.
            let _ = unsafe { windows::Win32::Graphics::Gdi::ValidateRect(Some(window), None) };
            if drawn.is_none() {
                self.waiting.borrow_mut().push_back(Input::LayOut);
            }
        }
    }

    /// The messages that all windows deal with in the same way. `None` leaves one to Windows.
    fn message(&self, window: HWND, which: Which, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let (x, y) = (i32::from(lp.0 as i16), i32::from((lp.0 >> 16) as i16));
        match message {
            WM_PAINT => self.paint(window, which),
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_MOUSEMOVE => self.input(Input::Moved(which, x, y)),
            WM_MOUSEHOVER => self.input(Input::Rested(which, x, y)),
            WM_MOUSELEAVE => self.input(Input::Left(which)),
            // The second press of a double click is a press like any other: the windows do not ask for double clicks.
            WM_LBUTTONDOWN => self.input(Input::Pressed(which, x, y)),
            WM_LBUTTONUP => self.input(Input::Released(which, x, y)),
            // Taking it twice tells this too, and then nothing is lost.
            WM_CAPTURECHANGED if lp.0 == window.0 as isize => {}
            WM_CAPTURECHANGED => self.input(Input::PointerLost(which)),
            WM_MOUSEWHEEL => self.input(Input::Wheel(which, i32::from((wp.0 >> 16) as i16))),
            WM_VSCROLL => {
                let numbers = self.read(|s| {
                    let kit = if which == Which::Features { &s.features.as_ref()?.kit } else { &s.main.as_ref()?.kit };
                    s.surface(which).map(|surface| (surface.down, surface.seen, kit.px(LINE)))
                });
                let (down, seen, line) = numbers.flatten()?;
                let to = match SCROLLBAR_COMMAND((wp.0 & 0xFFFF) as i32) {
                    SB_LINEUP => down - line,
                    SB_LINEDOWN => down + line,
                    // Of the menu that Windows' scroll bar has.
                    SB_TOP => 0,
                    SB_BOTTOM => i32::MAX,
                    SB_PAGEUP => down - (seen - line).max(line),
                    SB_PAGEDOWN => down + (seen - line).max(line),
                    SB_THUMBTRACK => {
                        let mut info = SCROLLINFO {
                            cbSize: size_of::<SCROLLINFO>() as u32,
                            fMask: SIF_TRACKPOS,
                            ..Default::default()
                        };
                        // SAFETY: the structure knows its size and lives here.
                        let _ = unsafe { GetScrollInfo(window, SB_VERT, &mut info) };
                        info.nTrackPos
                    }
                    _ => down,
                };
                self.input(Input::ScrollTo(which, to));
            }
            WM_SETFOCUS => self.input(Input::Focus(which, None)),
            WM_KILLFOCUS => self.input(Input::KeysGone),
            WM_SYSCOMMAND if wp.0 & 0xFFF0 == SC_KEYMENU as usize && lp.0 == 0 => {
                // Alt alone would go to a menu bar. There is none, and the next key would be swallowed.
            }
            WM_GETOBJECT => return self.object(window, which, wp, lp),
            WM_DESTROY => {
                self.forget_object(window);
                return None;
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn main_message(&self, window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match message {
            WM_SIZE => {
                if wp.0 as u32 != SIZE_MINIMIZED {
                    self.input(Input::Sized(Which::Main, i32::from(lp.0 as i16), i32::from((lp.0 >> 16) as i16)));
                }
                self.save_soon(window);
            }
            WM_MOVE => {
                self.save_soon(window);
                if self.read(|s| s.explained.is_some()) == Some(true) {
                    self.input(Input::LayOut); // the text behind "?" goes along
                }
            }
            WM_GETMINMAXINFO => smallest(window, lp, SMALLEST, self.dpi.get()),
            #[cfg(feature = "recorded")]
            WM_WINDOWPOSCHANGING => {
                self.about_to_show(lp);
                return None;
            }
            WM_DPICHANGED => {
                let dpi = (wp.0 & 0xFFFF) as u32;
                self.dpi.set(dpi);
                self.input(Input::Scale(Which::Main, dpi));
                if !self.placing.get() {
                    // SAFETY: with this message Windows gives a rectangle that lives until it is answered.
                    win::move_to(window, unsafe { *(lp.0 as *const RECT) });
                }
            }
            WM_TIMER => {
                win::stop_timer(window, wp.0);
                if wp.0 == SAVE_TIMER {
                    self.remember_place(window);
                }
                self.input(Input::Timer(wp.0));
            }
            WM_ACTIVATE => {
                self.input(Input::ToFront(wp.0 & 0xFFFF != WA_INACTIVE as usize));
                return None;
            }
            // The next thing after the menu or the title was used.
            WM_INITMENU => {
                self.input(Input::KeysGone);
                return None;
            }
            WM_CLOSE => self.input(Input::Close),
            WM_QUERYENDSESSION => return Some(LRESULT(1)),
            WM_ENDSESSION => self.end_session(wp, lp),
            _ => return self.message(window, Which::Main, message, wp, lp),
        }
        Some(LRESULT(0))
    }

    /// The place is noted a moment after the last change, so that a sudden end does not lose it.
    fn save_soon(&self, window: HWND) {
        if win::is_visible(window) && !self.placing.get() {
            win::timer(window, SAVE_TIMER, 300);
        }
    }

    /// Windows or the setup wants the program to end. What was asked is over then, whatever is open.
    pub(super) fn end_session(&self, wp: WPARAM, lp: LPARAM) {
        if wp.0 != 0 {
            let setup = lp.0 as u32 & ENDSESSION_CLOSEAPP != 0;
            self.input(Input::End(Duration::from_secs(if setup { 10 } else { 2 })));
        }
    }

    fn page_message(&self, window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match message {
            WM_CTLCOLOREDIT => {
                let t = self.colors.get();
                return Some(LRESULT(draw::field_colors(HDC(wp.0 as *mut _), t.field, t.text)));
            }
            WM_COMMAND => {
                let field = HWND(lp.0 as *mut _);
                let id = self.fields.try_borrow().ok()?.iter().find(|f| f.window == field).map(|f| f.id)?;
                match (wp.0 >> 16) as u32 {
                    EN_SETFOCUS => self.input(Input::InField(id)),
                    EN_KILLFOCUS => self.take_field(id),
                    _ => return None,
                }
            }
            _ => return self.message(window, Which::Page, message, wp, lp),
        }
        Some(LRESULT(0))
    }

    fn features_message(&self, window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match message {
            WM_SIZE => {
                let (width, height) = (i32::from(lp.0 as i16), i32::from((lp.0 >> 16) as i16));
                self.input(Input::Sized(Which::Features, width, height));
            }
            WM_GETMINMAXINFO => smallest(window, lp, FEATURES_SMALLEST, self.dpi.get()),
            WM_DPICHANGED | WM_DISPLAYCHANGE => {
                // The size stays the person's as far as the screen has room for it.
                let mut r = win::place_of(window);
                if message == WM_DPICHANGED {
                    self.input(Input::Scale(Which::Features, (wp.0 & 0xFFFF) as u32));
                    // SAFETY: with this message Windows gives a rectangle that lives until it is answered.
                    r = unsafe { *(lp.0 as *const RECT) };
                }
                // SAFETY: the rectangle lives until the call returns.
                let work = win::work_area_of(unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST) });
                win::place_whole(window, r.left, r.top, SIZE { cx: r.right - r.left, cy: r.bottom - r.top }, work);
            }
            // It keeps the keyboard, though nothing in it takes one: given to the window behind, that would come to the
            // front with it, in the middle of a press on the cross or the scroll bar.
            WM_SETFOCUS => {}
            WM_CLOSE => self.perform(Do::ShowFeatures(false)),
            _ => return self.message(window, Which::Features, message, wp, lp),
        }
        Some(LRESULT(0))
    }
}

/// Where a part of a window lies on the screen.
fn win_rect(window: HWND, r: RECT) -> RECT {
    let p = win::on_screen(window, r.left, r.top);
    RECT { left: p.x, top: p.y, right: p.x + r.right - r.left, bottom: p.y + r.bottom - r.top }
}

/// The answer to `WM_GETMINMAXINFO`: never larger than what the screen has room for.
fn smallest(window: HWND, lp: LPARAM, units: (i32, i32), dpi: u32) {
    let work = win::work_area(window);
    let size = POINT {
        x: draw::scaled(units.0, dpi).min(work.right - work.left),
        y: draw::scaled(units.1, dpi).min(work.bottom - work.top),
    };
    // SAFETY: with this message Windows gives the structure, which lives until it is answered.
    unsafe { (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = size };
}

type Handler = fn(&Frame, HWND, u32, WPARAM, LPARAM) -> Option<LRESULT>;

/// Before the frame is there, and for what it has no use for, Windows does what it does with every window.
fn answer(handler: Handler, window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    frame()
        .and_then(|frame| handler(frame, window, message, wp, lp))
        .unwrap_or_else(|| win::default(window, message, wp, lp))
}

unsafe extern "system" fn main_proc(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    answer(Frame::main_message, window, message, wp, lp)
}

unsafe extern "system" fn page_proc(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    answer(Frame::page_message, window, message, wp, lp)
}

unsafe extern "system" fn features_proc(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    answer(Frame::features_message, window, message, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, width: i32, height: i32) -> RECT {
        RECT { left, top, right: left + width, bottom: top + height }
    }

    #[test]
    fn a_taskbar_at_the_left_or_the_top_does_not_move_the_window() {
        // The second screen, with a taskbar 60 wide at its left and one 40 high at its top.
        let screen = Area { whole: rect(1920, 0, 1920, 1080), free: rect(1980, 40, 1860, 1040) };
        let last = rect(2100, 90, 1010, 710);
        assert_eq!(screen.place(Some(last), (1080, 760)), last);
        assert_eq!(screen.as_placement(last), rect(2040, 50, 1010, 710));
        assert_eq!(screen.as_on_screen(screen.as_placement(last)), last, "kept as it was");
        assert_eq!(screen.place(None, (1080, 760)), rect(2370, 180, 1080, 760), "in the middle of what is free");
        assert_eq!(screen.place(Some(rect(1980, 40, 4000, 3000)), (1080, 760)), screen.free, "never larger");
    }
}
