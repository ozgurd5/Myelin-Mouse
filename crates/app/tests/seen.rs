//! What a person sees and does: the program on the visible screen, used with the real pointer and the real keyboard,
//! though with the recorded mouse behind it. Windows draws its own parts, such as menus, only there, and only there a
//! press goes the whole way through activation, title and scroll bars. The other tests send messages to windows that
//! nobody sees, and know nothing of either.
//!
//! It goes through everything that can be seen and pressed: in the dark theme and in the smallest window all of it, in
//! the light one how it looks, and once more as Windows starts the program, with nothing but its icon in the taskbar.
//! Whatever stands on the screen has to be what the window draws when it is asked to.
//!
//! It takes the pointer for a few minutes, so only `tools\check.ps1 -Screen` starts it. Beside its icon in the taskbar,
//! and the arrow that hides it, it presses nothing that is not the program's own, and ends at once when somebody moves
//! the mouse. It never presses *Copy*, as the clipboard is a person's own.

mod common;

use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread::sleep;
use std::time::Duration;

use common::hand::{mouse, num_lock, pointer, Hand, ALT_GR, CTRL, SHIFT, SOMEBODY, WIN};
use common::parts::Part;
use common::picture::Picture;
use common::{at, inside, is_visible, place, post, program, send, start_this, until, until_so, windows_of, App, Home};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{Shell_NotifyIconGetRect, NOTIFYICONIDENTIFIER};
use windows::Win32::UI::WindowsAndMessaging::*;

const SCREENS: [&str; 6] = ["Overview", "Performance", "Buttons", "Lighting", "Power", "Device"];
const EXPLANATION: &str = "MyelinMouseExplanation";

type Step = (&'static str, fn(&Hand));

fn a_while(ms: u64) {
    sleep(Duration::from_millis(ms));
}

// ---- What stands on the screen

/// What is told of a run stands there, line by line.
#[allow(clippy::print_stderr)]
fn tell(line: &str) {
    eprintln!("  {line}");
    // Beside the pictures it can still be read when the window it was told in is gone.
    if let Some(folder) = std::env::var_os("MYELIN_PICTURES") {
        let file = std::fs::OpenOptions::new().create(true).append(true).open(PathBuf::from(folder).join("told.txt"));
        let _ = file.and_then(|mut file| writeln!(file, "{line}"));
    }
}

fn is_dark(app: &App) -> bool {
    app.state()["theme"] == "dark"
}

/// Keeps a picture of what stands there, with the theme in its name.
fn keep(hand: &Hand, picture: &Picture, name: &str) {
    picture.keep(&format!("{}-{}", if is_dark(hand.app) { "dark" } else { "light" }, name.replace(' ', "-")));
}

/// Something that Windows draws itself: it has words in it, and the ground of the theme.
#[track_caller]
fn is_drawn(hand: &Hand, window: HWND, name: &str) {
    // Windows lets some of its menus come slowly.
    a_while(500);
    let r = place(window);
    hand.is_ours(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 });
    let picture = Picture::of_the_screen(r);
    keep(hand, &picture, name);
    assert!(picture.colors() > 5, "{name}: nothing stands in it");
    let bright = picture.bright();
    if is_dark(hand.app) {
        assert!(bright < 12, "{name}: {bright}% of it is bright, though it is dark");
    } else {
        assert!(bright > 50, "{name}: only {bright}% of it is bright, though it is light");
    }
}

/// What a person sees of this window is what it draws when it is asked. The keyboard may not be in a field, where a
/// line blinks.
#[track_caller]
fn is_as_drawn(hand: &Hand, window: HWND, name: &str) {
    let mut others = 0;
    for _ in 0..20 {
        let (seen, drawn) = (Picture::of_the_screen(inside(window)), Picture::of(window, false));
        others = seen.others(&drawn);
        if others == 0 {
            assert!(seen.colors() > 10, "{name}: nothing stands in it");
            return keep(hand, &seen, name);
        }
        a_while(50);
    }
    keep(hand, &Picture::of_the_screen(inside(window)), &format!("{name}, on the screen"));
    keep(hand, &Picture::of(window, false), &format!("{name}, as drawn"));
    panic!("{name}: {others} points on the screen are not what the window draws");
}

/// A place in the window where nothing is.
fn nowhere(app: &App) -> (i32, i32) {
    let r = inside(app.window);
    (r.left + 60, r.bottom - 60)
}

#[track_caller]
fn look(hand: &Hand, name: &str) {
    hand.takes_note();
    hand.go(nowhere(hand.app));
    hand.app.settle();
    is_as_drawn(hand, hand.app.window, name);
}

// ---- Menus and windows

fn menus(app: &App) -> Vec<HWND> {
    windows_of(app.id(), "#32768").into_iter().filter(|&w| is_visible(w)).collect()
}

#[track_caller]
fn menu(hand: &Hand) -> HWND {
    until("the menu", || menus(hand.app).first().copied())
}

/// The middle of a row of a menu on the screen.
#[track_caller]
fn row(menu: HWND, text: &str) -> (i32, i32) {
    const MN_GETHMENU: u32 = 0x01E1;
    let handle = HMENU(send(menu, MN_GETHMENU, 0, 0) as *mut _);
    // SAFETY: the menu is open; the buffer and the rectangle live here.
    unsafe {
        for i in 0..GetMenuItemCount(Some(handle)) as u32 {
            let mut buffer = [0u16; 200];
            let long = GetMenuStringW(handle, i, Some(&mut buffer), MF_BYPOSITION) as usize;
            if String::from_utf16_lossy(&buffer[..long]).starts_with(text) {
                let mut r = RECT::default();
                GetMenuItemRect(None, handle, i, &mut r).expect("the place of the row");
                return ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            }
        }
    }
    panic!("no row {text}");
}

#[track_caller]
fn beside(hand: &Hand) {
    hand.click(nowhere(hand.app));
    until_so("a press beside it closes the menu", || menus(hand.app).is_empty());
}

/// Looks at the open menu, and closes it whatever it looks like.
#[track_caller]
fn look_and_close(hand: &Hand, name: &str) {
    let menu = menu(hand);
    let seen = catch_unwind(AssertUnwindSafe(|| is_drawn(hand, menu, name)));
    beside(hand);
    seen.unwrap_or_else(|why| std::panic::resume_unwind(why));
}

/// A button of the bar: 0 the three dots, 1 Features, 2 Refresh.
fn of_the_bar(app: &App, from_right: i32) -> (i32, i32) {
    let (r, (x, y)) = (inside(app.window), common::button(app, from_right));
    (r.left + x, r.top + y)
}

