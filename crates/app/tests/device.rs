//! The Device screen, on the recorded mouse.

mod common;

use common::{hidden, inside, send, until_so, App, Home};
use serde_json::Value as Json;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_F5, VK_UP};
use windows::Win32::UI::WindowsAndMessaging::{WA_ACTIVE, WM_ACTIVATE};

const UNDO_ALL: &str = "Undo all changes...";
const UNCHANGED: &str = "Myelin Mouse has not changed this mouse since it opened.";

/// Gives the first stage another DPI, on the screen Performance.
#[track_caller]
fn change_the_stages(app: &App, dpi: &str) {
    app.go_to("Performance");
    app.field("Stage 1, DPI").enter(dpi);
    app.until_mouse_holds("04/86", &stages_with(dpi.parse().expect("a number")));
    until_so("nothing is written any more", || !app.has("status", "writing..."));
}

/// The five stages of the recorded mouse, with another first one.
fn stages_with(first: u16) -> String {
    let all = (1..).zip([first, 800, 1600, 3200, 6400]).map(|(n, dpi)| format!("{n:02X}{dpi:04X}{dpi:04X}0000"));
    format!("0305{}", all.collect::<String>())
}

/// "14:02", wherever the time stands in a text.
fn without_time(text: &str) -> String {
    let parts = text.split(' ').map(|word| {
        let rest = word.trim_end_matches('.');
        let is_time =
            rest.len() == 5 && rest.as_bytes()[2] == b':' && rest.chars().filter(char::is_ascii_digit).count() == 4;
        if is_time {
            word.replace(rest, "{time}")
        } else {
            word.to_owned()
        }
    });
    parts.collect::<Vec<_>>().join(" ")
}

/// What stands before "Undo all changes...", with "{time}" for the time.
#[track_caller]
fn says(app: &App) -> String {
    without_time(&app.button(UNDO_ALL).help())
}

fn is_grey_in_the_menu(app: &App) -> bool {
    let menu = app.button("Menu").menu();
    let grey = menu.row("Undo all changes...").grey;
    menu.close();
    grey
}

fn stands(app: &App) {
    common::screen::stands(app);
}

#[test]
fn it_can_be_read_told_apart_and_reached() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    stands(&app);
    change_the_stages(&app, "500");
    // For a person it goes by itself, here it would stand in the middle of the reading.
    app.message("Stage 1 set to 500 DPI").button("Close").click();
    app.go_to("Device");
    stands(&app);
}

#[test]
fn the_exchanges_can_be_read_and_reached() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    app.button("Show the exchanges").click();
    // Two exchanges can be alike in everything that a row says, so here no name is asked to be the only one.
    common::screen::as_a_reader_has_it(&app);
    common::screen::can_be_walked_round(&app);
}

#[test]
fn the_mouse_says_what_it_is() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    for fact in [
        "Model: Razer Basilisk V3 X HyperSpeed",
        "Ids: 1532:00B9",
        "Serial number: RECORDED0001",
        "Firmware: 1.0",
        "Connection: USB receiver",
        "Mode: Normal",
    ] {
        assert!(app.says(fact), "{fact}");
    }

    let home = Home::new();
    let app = App::on_outside(&home, "Device", "bluetooth;hold 00/84 0300");
    for fact in ["Ids: 068E:00BA", "Serial number: RECORDED0001", "Connection: Bluetooth", "Mode: Driver"] {
        assert!(app.says(fact), "{fact}");
    }
}

#[test]
fn the_drivers_of_razer_are_named_or_there_are_none() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    assert!(app.says("Razer Synapse: Not running") && app.says("Drivers in use: None"));
    let home = Home::new();
    let app = App::on_outside(&home, "Device", "drivers RzCommon RzDev_00b9");
    assert!(app.says("Drivers in use: RzCommon, RzDev_00b9"));
    // Removed meanwhile: seen as soon as somebody comes back to the window.
    app.steer("drivers");
    send(app.window, WM_ACTIVATE, WA_ACTIVE as usize, 0);
    app.settle();
    assert!(app.says("Drivers in use: None"));
}