/// Presses a row of the menu behind the three dots.
#[track_caller]
fn from_the_menu(hand: &Hand, text: &str) {
    hand.click(of_the_bar(hand.app, 0));
    let at = row(menu(hand), text);
    hand.click(at);
    until_so("the menu is gone", || menus(hand.app).is_empty());
}

fn position(window: HWND) -> i32 {
    let mut info = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_POS, ..Default::default() };
    // SAFETY: the structure knows its size and lives here.
    let _ = unsafe { GetScrollInfo(window, SB_VERT, &mut info) };
    info.nPos
}

/// Drags the scroll bar of a window by its thumb, which is at the top.
#[track_caller]
fn drag_the_bar(hand: &Hand, window: HWND) {
    let (whole, r) = (place(window), inside(window));
    let x = (r.right + whole.right.min(r.right + 17)) / 2;
    let before = position(window);
    hand.drag((x, r.top + 17 + 12), (x, r.top + 17 + 92));
    let after = position(window);
    assert!(after > before, "the page went from {before} to {after}");
    hand.go((r.left + 60, r.bottom - 60));
}

fn cross(window: HWND) -> (i32, i32) {
    let r = place(window);
    (r.right - 8 - 20, r.top + 8 + 10)
}

#[track_caller]
fn features(hand: &Hand) {
    let app = hand.app;
    let window = until("Features", || app.features());
    a_while(300);
    assert_eq!(hand.front(), Some(window), "Features is in front and has the keyboard");
    let r = inside(window);
    hand.go(((r.left + r.right) / 2, (r.top + r.bottom) / 2));
    is_as_drawn(hand, window, "Features");
    hand.wheel(-3);
    assert!(position(window) > 0, "the wheel");
    hand.key(VK_HOME);
    until_so("a key of the real keyboard", || position(window) == 0);
    drag_the_bar(hand, window);
    is_as_drawn(hand, window, "Features, further down");
    hand.click(cross(window));
    until_so("its cross closes it", || app.features().is_none());
}

/// The open question: it is in front, on Cancel, and looks as the theme wants it.
#[track_caller]
fn question(hand: &Hand, name: &str) -> HWND {
    let dialog = until("the question", || hand.app.dialog().filter(|&w| is_visible(w)));
    a_while(400);
    assert_eq!(hand.front(), Some(dialog), "the question is in front");
    let picture = Picture::of_the_screen(place(dialog));
    keep(hand, &picture, name);
    assert!(picture.colors() > 10, "{name}: nothing stands in it");
    dialog
}

/// Presses a button of the open question.
#[track_caller]
fn answer(hand: &Hand, name: &str, button: &str) {
    question(hand, name);
    let found = hand.app.question().place_of(button);
    hand.click(((found.left + found.right) / 2, (found.top + found.bottom) / 2));
    until_so("the question closes", || hand.app.dialog().is_none());
}

// ---- What is done on a screen

/// Opens a screen with its row in the list.
#[track_caller]
fn open(hand: &Hand, screen: &str) {
    hand.press(&hand.app.list("Screens").choice(screen));
    until_so(screen, || hand.app.state()["screen"] == screen);
}

#[track_caller]
fn is_written(app: &App) {
    until_so("everything is written", || app.state()["writing"].as_object().is_some_and(|all| all.is_empty()));
}

/// Presses each of these, and sees that it is the chosen one then.
#[track_caller]
fn each_of(hand: &Hand, group: &str) {
    for name in hand.app.group(group).choices() {
        hand.press(&hand.app.group(group).choice(&name));
        until_so(&format!("{group}: {name}"), || hand.app.group(group).choice(&name).is_chosen());
        is_written(hand.app);
    }
}

/// Takes the knob of a slider where it is, and drags it to this part of the line.
#[track_caller]
fn slide(hand: &Hand, slider: &Part, to: f64) {
    let told = slider.told();
    let number = |name: &str| told["number"][name].as_f64().unwrap_or_default();
    let before = slider.number();
    let r = hand.place(slider);
    let middle = (r.top + r.bottom) / 2;
    let x = |part: f64| r.left + 5 + (f64::from(r.right - r.left - 10) * part) as i32;
    // Of a line that is no scale of even steps the middle does as well: a press there takes the knob along.
    let from = (before - number("low")) / (number("high") - number("low"));
    let from = if (0.0..=1.0).contains(&from) { from } else { 0.5 };
    hand.drag((x(from), middle), (x(to), middle));
    until_so(&format!("{slider:?} stands elsewhere"), || slider.number() != before);
    is_written(hand.app);
}

/// Presses into a field, types with the real keyboard and presses `Enter`.
#[track_caller]
fn enter(hand: &Hand, field: &str, text: &str) {
    let field = hand.app.field(field);
    hand.press(&field);
    hand.types(text);
    until_so(&format!("{text} stands in {field:?}"), || field.text().eq_ignore_ascii_case(text));
    hand.key(VK_RETURN);
    is_written(hand.app);
}

fn boxes(hand: &Hand, name: &str) {
    let check = hand.app.check(name);
    let before = check.is_ticked();
    for wanted in [!before, before] {
        hand.press(&check);
        until_so(name, || check.is_ticked() == wanted);
        is_written(hand.app);
    }
}

/// Every message is closed with its cross.
#[track_caller]
fn close_messages(hand: &Hand) {
    for _ in 0..10 {
        let Some(text) = hand.app.messages().first().cloned() else { return };
        // A confirmation goes by itself too, perhaps in this moment.
        let pressed = catch_unwind(AssertUnwindSafe(|| hand.press(&hand.app.message(&text).button("Close"))));
        if let Err(why) = pressed {
            if hand.app.messages().contains(&text) {
                std::panic::resume_unwind(why);
            }
        }
    }
    panic!("the messages stay: {:?}", hand.app.messages());
}

/// Presses `Undo` in the message that begins like this.
#[track_caller]
fn undo(hand: &Hand, begins: &str) {
    let begun = || hand.app.messages().into_iter().find(|text| text.starts_with(begins));
    let text = until(&format!("the message {begins}..."), begun);
    hand.press(&hand.app.message(&text).button("Undo"));
    until_so(&format!("{text}: it is taken back"), || !hand.app.messages().contains(&text));
    is_written(hand.app);
}

fn every_screen(hand: &Hand) {
    for name in SCREENS {
        open(hand, name);
        close_messages(hand);
        look(hand, name);
        let page = hand.app.page();
        if place(page).right > inside(page).right {
            hand.go({
                let r = inside(page);
                ((r.left + r.right) / 2, r.bottom - 10)
            });
            let before = position(page);
            for _ in 0..10 {
                hand.wheel(-3);
            }
            assert!(position(page) > before, "{name}: the wheel moves the page");
            look(hand, &format!("{name}, its end"));
        }
    }
}

/// `Tab` comes to every stop, each is in sight then, and after the last one it begins again.
fn every_stop(hand: &Hand) {
    for name in SCREENS {
        open(hand, name);
        let stops = |app: &App| app.parts().iter().filter(|part| part["stop"] == true).count();
        let mut met = Vec::new();
        for _ in 0..60 {
            hand.key(VK_TAB);
            hand.app.settle();
            let state = hand.app.state();
            let now = state["keyboard"].clone();
            assert!(now["shown"] == true, "{name}: nobody sees where the keyboard is: {now}");
            if met.contains(&now) {
                break;
            }
            if now["window"] == "page" {
                let parts = hand.app.parts();
                let part = parts.iter().find(|part| part["id"] == now["id"] && part["window"] == "page");
                let part = part.unwrap_or_else(|| panic!("{name}: the keyboard is on what is not there: {now}"));
                let (r, side) = (inside(hand.app.page()), |i: usize| part["place"][i].as_i64().unwrap_or(-1) as i32);
                assert!(side(1) >= r.top && side(3) <= r.bottom, "{name}: out of sight: {part}");
                if part["name"].as_str().is_some_and(|name| name.starts_with("About ")) {
                    // What it says lies over the window as long as the keyboard is on it.
                    let shown = || windows_of(hand.app.id(), EXPLANATION).into_iter().find(|&w| is_visible(w));
                    is_as_drawn(hand, until("what it says", shown), &format!("Tab {name} {}", met.len()));
                } else if part["role"] != "field" && part["role"] != "recorder" {
                    is_as_drawn(hand, hand.app.window, &format!("Tab {name} {}", met.len()));
                }
            }
            met.push(now);
        }
        assert_eq!(met.len(), stops(hand.app), "{name}: Tab came to {met:#?}");
        // The other way it comes back to the last but one.
        hand.keys(&[VK_SHIFT], VK_TAB);
        hand.app.settle();
        assert_eq!(hand.app.state()["keyboard"], met[met.len() - 1], "{name}: Shift+Tab");
    }
}

/// Points at a "?" and reads what it says.
#[track_caller]
fn explanation(hand: &Hand, about: &str) {
    hand.on(&hand.app.button(about));
    let shown = || windows_of(hand.app.id(), EXPLANATION).into_iter().find(|&w| is_visible(w));
    let window = until(about, shown);
    is_as_drawn(hand, window, about);
    // Whoever wants to read it may go there, and it stays.
    let r = place(window);
    hand.go((r.left + 20, (r.top + r.bottom) / 2));
    a_while(300);
    assert!(is_visible(window), "{about}: it goes away from under the pointer");
    hand.go(nowhere(hand.app));
    until_so("it goes when the pointer has left", || !is_visible(window));
}

fn every_explanation(hand: &Hand) {
    for name in SCREENS {
        open(hand, name);
        let parts = hand.app.parts();
        let about = parts.iter().filter_map(|part| part["name"].as_str()).filter(|name| name.starts_with("About "));
        about.for_each(|about| explanation(hand, about));
    }
}

fn links(hand: &Hand) {
    for screen in ["Device", "Buttons", "Performance", "Lighting"] {
        open(hand, "Overview");
        hand.press(&hand.app.link(screen));
        until_so(screen, || hand.app.state()["screen"] == screen);
    }
}

fn stage_and_light(hand: &Hand) {
    open(hand, "Overview");
    each_of(hand, "Active stage");
    hand.press(&hand.app.button("Light off"));
    until_so("the light is off", || hand.app.has("button", "Light on"));
    is_written(hand.app);
    look(hand, "Overview, the light off");
    hand.press(&hand.app.button("Light on"));
    until_so("the light is on", || hand.app.has("button", "Light off"));
    is_written(hand.app);
}

/// It lies over the page, goes by itself, and waits while the pointer is on it.
fn the_confirmation(hand: &Hand) {
    let app = hand.app;
    open(hand, "Performance");
    close_messages(hand);
    look(hand, "before a confirmation");
    enter(hand, "Stage 1, DPI", "650");
    is_written(app);
    let text = until("the confirmation", || app.messages().first().cloned());
    look(hand, "a confirmation");
    let left = || app.state()["time_left"].as_f64();
    app.steer("messages go");
    // The program sees it when the pointer moves.
    let (x, y) = nowhere(app);
    hand.go((x + 5, y));
    until_so("its time runs", || left().is_some_and(|left| left < 0.95));
    let r = hand.place(&app.message(&text));
    hand.go((r.left + 10, r.top + 10));
    a_while(100);
    let held = left().expect("the pointer is there in time");
    a_while(3300);
    assert_eq!(left(), Some(held), "it waits for the pointer");
    is_as_drawn(hand, app.window, "a confirmation under the pointer");
    hand.go(nowhere(app));
    until_so("it goes by itself", || app.messages().is_empty());
    app.steer("messages stay");
    look(hand, "after a confirmation");
    enter(hand, "Stage 1, DPI", "400");
    close_messages(hand);
}

fn stage_and_rate(hand: &Hand) {
    open(hand, "Performance");
    each_of(hand, "Active stage");
    each_of(hand, "Report rate");
    boxes(hand, "Enhance pointer precision");
}

fn stages(hand: &Hand) {
    let app = hand.app;
    open(hand, "Performance");
    for n in 1..=5 {
        slide(hand, &app.slider(&format!("Stage {n}")), if n % 2 == 0 { 0.3 } else { 0.6 });
    }
    undo(hand, "Stage 5 set to");
    for (n, dpi) in (1..=5).zip(["450", "1250", "1700", "3300", "7000"]) {
        enter(hand, &format!("Stage {n}, DPI"), dpi);
        assert_eq!(app.slider(&format!("Stage {n}")).number().to_string(), dpi);
    }
}

fn typed_and_left(hand: &Hand) {
    open(hand, "Performance");
    let field = hand.app.field("Stage 3, DPI");
    hand.press(&field);
    let before = field.text();
    hand.types("77");
    until_so("77 stands there", || field.text() == "77");
    hand.key(VK_ESCAPE);
    until_so("Esc puts back what stood there", || field.text() == before);
}

fn fewer_stages(hand: &Hand) {
    let app = hand.app;
    open(hand, "Performance");
    for n in (2..=5).rev() {
        hand.press(&app.button(&format!("Remove stage {n}")));
        until_so("one stage less", || !app.has("button", &format!("Remove stage {n}")));
        is_written(app);
    }
    look(hand, "Performance, one stage");
    for n in 2..=5 {
        hand.press(&app.button("Add stage"));
        until_so("one stage more", || app.has("slider", &format!("Stage {n}")));
        is_written(app);
    }
    // The first one goes too, while there are others.
    hand.press(&app.button("Remove stage 1"));
    until_so("four stages", || !app.has("slider", "Stage 5"));
    is_written(app);
    hand.press(&app.button("Add stage"));
    is_written(app);
}