#[test]
fn undo_all_says_what_it_would_do_and_asks_first() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    let undo = app.button(UNDO_ALL);
    assert!(undo.is_grey() && app.says(UNCHANGED));
    assert!(is_grey_in_the_menu(&app));

    change_the_stages(&app, "500");
    app.go_to("Device");
    assert_eq!(says(&app), "Puts every setting back to how it was at {time}. 1 setting has changed since.");
    assert!(!undo.is_grey() && !is_grey_in_the_menu(&app));
    undo.click();
    let question = app.question();
    assert_eq!(question.buttons(), ["Undo all changes", "Cancel"]);
    let texts = question.texts().join("\n");
    assert!(
        texts.contains("Sensitivity stages: 500, 800, 1600, 3200, 6400 DPI → 400, 800, 1600, 3200, 6400 DPI"),
        "{texts}"
    );
    question.cancel();
    assert_eq!(app.steer("holds 04/86"), stages_with(500), "Cancel changes nothing");

    undo.click();
    app.question().answer("Undo all changes");
    app.until_mouse_holds("04/86", &stages_with(400));
    until_so("one message tells it", || {
        let told: Vec<String> = app.messages().iter().map(|text| without_time(text)).collect();
        told == ["Every setting is back as it was at {time}"]
    });
    assert_eq!(says(&app), "Every setting is as it was at {time}.");
    assert!(undo.is_grey() && is_grey_in_the_menu(&app));
}

#[test]
fn undo_all_is_grey_while_it_runs_and_says_what_could_not_be_put_back() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    change_the_stages(&app, "500");
    app.go_to("Device");
    let undo = app.button(UNDO_ALL);
    app.steer("refuse 04/06");
    undo.click();
    app.question().answer("Undo all changes");
    until_so("it is told", || {
        let refused = "Couldn't put back the sensitivity stages. The mouse refused 400, 800, 1600, 3200, 6400 DPI.";
        app.messages().iter().any(|text| text == refused)
    });
    assert_eq!(app.steer("holds 04/86"), stages_with(500));
    assert!(!undo.is_grey(), "it can be tried again");

    app.steer("accept 04/06");
    app.steer("stop at write");
    undo.click();
    app.question().answer("Undo all changes");
    app.steer("stopped");
    assert!(undo.is_grey() && is_grey_in_the_menu(&app));
    assert!(app.has("status", "writing..."));
    app.steer("go");
    app.until_mouse_holds("04/86", &stages_with(400));
    until_so("it is done", || !app.has("status", "writing..."));
}

/// The places of `design/system/screens.html`, `screen=device`, less the window's own above and beside the page.
#[test]
fn everything_stands_where_the_design_has_it() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    let page = inside(app.page());
    let place = |role: &str, name: &str| {
        let [left, top, right, bottom] = app.part(role, name).corners();
        [left, top, page.right - page.left - right, bottom - top]
    };
    // From the left, from the top, from the right, and how high.
    assert_eq!(place("heading", "This mouse")[..2], [20, 0]);
    assert_eq!(place("button", "Copy all")[1..], [0, 29, 28]);
    for (n, name) in ["Model: Razer Basilisk V3 X HyperSpeed", "Ids: 1532:00B9"].into_iter().enumerate() {
        assert_eq!(place("words", name), [20, 30 + 22 * n as i32, 29, 18]);
    }
    assert_eq!(place("heading", "Razer software")[..2], [20, 176]);
    assert_eq!(place("words", "Drivers in use: None"), [20, 228, 29, 18]);
    assert_eq!(place("heading", "Undo all changes")[..2], [20, 264]);
    assert_eq!(place("button", UNDO_ALL)[1..], [294, 29, 28]);
    assert_eq!(place("heading", "Diagnostics")[..2], [44, 340]);
    app.button("Show the exchanges").click();
    assert_eq!(place("button", "Copy")[1..], [340, 93, 28]);
    assert_eq!(place("button", "Clear")[1..], [340, 29, 28]);
    let row = app.list("Exchanges").chosen().expect("the newest");
    assert_eq!(place("row", &row), [20, 392, 29, 22]);
}

/// The rows of the exchanges as they stand there: time, what, status and the first bytes sent.
#[track_caller]
fn rows(app: &App) -> Vec<[String; 4]> {
    let split = |row: String| {
        let cells: Vec<String> = row.split(", ").map(String::from).collect();
        cells.try_into().unwrap_or_else(|cells| panic!("not four cells: {cells:?}"))
    };
    app.list("Exchanges").choices().into_iter().map(split).collect()
}

#[track_caller]
fn whats(app: &App) -> Vec<String> {
    rows(app).into_iter().map(|[_, what, ..]| what).collect()
}