fn two_directions(hand: &Hand) {
    let app = hand.app;
    open(hand, "Performance");
    hand.press(&app.check("Separate horizontal and vertical"));
    until_so("two sliders for each", || app.has("slider", "Stage 1, vertical"));
    for n in 1..=5 {
        slide(hand, &app.slider(&format!("Stage {n}, horizontal")), 0.2);
        slide(hand, &app.slider(&format!("Stage {n}, vertical")), 0.7);
        enter(hand, &format!("Stage {n}, horizontal, DPI"), "900");
        enter(hand, &format!("Stage {n}, vertical, DPI"), "950");
    }
    close_messages(hand);
    look(hand, "Performance, horizontal and vertical");
    hand.press(&app.check("Separate horizontal and vertical"));
    answer(hand, "a question about the directions", "Keep horizontal");
    until_so("one slider for each", || app.has("slider", "Stage 1"));
    is_written(app);
}

fn label<'a>(hand: &Hand<'a>, name: &str) -> Part<'a> {
    hand.app.list("Controls of the mouse").choice_beginning(&format!("{name}: "))
}

/// A control of the mouse and one of the kinds of what it can do.
#[track_caller]
fn control(hand: &Hand, name: &str, kind: &str) {
    open(hand, "Buttons");
    hand.press(&label(hand, name));
    hand.press(&hand.app.list("Kind of action").choice(kind));
    until_so(kind, || hand.app.list("Kind of action").choice(kind).is_chosen());
}

fn controls(hand: &Hand) {
    let app = hand.app;
    open(hand, "Buttons");
    for name in app.list("Controls of the mouse").choices() {
        let label = app.list("Controls of the mouse").choice(&name);
        hand.press(&label);
        until_so(&name, || label.is_chosen());
        look(hand, &format!("Buttons {}", name.split(':').next().unwrap_or_default()));
    }
}

fn clicks_and_media(hand: &Hand) {
    for kind in ["Mouse button", "Media and apps"] {
        control(hand, "Top button", kind);
        each_of(hand, kind);
    }
    close_messages(hand);
    look(hand, "Buttons, media and apps");
}

const SHORTCUT: &str = "Keyboard key or shortcut";
const RECORDER: &str = "Key or shortcut";

#[track_caller]
fn shows(hand: &Hand, wanted: &str) {
    let text = || hand.app.recorder(RECORDER).text();
    for _ in 0..40 {
        if text() == wanted {
            return;
        }
        a_while(25);
    }
    panic!("the recorder shows {:?}, not {wanted:?}", text());
}

fn a_shortcut(hand: &Hand) {
    let app = hand.app;
    control(hand, "Top button", SHORTCUT);
    hand.press(&app.recorder(RECORDER));
    hand.keys(&[VK_CONTROL], VK_K);
    shows(hand, "Ctrl+K");
    hand.press(&app.button("Use this key"));
    until_so("it is what the button does", || label(hand, "Top button").name() == "Top button: Ctrl+K");
    is_written(app);
}

fn other_keys(hand: &Hand) {
    let app = hand.app;
    control(hand, "Top button", SHORTCUT);
    hand.press(&app.drop_down("Other keys"));
    let keys = menu(hand);
    is_drawn(hand, keys, "Buttons, other keys");
    hand.click(row(keys, "F13"));
    until_so("the key of the list", || app.recorder(RECORDER).text().ends_with("F13"));
    hand.press(&app.button("Use this key"));
    undo(hand, "Top button set to");
}

/// Keys that Windows tells in ways of their own. None of them is given to the button.
fn keys_of_a_keyboard(hand: &Hand) {
    // The upper half is the keyboard; the lower one is the language it is used for.
    // SAFETY: only numbers are passed.
    let set = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(hand.app.window, None)) };
    let turkish = set.0 as usize >> 16 & 0xFFFF == 0x041F;
    control(hand, "Top button", SHORTCUT);
    let before = label(hand, "Top button").name();
    hand.press(&hand.app.recorder(RECORDER));
    let mut wrong = Vec::new();
    let mut try_it = |press: &dyn Fn(), wanted: &str| {
        let shown = catch_unwind(AssertUnwindSafe(|| {
            press();
            shows(hand, wanted);
        }));
        if let Err(panic) = shown {
            if why(&*panic).contains(SOMEBODY) {
                std::panic::resume_unwind(panic);
            }
            wrong.push(format!("{wanted}: {}", why(&*panic)));
        }
    };
    if turkish {
        // The names on the keys are those of the pretended Windows; how the strokes come is the real one's.
        hand.app.steer("keyboard turkish");
        try_it(&|| hand.places(&[], 0x27), "\u{15E}");
        hand.app.steer("keyboard us");
    } else {
        tell("NOT TRIED  a letter that only a Turkish keyboard has: another one is set");
    }
    try_it(&|| hand.places(&[ALT_GR], 0x12), "Right Alt+E");
    try_it(&|| hand.pause(), "Pause");
    // With `Ctrl` a keyboard sends another place for it.
    try_it(&|| hand.places(&[CTRL], 0xE046), "Ctrl+Pause");
    tell("NOT TRIED  Print Screen, which would replace what is on the clipboard");
    assert!(wrong.is_empty(), "{}", wrong.join("; "));
    assert_eq!(label(hand, "Top button").name(), before, "nothing was written");
}

/// Num Lock is as it was, whatever happens.
struct NumLock<'a>(&'a Hand<'a>, bool);

impl Drop for NumLock<'_> {
    fn drop(&mut self) {
        if num_lock() != self.1 {
            self.0.switches_num_lock();
        }
    }
}

fn number_block(hand: &Hand) {
    open(hand, "Buttons");
    let _back = NumLock(hand, num_lock());
    // Before the recorder has the keyboard, which would record that key.
    if !num_lock() {
        hand.switches_num_lock();
    }
    assert!(num_lock(), "Num Lock is on");
    control(hand, "Top button", SHORTCUT);
    let before = label(hand, "Top button").name();
    hand.press(&hand.app.recorder(RECORDER));
    hand.places(&[], 0x4C);
    shows(hand, "Num 5");
    hand.places(&[SHIFT], 0x4C);
    shows(hand, "Shift+Num 5");
    assert_eq!(label(hand, "Top button").name(), before, "nothing was written");
}

fn nothing_at_all(hand: &Hand) {
    let app = hand.app;
    control(hand, "Top button", "Nothing");
    hand.press(&app.button("Set it to do nothing"));
    until_so("it does nothing", || label(hand, "Top button").name() == "Top button: Nothing");
    is_written(app);
}

/// What would leave somebody without scrolling is asked for first.
fn wheel_question(hand: &Hand) {
    let app = hand.app;
    control(hand, "Wheel down", "Nothing");
    hand.press(&app.button("Set it to do nothing"));
    answer(hand, "a question about the wheel", "Cancel");
    assert_eq!(label(hand, "Wheel down").name(), "Wheel down: Scroll");
    hand.press(&app.button("Set it to do nothing"));
    answer(hand, "a question about the wheel", "Remap Wheel down");
    until_so("it does nothing", || label(hand, "Wheel down").name() == "Wheel down: Nothing");
    is_written(app);
    // Back again it needs no question.
    control(hand, "Wheel down", "Scroll");
    until_so("it scrolls again", || label(hand, "Wheel down").name() == "Wheel down: Scroll");
    is_written(app);
}

fn hypershift(hand: &Hand) {
    let app = hand.app;
    control(hand, "HyperShift button", "HyperShift");
    until_so("it is HyperShift", || label(hand, "HyperShift button").name() == "HyperShift button: HyperShift");
    is_written(app);
    look(hand, "Buttons, HyperShift");
    control(hand, "HyperShift button", "Mouse button");
    hand.press(&app.group("Mouse button").choice("Back"));
    answer(hand, "a question about HyperShift", "Cancel");
    hand.press(&app.group("Mouse button").choice("Back"));
    answer(hand, "a question about HyperShift", "Replace");
    undo(hand, "HyperShift button set to Back");
}

/// An effect with everything that belongs to it.
fn effect(hand: &Hand, effect: &str, groups: &[&str]) {
    let app = hand.app;
    open(hand, "Lighting");
    hand.press(&app.group("Effect").choice(effect));
    until_so(effect, || app.group("Effect").choice(effect).is_chosen());
    is_written(app);
    for group in groups {
        each_of(hand, group);
    }
    if groups.contains(&"Color") {
        slide(hand, &app.slider("Hue"), 0.3);
        slide(hand, &app.slider("Hue"), 0.7);
        enter(hand, "Color value", "FF8800");
    }
    close_messages(hand);
    look(hand, &format!("Lighting {effect}"));
}

fn effects(hand: &Hand) {
    for name in ["Off", "Spectrum", "Wave"] {
        effect(hand, name, &[]);
    }
}

fn effects_with_a_color(hand: &Hand) {
    effect(hand, "Static", &["Color"]);
    effect(hand, "Breathing", &["Color"]);
    effect(hand, "Reactive", &["Color", "Speed"]);
    explanation(hand, "About Speed");
}

fn brightness(hand: &Hand) {
    let app = hand.app;
    effect(hand, "Static", &[]);
    slide(hand, &app.slider("Brightness"), 0.4);
    enter(hand, "Brightness, %", "75");
    assert_eq!(app.slider("Brightness").number(), 75.0);
    undo(hand, "Wheel light brightness set to");
}

fn power(hand: &Hand) {
    let app = hand.app;
    open(hand, "Power");
    slide(hand, &app.slider("Sleep after"), 0.8);
    slide(hand, &app.slider("Low power mode from"), 0.5);
    enter(hand, "Sleep after, min", "7");
    enter(hand, "Low power mode from, %", "20");
    assert_eq!((app.slider("Sleep after").number(), app.slider("Low power mode from").number()), (7.0, 20.0));
}

fn menu_of_a_field(hand: &Hand) {
    open(hand, "Power");
    hand.press(&hand.app.field("Sleep after, min"));
    hand.right_click();
    look_and_close(hand, "the menu of a field");
}

fn notification(hand: &Hand) {
    let app = hand.app;
    open(hand, "Power");
    let notify = app.check("Low battery notification");
    hand.press(&notify);
    question(hand, "a question about the tray");
    hand.key(VK_ESCAPE);
    until_so("Esc is Cancel", || app.dialog().is_none());
    assert!(!notify.is_ticked());
    hand.press(&notify);
    answer(hand, "a question about the tray", "Keep in tray");
    until_so("both are on", || notify.is_ticked() && app.state()["settings"]["tray"] == true);
    enter(hand, "Notify me at, %", "20");
    assert_eq!(app.state()["settings"]["low_battery_at"], 20);
    close_messages(hand);
    look(hand, "Power, with the notification");
}

fn device(hand: &Hand) {
    let app = hand.app;
    open(hand, "Device");
    hand.press(&app.button("Show the exchanges"));
    until_so("the exchanges", || app.has("list", "Exchanges"));
    until_so("a page longer than the window", || place(app.page()).right > inside(app.page()).right);
    a_while(200);
    drag_the_bar(hand, app.page());
    let rows = app.list("Exchanges").choices();
    let row = app.list("Exchanges").choice(&rows[1]);
    hand.press(&row);
    until_so("the exchange is chosen", || row.is_chosen());
    look(hand, "Device, the exchanges");
    hand.press(&app.button("Clear"));
    until_so("they are gone", || !app.has("list", "Exchanges") || app.list("Exchanges").choices().is_empty());
}

fn undo_all(hand: &Hand) {
    let app = hand.app;
    open(hand, "Power");
    enter(hand, "Sleep after, min", "9");
    open(hand, "Device");
    hand.press(&app.button("Undo all changes..."));
    answer(hand, "a question about all changes", "Undo all changes");
    is_written(app);
    until_so("nothing is left to undo", || app.state()["undo_all"].is_null());
    look(hand, "Device, all changes undone");
}

fn a_failure(hand: &Hand) {
    let app = hand.app;
    open(hand, "Power");
    app.steer("refuse 07/03");
    enter(hand, "Sleep after, min", "10");
    let text = "Couldn't change the sleep timer. The mouse refused 10 min.";
    until_so("the failure", || app.has("note", text));
    hand.press(&app.list("Screens").choice("Power"));
    look(hand, "a failure");
    app.steer("accept 07/03");
    hand.press(&app.message(text).button("Try again"));
    undo(hand, "Sleep timer set to 10 min");
    close_messages(hand);
    look(hand, "no message");
}

fn no_mouse(hand: &Hand) {
    use common::{Connection, Pretend};
    open(hand, "Performance");
    for (connection, name) in [
        (Connection::Lost, "the mouse does not answer"),
        (Connection::Asleep, "asleep"),
        (Connection::Synapse, "Synapse runs"),
        (Connection::NoMouse, "no mouse"),
        (Connection::Looking, "looking for the mouse"),
        (Connection::Ready, "the mouse is back"),
    ] {
        hand.app.pretend(Pretend::Connection(connection));
        look(hand, name);
    }
}