/// The commands of all exchanges since the last time this was asked, the newest first.
fn commands(app: &App) -> Vec<String> {
    let Json::Array(all) = app.asks("exchanges") else { panic!("no list") };
    all.iter().rev().map(|one| one[0].as_str().expect("a command").to_owned()).collect()
}

/// The command in the first bytes of a message.
fn command_of(sent: &str) -> String {
    let bytes: Vec<&str> = sent.split(' ').collect();
    format!("{}/{}", bytes[6], bytes[7])
}

/// Reads everything again, and gives the commands of it, the newest first. `last` is the one that ends every reading.
#[track_caller]
fn refresh(app: &App, last: &str) -> Vec<String> {
    app.press(VK_F5, &[]);
    let mut all = Vec::new();
    until_so("everything is read again", || {
        all.splice(..0, commands(app));
        all.first().is_some_and(|newest| newest == last)
    });
    all
}

#[test]
fn diagnostics_is_closed_at_first_and_shows_every_exchange_the_newest_first() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    let open = app.button("Show the exchanges");
    assert!(!open.is_open() && !app.has("list", "Exchanges") && !app.has("button", "Copy"));
    open.click();
    assert!(open.is_open());
    let shown = rows(&app);
    let happened = commands(&app);
    let commands_shown: Vec<String> = shown.iter().map(|[.., sent]| command_of(sent)).collect();
    assert_eq!(commands_shown, happened);
    assert!(shown.iter().any(|[_, what, status, _]| what == "battery · read" && status == "ok"), "{shown:?}");
    assert!(shown.iter().any(|[_, what, ..]| what == "lighting effect · read"), "{shown:?}");
    assert!(shown.iter().all(|[time, ..]| time.len() == 8), "{shown:?}");
    assert!(shown.windows(2).all(|two| two[0][0] >= two[1][0]), "the newest first: {shown:?}");
    assert!(shown.iter().all(|[.., sent]| sent.ends_with("...") && sent.split(' ').count() == 10), "{shown:?}");

    open.click();
    assert!(!open.is_open() && !app.has("list", "Exchanges"));
}

#[test]
fn the_chosen_exchange_shows_all_its_bytes_below_it_and_stays_when_new_ones_come() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    app.button("Show the exchanges").click();
    let list = app.list("Exchanges");
    let bytes = |app: &App| -> Vec<String> {
        let parts = app.parts();
        let words = parts.iter().filter(|part| part["role"] == "words").filter_map(|part| part["name"].as_str());
        words.filter(|text| text.len() == 90 * 3 - 1 && text.is_ascii()).map(String::from).collect()
    };
    let all = rows(&app);
    assert_eq!(list.chosen(), list.choices().first().cloned(), "the newest");
    let [sent, received] = &bytes(&app)[..] else { panic!("{:?}", bytes(&app)) };
    assert_eq!(command_of(sent), command_of(&all[0][3]));
    assert!(sent.starts_with("00 1F ") && received.starts_with("02 1F "), "{sent} {received}");

    // The arrows choose, and what is below goes with it.
    let battery = all.iter().position(|[_, what, ..]| what == "battery · read").expect("it was read");
    let name = all[battery].join(", ");
    list.choose(&name);
    app.press(VK_UP, &[]);
    app.press(VK_DOWN, &[]);
    assert_eq!(list.chosen().as_ref(), Some(&name));
    let its = bytes(&app);
    assert_eq!(command_of(&its[0]), "07/80");
    let top = |part: common::parts::Part| part.corners()[1];
    let (row, below) = (top(list.choice(&name)), top(app.part("words", &its[0])));
    assert!((row..row + 60).contains(&below), "directly below it: {row} and {below}");

    let last = commands(&app).remove(0);
    let new = refresh(&app, &last);
    until_so("the new ones are there", || rows(&app).len() == all.len() + new.len());
    let now = rows(&app);
    assert_eq!(now[new.len()..], all[..], "above those that were there");
    assert_eq!(now[..new.len()].iter().map(|row| command_of(&row[3])).collect::<Vec<_>>(), new);
    assert_eq!((list.chosen(), bytes(&app)), (Some(name.clone()), its), "the same is chosen");
    // Another one of the same second may be called the same.
    let parts = app.parts();
    let its_row = parts
        .iter()
        .find(|part| part["window"] == "page" && part["role"] == "row" && part["chosen"] == true)
        .expect("the chosen one");
    assert_eq!(its_row["keyboard"], true, "{its_row:#}");
}