fn the_menu(hand: &Hand) {
    let app = hand.app;
    open(hand, "Overview");
    hand.click(of_the_bar(app, 0));
    let first = menu(hand);
    is_drawn(hand, first, "the menu");
    hand.go(row(first, "Tray icon"));
    let inner = until("the menu in it", || menus(app).into_iter().find(|&w| w != first));
    is_drawn(hand, inner, "the menu in the menu");
    beside(hand);
    // A second press on its button closes it and opens no other.
    hand.click(of_the_bar(app, 0));
    menu(hand);
    hand.click(of_the_bar(app, 0));
    a_while(300);
    assert!(menus(app).is_empty(), "the press that closes the menu opens it again");
    hand.click_twice(of_the_bar(app, 0));
    a_while(500);
    assert!(menus(app).is_empty(), "nor when both come quickly");
}

fn rows_of_the_menu(hand: &Hand) {
    let app = hand.app;
    let setting = |name: &str| app.state()["settings"][name].clone();
    // The others need it, and would ask.
    if setting("tray") == false {
        from_the_menu(hand, "Keep Myelin Mouse in the tray");
        until_so("it stays in the tray", || setting("tray") == true);
    }
    for (text, name) in [("Start with Windows", "start_with_windows"), ("Low battery notification", "low_battery")] {
        for _ in 0..2 {
            let before = setting(name);
            from_the_menu(hand, text);
            until_so(text, || setting(name) != before);
        }
    }
    for shows in ["Battery number", "Mouse and battery", "Active stage", "Stage and battery", "Battery", "Mouse"] {
        let before = setting("icon_shows");
        hand.click(of_the_bar(app, 0));
        let first = menu(hand);
        hand.go(row(first, "Tray icon"));
        let inner = until("the menu in it", || menus(app).into_iter().find(|&w| w != first));
        // A hand that goes straight across would leave the row; most go along it first.
        let (_, y) = row(first, "Tray icon");
        let (x, to) = row(inner, shows);
        hand.go((x, y));
        hand.click((x, to));
        until_so(shows, || setting("icon_shows") != before);
    }
    from_the_menu(hand, "Refresh");
    app.settle();
    until_so("the mouse is read again", || app.is_read());
    from_the_menu(hand, "Features");
    features(hand);
}

fn features_and_keys(hand: &Hand) {
    let app = hand.app;
    hand.click(of_the_bar(app, 1));
    features(hand);
    hand.key(VK_F1);
    let window = until("F1 opens Features", || app.features());
    until_so("it is in front", || hand.front() == Some(window));
    hand.key(VK_ESCAPE);
    until_so("Esc closes it", || app.features().is_none());
    until_so("the window has the keyboard again", || hand.front() == Some(app.window));
    hand.click(of_the_bar(app, 2));
    hand.key(VK_F5);
    until_so("the mouse is read again", || app.is_read());
}

fn names_of_buttons(hand: &Hand) {
    for (from_right, name) in [(2, "Refresh"), (1, "Features"), (0, "the menu")] {
        hand.go(of_the_bar(hand.app, from_right));
        let tip = until("its name", || hand.app.tip().filter(|&w| is_visible(w)));
        a_while(200);
        let picture = Picture::of_the_screen(place(tip));
        keep(hand, &picture, &format!("the name of {name}"));
        let bright = picture.bright();
        assert!(picture.colors() > 3 && (bright < 30) == is_dark(hand.app), "{name}: {bright}% of its name is bright");
    }
    hand.go(nowhere(hand.app));
    until_so("it goes with the pointer", || hand.app.tip().is_none_or(|tip| !is_visible(tip)));
}

fn size(r: RECT) -> (i32, i32) {
    (r.right - r.left, r.bottom - r.top)
}

/// Whether two places are the same, as far as the pointer can be put anywhere: it lands up to a point beside.
fn is_there(r: RECT, wanted: RECT) -> bool {
    [(r.left, wanted.left), (r.top, wanted.top), (r.right, wanted.right), (r.bottom, wanted.bottom)]
        .iter()
        .all(|(one, other)| (one - other).abs() <= 2)
}

fn menu_of_the_title(hand: &Hand) {
    let title = place(hand.app.window);
    hand.go((title.left + 320, title.top + 16));
    hand.right_click();
    look_and_close(hand, "the menu of the title");
}

fn moved_and_sized(hand: &Hand) {
    let app = hand.app;
    let from = place(app.window);
    hand.drag((from.left + 300, from.top + 16), (from.left + 360, from.top + 56));
    let r = place(app.window);
    let wanted = RECT { left: from.left + 60, top: from.top + 40, right: from.right + 60, bottom: from.bottom + 40 };
    assert!(is_there(r, wanted), "it goes along with its title: {r:?}, not {wanted:?}");
    hand.drag((r.right - 5, r.bottom - 5), (r.right - 205, r.bottom - 155));
    assert_eq!(size(place(app.window)), size(r), "it never gets smaller than that");
    hand.drag((r.right - 5, r.top + 300), (r.right + 75, r.top + 300));
    assert!(place(app.window).right > r.right + 60, "its edge makes it wider");
    look(hand, "a wider window");
}

fn whole_screen(hand: &Hand) {
    let app = hand.app;
    let before = place(app.window);
    hand.click((before.right - 8 - 46 - 20, before.top + 18));
    // SAFETY: only a number is passed.
    until_so("it fills the screen", || unsafe { IsZoomed(app.window) }.as_bool());
    a_while(400);
    for name in SCREENS {
        open(hand, name);
        look(hand, &format!("{name}, the whole screen"));
    }
    let r = inside(app.window);
    hand.click((r.right - 46 - 23, r.top - 14));
    // SAFETY: only a number is passed.
    until_so("it is as before", || !unsafe { IsZoomed(app.window) }.as_bool());
    a_while(400);
    assert!(is_there(place(app.window), before), "it is where it was");
}

fn minimized(hand: &Hand) {
    let app = hand.app;
    let r = place(app.window);
    hand.click((r.right - 8 - 92 - 20, r.top + 18));
    // SAFETY: only a number is passed.
    until_so("it is minimized", || unsafe { IsIconic(app.window) }.as_bool());
    a_while(400);
    // As its button in the taskbar does it.
    post(app.window, WM_SYSCOMMAND, SC_RESTORE as usize, 0);
    // SAFETY: only a number is passed.
    until_so("it comes back", || !unsafe { IsIconic(app.window) }.as_bool());
    // A picture before its own first one would spoil that.
    a_while(700);
    look(hand, "back from the taskbar");
}

/// `Win` with the arrows puts the window to an edge of the screen and back.
fn at_the_edges(hand: &Hand) {
    let app = hand.app;
    open(hand, "Performance");
    let before = place(app.window);
    let mut was = before;
    for (key, name) in [(0xE04B, "at the left"), (0xE048, "in the corner"), (0xE050, "at the left again")] {
        hand.places(&[WIN], key);
        let now = || place(app.window);
        until_so(&format!("{name}, from {was:?}"), || !is_there(now(), was));
        a_while(500);
        was = now();
        // Windows offers other windows for the other half, and they have the keyboard until our own is pressed.
        hand.click(nowhere(app));
        until_so("the window has the keyboard", || hand.front() == Some(app.window));
        look(hand, &format!("a window {name}"));
    }
    hand.places(&[WIN], 0xE04D);
    until_so("it is where it was", || is_there(place(app.window), before));
}

fn the_end(hand: &Hand) {
    // The other theme is only looked at.
    for part in if is_dark(hand.app) { hand.not_tried() } else { Vec::new() } {
        let why = match part.as_str() {
            part if part.contains("Copy") => ", as the clipboard is a person's own",
            part if part.contains("Next write") => ", which no person has",
            _ => "",
        };
        tell(&format!("NOT TRIED  {part}{why}"));
    }
    // With the notification it would stay in the tray.
    if hand.app.state()["settings"]["tray"] == true {
        from_the_menu(hand, "Keep Myelin Mouse in the tray");
        let app = hand.app;
        until_so("a question or none", || app.dialog().is_some() || app.state()["settings"]["tray"] == false);
        if app.dialog().is_some() {
            answer(hand, "a question about leaving the tray", "Switch them off");
        }
    }
    hand.click_to_end(cross(hand.app.window));
    until_so("the program has ended", || windows_of(hand.app.id(), "MyelinMouseHidden").is_empty());
}

const EVERYTHING: &[Step] = &[
    ("every screen in the smallest window", every_screen),
    ("Tab", every_stop),
    ("every explanation", every_explanation),
    ("the names of the buttons", names_of_buttons),
    ("Overview: the links", links),
    ("Overview: stage and light", stage_and_light),
    ("a confirmation", the_confirmation),
    ("Performance: stage and rate", stage_and_rate),
    ("Performance: the stages", stages),
    ("Performance: typed and left", typed_and_left),
    ("Performance: fewer stages and more", fewer_stages),
    ("Performance: two directions", two_directions),
    ("Buttons: the controls", controls),
    ("Buttons: clicks and media", clicks_and_media),
    ("Buttons: a shortcut", a_shortcut),
    ("Buttons: the other keys", other_keys),
    ("Buttons: keys of a keyboard", keys_of_a_keyboard),
    ("Buttons: the number block", number_block),
    ("Buttons: nothing", nothing_at_all),
    ("Buttons: a question about the wheel", wheel_question),
    ("Buttons: HyperShift", hypershift),
    ("Lighting: the effects", effects),
    ("Lighting: the effects with a color", effects_with_a_color),
    ("Lighting: the brightness", brightness),
    ("Power: the times", power),
    ("Power: the menu of a field", menu_of_a_field),
    ("Power: the notification", notification),
    ("Device: the exchanges", device),
    ("Device: undo all changes", undo_all),
    ("a change that fails", a_failure),
    ("without a mouse", no_mouse),
    ("the menu", the_menu),
    ("the rows of the menu", rows_of_the_menu),
    ("Features and the keys", features_and_keys),
    ("the menu of the title", menu_of_the_title),
    ("the title and the edges", moved_and_sized),
    ("the whole screen", whole_screen),
    ("minimized", minimized),
    ("at the edges of the screen", at_the_edges),
    ("its end", the_end),
];

fn question_in_light(hand: &Hand) {
    open(hand, "Power");
    hand.press(&hand.app.check("Low battery notification"));
    answer(hand, "a question about the tray", "Cancel");
}

const IN_LIGHT: &[Step] = &[
    ("every screen in the light theme", every_screen),
    ("every explanation in it", every_explanation),
    ("the names of the buttons in it", names_of_buttons),
    ("Features in it", features_and_keys),
    ("the menu in it", the_menu),
    ("a question in it", question_in_light),
    ("the menu of a field in it", menu_of_a_field),
    ("a change that fails in it", a_failure),
    ("without a mouse in it", no_mouse),
    ("its end in it", the_end),
];

// ---- The icon in the taskbar

/// Where Windows has the icon, or the arrow that hides it.
fn icon(app: &App) -> Option<RECT> {
    let which = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: app.hidden,
        uID: 1,
        ..Default::default()
    };
    // SAFETY: the structure knows its size and lives until the call returns.
    unsafe { Shell_NotifyIconGetRect(&which) }.ok()
}

fn class_at(p: POINT) -> String {
    let mut class = [0u16; 60];
    // SAFETY: the buffer lives here.
    let long = unsafe { GetClassNameW(WindowFromPoint(p), &mut class) };
    String::from_utf16_lossy(&class[..long as usize])
}

/// Goes to the icon, and first presses the arrow it is hidden behind. Only here something is pressed that is not the
/// program's: what Windows says is its icon.
#[track_caller]
fn to_the_icon(hand: &Hand) {
    let middle = |r: RECT| POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
    for _ in 0..2 {
        let p = middle(until("the icon", || icon(hand.app)));
        hand.go((p.x, p.y));
        match class_at(p).as_str() {
            "ToolbarWindow32" => return,
            "Button" => {
                for what in [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP] {
                    mouse(p, what, 0);
                    a_while(60);
                }
                a_while(700);
            }
            other => panic!("the icon lies under a window of the class {other}"),
        }
    }
    panic!("the arrow of the taskbar does not show the icon");
}

/// Presses the icon with this button, which goes down and up.
#[track_caller]
fn press_the_icon(hand: &Hand, (down, up): (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS)) {
    to_the_icon(hand);
    let p = pointer();
    let r = until("the icon", || icon(hand.app));
    assert!(p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom, "the pointer is not on the icon");
    Picture::of_the_screen(r).keep("the-icon");
    mouse(p, down, 0);
    a_while(60);
    mouse(p, up, 0);
}

const LEFT: (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS) = (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP);
const RIGHT: (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS) = (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP);

fn the_icon_opens(hand: &Hand) {
    let app = hand.app;
    assert!(app.main_window().is_none(), "it starts without a window");
    press_the_icon(hand, LEFT);
    let window = until("the window", || app.main_window().filter(|&w| is_visible(w)));
    until_so("it is in front", || hand.front() == Some(window));
    a_while(500);
    is_as_drawn(hand, window, "opened by the icon");
    hand.click(cross(window));
    until_so("its cross closes it", || app.main_window().is_none());
}