#[test]
fn an_exchange_that_went_wrong_says_how() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    app.button("Show the exchanges").click();
    let last = commands(&app).remove(0);
    app.steer("refuse 07/83");
    refresh(&app, &last);
    until_so("it was refused", || {
        rows(&app).iter().any(|[_, what, status, _]| what == "sleep timer · read" && status == "not supported")
    });
    app.steer("accept 07/83");
    change_the_stages(&app, "500");
    app.go_to("Device");
    let whats = whats(&app);
    assert!(whats.iter().any(|what| what == "stages · set") && whats.iter().any(|what| what == "DPI · set"));
}

#[test]
fn clear_empties_the_list_and_what_comes_after_it_is_shown() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    app.button("Show the exchanges").click();
    let (copy, clear) = (app.button("Copy"), app.button("Clear"));
    assert!(!copy.is_grey() && !clear.is_grey());
    clear.click();
    assert!(app.says("No exchanges yet.") && !app.has("list", "Exchanges"));
    assert!(copy.is_grey() && clear.is_grey());
    assert_eq!(copy.help(), "No exchanges yet.");
    stands(&app);
    let last = commands(&app).remove(0);
    let new = refresh(&app, &last);
    until_so("the new ones are there", || app.has("list", "Exchanges") && rows(&app).len() == new.len());
    assert!(!copy.is_grey());
    app.go_to("Performance");
    app.go_to("Device");
    assert_eq!(rows(&app).len(), new.len(), "the old ones do not come back");
}

/// While another page is open nothing is told of the exchanges, and none is missing or there twice afterwards.
#[test]
fn it_stays_open_behind_another_page_and_misses_nothing() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    app.button("Show the exchanges").click();
    let list = app.list("Exchanges");
    let old = rows(&app);
    let second = old[1].join(", ");
    list.choose(&second);
    let last = commands(&app).remove(0);
    change_the_stages(&app, "500");
    let mut new = commands(&app);
    new.splice(..0, refresh(&app, &last));
    app.go_to("Device");
    let now = rows(&app);
    assert_eq!(now.len(), old.len() + new.len());
    assert_eq!(now[..new.len()].iter().map(|row| command_of(&row[3])).collect::<Vec<_>>(), new);
    assert_eq!(list.chosen(), Some(second));
    let more = refresh(&app, &last);
    until_so("the new ones are there once", || rows(&app).len() == now.len() + more.len());
    // Two hundred at most, and the oldest go.
    for _ in 0..10 {
        refresh(&app, &last);
    }
    until_so("no more than two hundred", || rows(&app).len() == 200);
    until_so("the last is there", || command_of(&rows(&app)[0][3]) == last);
    assert_eq!(list.chosen(), None, "it is no longer there");
}

/// Armed, the next change fails before anything of it reaches the mouse, and the one after it is written.
#[cfg(feature = "dev-faults")]
#[test]
fn a_development_build_makes_the_next_write_fail() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    let armed = "The next write will fail.";
    for (button, why) in [
        ("Next write: mouse not answering", "The mouse stopped answering; it may be asleep. Move it, then try again."),
        ("Next write: refused", "The mouse refused 500, 800, 1600, 3200, 6400 DPI."),
    ] {
        // It has to be found again after the first of them.
        until_so("the mouse answers", || app.state()["connection"] == "ready");
        assert!(app.part("heading", "Development").is_there());
        app.button(button).click();
        app.message(armed);
        app.go_to("Performance");
        let writes = app.writes(|| app.field("Stage 1, DPI").enter("500"));
        assert_eq!(writes, [""; 0], "{button}");
        let told = app.messages();
        assert!(told.iter().any(|text| text.starts_with("Couldn't change") && text.contains(why)), "{told:?}");
        app.go_to("Device");
    }
    // It was only the next one.
    change_the_stages(&app, "500");
}

#[cfg(not(feature = "dev-faults"))]
#[test]
fn a_release_has_no_development_section() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Device");
    assert!(!app.parts().iter().any(|part| part["name"].as_str().is_some_and(|name| name.contains("ext write"))));
    assert!(!app.has("heading", "Development"));
    let program = std::fs::read(common::program()).expect("the program");
    for word in ["Next write", "makes the next write fail"] {
        assert!(!common::marks::holds(&program, word.as_bytes()), "{word}");
    }
}