fn the_menu_of_the_icon(hand: &Hand) {
    let app = hand.app;
    press_the_icon(hand, RIGHT);
    is_drawn(hand, menu(hand), "the menu of the icon");
    hand.click(row(menu(hand), "Open Myelin Mouse"));
    let window = until("the window", || app.main_window().filter(|&w| is_visible(w)));
    until_so("it is in front", || hand.front() == Some(window));
    hand.click(cross(window));
    until_so("the window is gone", || app.main_window().is_none());
    press_the_icon(hand, RIGHT);
    hand.click_to_end(row(menu(hand), "Quit"));
    until_so("the program has ended", || windows_of(app.id(), "MyelinMouseHidden").is_empty());
}

/// A menu that closed a moment ago is no reason for the next one to stay away.
fn again_and_again(hand: &Hand) {
    let app = hand.app;
    press_the_icon(hand, LEFT);
    let window = until("the window", || app.main_window().filter(|&w| is_visible(w)));
    until_so("it is in front", || hand.front() == Some(window));
    for _ in 0..3 {
        press_the_icon(hand, RIGHT);
        let menu = menu(hand);
        a_while(400);
        assert!(is_visible(menu), "the menu stays");
        let r = inside(window);
        hand.click((r.left + 60, r.bottom - 60));
        until_so("a press beside it closes the menu", || menus(app).is_empty());
    }
}

/// While a question is open, the icon brings that to the front and not the window behind it.
fn the_icon_and_a_question(hand: &Hand) {
    let app = hand.app;
    let window = until("the window of the step before", || app.main_window());
    let r = inside(window);
    let dots = common::button_in(window, 0);
    hand.click((r.left + dots.0, r.top + dots.1));
    let at = row(menu(hand), "Keep Myelin Mouse in the tray");
    hand.click(at);
    let dialog = question(hand, "a question about leaving the tray");
    press_the_icon(hand, LEFT);
    until_so("the question is in front", || hand.front() == Some(dialog));
    hand.key(VK_ESCAPE);
    until_so("Esc is Cancel", || app.dialog().is_none());
    hand.click(cross(window));
    until_so("its cross closes the window", || app.main_window().is_none());
    tell("NOT TRIED  the icon while a window of another program lies over this one");
}

const FROM_THE_TRAY: &[Step] = &[
    ("the icon opens the window", the_icon_opens),
    ("its menu again and again", again_and_again),
    ("the icon and a question", the_icon_and_a_question),
    ("the menu of the icon, and Quit", the_menu_of_the_icon),
];

// ---- One after the other

fn why(panic: &(dyn std::any::Any + Send)) -> String {
    let text = panic.downcast_ref::<String>().cloned();
    text.or(panic.downcast_ref::<&str>().map(|text| (*text).to_owned())).unwrap_or_default()
}

/// Gives how many steps failed, and whether somebody moved the mouse.
fn go_through(hand: &Hand, steps: &[Step]) -> (u32, bool) {
    let app = hand.app;
    let mut failed = 0;
    for (name, step) in steps {
        let Err(panic) = catch_unwind(AssertUnwindSafe(|| step(hand))) else {
            tell(&format!("ok         {name}"));
            continue;
        };
        let why = why(&*panic);
        tell(&format!("FAILED     {name}: {}", why.lines().next().unwrap_or_default()));
        failed += 1;
        if why.contains(SOMEBODY) {
            return (failed, true);
        }
        if let Some(window) = app.main_window() {
            Picture::of_the_screen(place(window)).keep(&format!("failed-{}", name.replace(' ', "-")));
        }
        // The next one begins with nothing open.
        hand.lets_go();
        for menu in menus(app) {
            post(menu, WM_KEYDOWN, VK_ESCAPE.0 as usize, at(0, 0));
        }
        for window in app.features().into_iter().chain(app.dialog()) {
            post(window, WM_CLOSE, 0, 0);
        }
        a_while(400);
        if let Some(window) = app.main_window() {
            as_at_first(window);
        }
        hand.lets_go();
    }
    (failed, false)
}

/// Where the first step had it, in the smallest size.
fn as_at_first(window: HWND) {
    // SAFETY: only numbers are passed.
    unsafe {
        if IsZoomed(window).as_bool() || IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
            a_while(400);
        }
        let _ = SetWindowPos(window, None, 200, 120, 960, 600, SWP_NOZORDER | SWP_NOACTIVATE);
    }
    a_while(200);
}

fn topmost(window: HWND) {
    let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // SAFETY: only numbers are passed.
    let _ = unsafe { SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, how) };
}

#[allow(clippy::print_stderr)]
fn main() -> ExitCode {
    if std::env::var("MYELIN_SEEN").as_deref() != Ok("on the visible screen") {
        eprintln!("This moves the pointer. Start it with: tools\\check.ps1 -Screen");
        return ExitCode::FAILURE;
    }
    // SAFETY: only a number is passed, before there is any window.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    std::panic::set_hook(Box::new(|_| {}));
    let only = std::env::var("MYELIN_SEEN_ONLY").unwrap_or_default();
    let file = std::env::var_os("MYELIN_SEEN_PROGRAM").map_or_else(|| PathBuf::from(program()), PathBuf::from);
    let began = pointer();
    let (mut failed, mut somebody) = (0, false);
    for (part, remembered, words, steps) in [
        ("dark", "last_place = 200 120 960 600\n", "--dark", EVERYTHING),
        ("light", "last_place = 200 120 1080 760\n", "--light", IN_LIGHT),
        ("tray", "keep_in_tray = yes\nlow_battery = yes\n", "--tray", FROM_THE_TRAY),
    ] {
        let all = only.is_empty() || only == part;
        let steps: Vec<Step> = steps.iter().filter(|(name, _)| all || name.starts_with(&only)).copied().collect();
        if somebody || steps.is_empty() {
            continue;
        }
        tell(&format!("-- {part}"));
        let gone_through = catch_unwind(AssertUnwindSafe(|| {
            let home = Home::new();
            home.remember(remembered);
            let process = start_this(&file, &home, &[words], "");
            let app = if part == "tray" { App::in_the_tray(process) } else { App::of(process) };
            until_so("the mouse is read", || app.is_read());
            app.steer("keys real");
            let hand = Hand::of(&app);
            if part != "tray" {
                // Windows brings a program to the front that is pressed, whoever started it.
                topmost(app.window);
                let title = place(app.window);
                let _ = catch_unwind(AssertUnwindSafe(|| hand.click((title.left + 300, title.top + 16))));
            }
            go_through(&hand, &steps)
        }));
        let (fell, by_somebody) = gone_through.unwrap_or_else(|panic| {
            tell(&format!("FAILED     {part} as a whole: {}", why(&*panic)));
            (1, false)
        });
        (failed, somebody) = (failed + fell, by_somebody);
    }
    // Whoever moves the mouse has it already.
    if !somebody {
        mouse(began, Default::default(), 0);
    }
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
