//! What the program says is what `docs/PRODUCT.md` has under "Wording", and what stands there is said somewhere.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Child;

use common::parts::Part;
use common::{hidden, program, start_this, until_so, App, Home};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_F5;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A file of the repository, with the ends of lines that Rust has.
fn file(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|why| panic!("{path}: {why}")).replace('\r', "")
}

/// Shows every file of the program's kind in a folder and those below it.
fn files(folder: &Path, show: &mut dyn FnMut(&Path, &str)) {
    for entry in fs::read_dir(folder).expect("a folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, show);
        } else if path.extension().is_some_and(|end| end == "rs" || end == "toml") {
            show(&path, &fs::read_to_string(&path).expect("a file").replace('\r', ""));
        }
    }
}

/// What stands between this title and the next one.
fn section(title: &str) -> String {
    let all = file("docs/PRODUCT.md");
    let begin = all.find(&format!("\n{title}\n")).unwrap_or_else(|| panic!("no {title} in PRODUCT.md"));
    let rest = &all[begin + title.len() + 2..];
    rest[..rest.find("\n#").unwrap_or(rest.len())].to_owned()
}

/// The cells of every table in a text, without the lines above them that name the columns.
fn rows(text: &str) -> Vec<Vec<String>> {
    let cells = |line: &str| -> Option<Vec<String>> {
        let line = line.strip_prefix("| ")?.strip_suffix(" |")?;
        Some(line.split(" | ").map(|cell| cell.trim().to_owned()).collect())
    };
    let lines: Vec<&str> = text.lines().collect();
    let is_title = |n: usize| lines.get(n + 1).is_some_and(|next| next.starts_with("|---"));
    (0..lines.len()).filter(|&n| !is_title(n)).filter_map(|n| cells(lines[n])).collect()
}

/// Whether a text is this one, in which `{...}` stands for whatever there is.
fn is_like(text: &str, like: &str) -> bool {
    let mut fixed = like.split('{').enumerate().map(|(n, part)| if n == 0 { part } else { after(part) });
    let Some(mut rest) = fixed.next().and_then(|first| text.strip_prefix(first)) else { return false };
    let mut last = None;
    for part in fixed {
        let Some(at) = rest.find(part) else { return false };
        rest = &rest[at + part.len()..];
        last = Some(part);
    }
    rest.is_empty() || last == Some("")
}

/// What follows the end of a `{...}`.
fn after(part: &str) -> &str {
    part.split_once('}').map_or("", |(_, after)| after)
}

/// Everything that is said in the window: names, values, and what is told beside them.
fn said(app: &App, into: &mut BTreeSet<String>) {
    let parts = app.asks("parts");
    for part in parts.as_array().expect("parts") {
        for key in ["name", "value", "help", "tip"] {
            into.extend(part[key].as_str().map(str::to_owned));
        }
    }
}

/// The program as a person starts it, from its first moment on.
fn start(home: &Home, outside: &str) -> Child {
    start_this(Path::new(program()), home, &["--quiet"], outside)
}

const CONTROLS: &str = "Controls of the mouse";
const KINDS: &str = "Kind of action";

fn label<'a>(app: &'a App, name: &str) -> Part<'a> {
    app.list(CONTROLS).choice_beginning(&format!("{name}: "))
}

/// What the table adds to the name of a kind of action.
const PANEL: &str = " (panel)";
const SCREENS: [&str; 6] = ["Overview", "Performance", "Buttons", "Lighting", "Power", "Device"];
/// Both speed and color are there with it.
const REACTIVE: &str = "hold 0F/82 0500030144D62C000000";

/// Every question mark with its text, and every kind of action with what is said below it, as they stand in the table;
/// not one more and not one less.
#[test]
fn every_explanation_is_the_one_of_the_document() {
    hidden();
    let home = Home::new();
    let app = App::on_outside(&home, "Overview", REACTIVE);
    let mut said = BTreeSet::new();
    for screen in SCREENS {
        app.go_to(screen);
        for part in app.parts() {
            let Some(of) = part["name"].as_str().and_then(|name| name.strip_prefix("About ")) else { continue };
            said.insert((of.to_owned(), part["help"].as_str().unwrap_or_default().to_owned()));
        }
    }
    let (panel, marks): (Vec<_>, Vec<_>) =
        rows(&section("### Concept explanations")).into_iter().partition(|row| row[0].ends_with(PANEL));
    let of_mark = |row: &Vec<String>| -> Vec<(String, String)> {
        row[0].replace(" (Overview)", "").split(", ").map(|name| (name.to_owned(), row[1].clone())).collect()
    };
    assert_eq!(said, marks.iter().flat_map(of_mark).collect());

    app.go_to("Buttons");
    // Of the wheel, and of every other control.
    let texts_at = |control: &str, kind: &str| {
        label(&app, control).click();
        app.list(KINDS).choice(kind).click();
        let mut said = BTreeSet::new();
        self::said(&app, &mut said);
        said.into_iter().collect::<Vec<_>>().join("\n")
    };
    let has = |control: &str, kind: &str, text: &str| {
        let said = texts_at(control, kind);
        assert!(said.contains(text), "{control}, {kind}: {text:?} is not in {said}");
    };
    for row in &panel {
        let kind = row[0].trim_end_matches(PANEL);
        match kind {
            "Scroll" => {
                for (control, way) in [("Wheel up", "up"), ("Wheel down", "down")] {
                    has(control, kind, &row[1].replace("{up/down}", way));
                }
            }
            "Nothing" => {
                let (always, wheel) = row[1].split_once(" For a wheel direction also: ").expect("both texts");
                has("Wheel click", kind, always);
                has("Wheel up", kind, &format!("{always} {wheel}"));
            }
            "Media and apps" => row[1].split(" / ").for_each(|text| has("Wheel click", kind, text)),
            _ => has("HyperShift button", kind, &row[1]),
        }
    }
    assert_eq!(panel.len(), 4);
}

#[test]
fn every_screen_begins_with_its_sentence() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Overview");
    for screen in ["Overview", "Performance", "Buttons", "Lighting", "Power", "Device"] {
        app.go_to(screen);
        let text = section(&format!("### {screen}"));
        let sentence = text.split('*').nth(1).expect("its sentence");
        let parts = app.parts();
        let is = parts.iter().find(|part| part["id"] == "sentence").expect("a sentence");
        assert_eq!(is["name"], sentence, "{screen}");
    }
}

#[test]
fn features_has_a_section_for_every_screen_and_for_the_rest() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Overview");
    let screens = app.list("Screens").choices();
    let features = app.asks("tables")["features"].clone();
    let features = features.as_array().expect("its sections");
    let titles: Vec<&str> = features.iter().filter_map(|one| one["title"].as_str()).collect();
    let rest = ["Every change", "Tray", "About", "Keys"];
    let wanted: Vec<&str> = screens.iter().map(String::as_str).chain(rest).collect();
    assert_eq!(titles, wanted);
    for one in features {
        let rows = one["rows"].as_array().expect("its rows");
        assert!(!rows.is_empty(), "{} has none", one["title"]);
        for row in rows {
            let said = |key: &str| row[key].as_str().is_some_and(|text| !text.is_empty());
            assert!(said("first") && said("text"), "{row}");
        }
    }
    let tray = features.iter().find(|one| one["title"] == "Tray").expect("those of the tray").to_string();
    let promised = section("### Features").replace('\n', " ");
    let how = promised.split("sight: \"").nth(1).and_then(|rest| rest.split('"').next()).expect("the sentence");
    assert!(tray.contains(how), "{tray}");
}

#[test]
fn a_mouse_that_is_not_there_is_spoken_of_as_the_document_says() {
    hidden();
    let messages = rows(&section("### Messages"));
    for (outside, situation, bar) in [
        ("unplugged", "No mouse", "No mouse"),
        ("asleep", "Asleep", "Mouse asleep"),
        ("synapse on", "Synapse running", "Synapse running"),
    ] {
        let home = Home::new();
        let app = App::of(start(&home, outside));
        until_so(bar, || app.has("words", bar));
        let mut said = BTreeSet::new();
        crate::said(&app, &mut said);
        let row = messages.iter().find(|row| row[0] == situation).expect("its row");
        for text in quoted(&row[1]) {
            assert!(said.contains(&text), "{situation}: {text:?} is not among {said:#?}");
        }
    }
}

/// The texts in quotation marks, with those that stand inside of them.
fn quoted(cell: &str) -> Vec<String> {
    let mut found = Vec::new();
    let (mut depth, mut begin, mut before) = (0, 0, ' ');
    for (at, letter) in cell.char_indices() {
        if letter == '"' && matches!(before, ' ' | '(') {
            depth += 1;
            if depth == 1 {
                begin = at + 1;
            }
        } else if letter == '"' {
            depth -= 1;
            if depth == 0 {
                found.push(cell[begin..at].to_owned());
            }
        }
        before = letter;
    }
    assert_eq!(depth, 0, "a quotation mark is missing: {cell}");
    found
}

/// Whether this label is among what was said: alone, with its value behind it or as a value, or with a line below it.
fn is_among(said: &BTreeSet<String>, label: &str) -> bool {
    let ways = ["{}", "{}: {value}", "{name}: {}", "{}\n{more}"].map(|way| way.replace("{}", label));
    said.iter().any(|text| ways.iter().any(|like| is_like(text, like)))
}

const BY_OTHERS: &str = "Set by other software: the top button. Myelin Mouse leaves it as it is.";

/// Said only for a moment, or somewhere else: `copying.rs` and `tray.rs` try these.
const ELSEWHERE: [&str; 5] =
    ["Copied", "Driver", "Open Myelin Mouse", "Quit", "Battery {n}%, or why the mouse is not reached"];

#[test]
fn every_label_of_the_document_is_somewhere_in_the_window() {
    hidden();
    let mut all = BTreeSet::new();
    let home = Home::new();
    let app = App::on_outside(&home, "Overview", &format!("{REACTIVE};battery 26 26"));
    for screen in SCREENS {
        app.go_to(screen);
        match screen {
            "Device" => app.button("Show the exchanges").click(),
            "Performance" => {
                app.check("Separate horizontal and vertical").click();
                app.button("Remove stage 5").click();
                until_so("it is removed", || app.says("4 of 5"));
            }
            _ => {}
        }
        said(&app, &mut all);
    }
    app.go_to("Overview");
    app.button("Light off").click();
    until_so("the light is off", || app.has("button", "Light on"));
    said(&app, &mut all);
    app.go_to("Buttons");
    let controls = app.list(CONTROLS).choices();
    for control in controls.iter().filter_map(|label| label.split(": ").next()) {
        label(&app, control).click();
        said(&app, &mut all);
        if control == "Left button" {
            continue;
        }
        for kind in app.list(KINDS).choices() {
            app.list(KINDS).choice(&kind).click();
            said(&app, &mut all);
        }
    }
    label(&app, "Wheel click").click();
    app.list(KINDS).choice("Media and apps").click();
    for one in app.group("Media and apps").choices() {
        app.group("Media and apps").choice(&one).click();
        said(&app, &mut all);
    }
    let menu = app.button("Menu").menu();
    all.extend(menu.rows().into_iter().map(|row| row.text));
    all.extend(menu.rows_in("Tray icon").into_iter().map(|row| row.text));
    menu.close();
    app.steer("asleep");
    app.press(VK_F5, &[]);
    until_so("it does not answer", || app.has("words", "Not answering"));
    said(&app, &mut all);
    drop(app);

    let others = "hold 02/8C:60 0E036800140000;hold 0F/82 000000000000;refuse 07/80;refuse 07/83";
    let looking = Home::new();
    said(&App::of(start(&looking, "takes 300")), &mut all);
    for outside in ["bluetooth", others, "unplugged", "asleep", "synapse on"] {
        let home = Home::new();
        let app = App::of(start(&home, outside));
        until_so("it was looked for", || app.state()["connection"] != "looking");
        said(&app, &mut all);
        if outside == others {
            until_so("the rest is read", || app.says("Sleeps after: Unknown") && app.has("note", BY_OTHERS));
            said(&app, &mut all);
            app.go_to("Buttons");
            label(&app, "Top button").click();
            said(&app, &mut all);
        }
    }
    let table = rows(&section("### Section and control labels"));
    let labels = table.iter().flat_map(|row| row[1].split(" · ").map(move |label| (&row[0], label)));
    let missing: Vec<_> = labels.filter(|(_, label)| !ELSEWHERE.contains(label) && !is_among(&all, label)).collect();
    assert!(missing.is_empty(), "nowhere in the window: {missing:#?}\nbut {all:#?}");
}

/// The program as it stands in its files, and its tests, with every string in one line. What the program puts together
/// from pieces stands whole only in the test of it.
fn sources() -> String {
    let mut all = String::new();
    for one in ["app", "host", "core"] {
        files(&root().join("crates").join(one), &mut |path, text| {
            if !path.ends_with("wording.rs") {
                all.push_str(text);
            }
        });
    }
    let lines = all.replace("\\\"", "\"");
    let mut pieces = lines.split("\\\n");
    let first = pieces.next().unwrap_or_default().to_owned();
    pieces.fold(first, |all, piece| all + piece.trim_start())
}

/// Every sentence of the document, between the values that are put into it, stands in the program or in a test of it.
#[test]
fn every_message_of_the_document_is_one_of_the_program() {
    let program = sources();
    let table = rows(&section("### Messages"));
    let mut missing = Vec::new();
    for row in table.iter().filter(|row| row[1].contains('"')) {
        for text in quoted(&row[1]) {
            let fixed = text.split('{').enumerate().map(|(n, part)| if n == 0 { part } else { after(part) });
            for sentence in fixed.flat_map(|part| part.split(|c: char| c.is_ascii_digit())).flat_map(|p| p.split(". "))
            {
                let sentence = sentence.trim();
                if sentence.chars().filter(|c| c.is_alphabetic()).count() > 3 && !program.contains(sentence) {
                    missing.push(format!("{}: {sentence}", row[0]));
                }
            }
        }
    }
    assert!(table.len() > 60, "the whole table: {}", table.len());
    assert!(missing.is_empty(), "nowhere in the program: {missing:#?}");
}

/// The strings in a piece of JavaScript, in their order.
fn strings_of_script(script: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut open: Option<(char, String)> = None;
    for letter in script.chars() {
        match &mut open {
            Some((end, text)) if letter == *end => {
                found.push(std::mem::take(text));
                open = None;
            }
            Some((_, text)) => text.push(letter),
            None if matches!(letter, '\'' | '"') => open = Some((letter, String::new())),
            None => {}
        }
    }
    found
}

#[test]
fn the_design_has_the_same_rows_of_features() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Overview");
    let mut ours = Vec::new();
    for one in app.asks("tables")["features"].as_array().expect("its sections") {
        ours.push(one["title"].as_str().expect("a title").to_owned());
        for row in one["rows"].as_array().expect("its rows") {
            ours.extend(["first", "text"].map(|key| row[key].as_str().expect("a text").to_owned()));
        }
    }
    let design = file("design/system/screens.html");
    let (_, list) = design.split_once("\nconst FEATURES = [").expect("the list");
    let (list, _) = list.split_once("\n];").expect("its end");
    assert_eq!(strings_of_script(list), ours);
}

/// Every text between quotation marks in the files of the window, without the comments and tests in them.
fn texts_of_the_program() -> Vec<String> {
    let mut all = Vec::new();
    files(&root().join("crates/app/src"), &mut |path, text| {
        if path.ends_with("tests.rs") || path.components().any(|part| part.as_os_str() == "tests") {
            return;
        }
        let text = text.split("\n#[cfg(test)]\nmod tests {").next().unwrap_or_default();
        let lines = text.lines().filter(|line| !line.trim_start().starts_with("//"));
        let whole = lines.collect::<Vec<_>>().join("\n").replace("\\\n", "").replace("\\\"", "\u{201D}");
        let texts = whole.split('"').skip(1).step_by(2);
        all.extend(texts.map(|text| text.split_whitespace().collect::<Vec<_>>().join(" ")));
    });
    all
}

/// In what order the strings begin is told by counting the quotation marks, so one that is counted wrong would leave
/// out all behind it: that is what the first check is for.
#[test]
fn no_text_begs_or_shouts_and_synapse_is_named_only_where_it_runs() {
    let texts = texts_of_the_program();
    for one in ["Every setting is saved before the first change.", "Copies the mouse's name", "Couldn't save a backup"]
    {
        assert!(texts.iter().any(|text| text.starts_with(one)), "{one} is not among {texts:#?}");
    }
    let product = file("docs/PRODUCT.md").split_whitespace().collect::<Vec<_>>().join(" ");
    let features = file("design/system/screens.html");
    let mut wrong = Vec::new();
    for text in texts.iter().filter(|text| text.contains(' ') && text.starts_with(char::is_uppercase)) {
        let low = text.to_lowercase();
        let words: Vec<&str> = low.split(|c: char| !c.is_alphabetic()).collect();
        if text.contains('!') || ["please", "sorry", "oops", "successfully", "error"].iter().any(|w| words.contains(w))
        {
            wrong.push(text);
        }
        // Whoever reads the documents knows each of them: they name it where it runs or is looked for.
        if low.contains("synapse") && !product.contains(text.as_str()) && !features.contains(text.as_str()) {
            wrong.push(text);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The libraries of Windows that reach a network are named in every program that uses them.
#[test]
fn the_program_reaches_no_network() {
    let program = fs::read(program()).expect("the program").to_ascii_lowercase();
    let names = |library: &str| program.windows(library.len()).any(|bytes| bytes == library.as_bytes());
    assert!(names("user32.dll"), "libraries can be found this way");
    for library in ["ws2_32.dll", "winhttp.dll", "wininet.dll", "urlmon.dll"] {
        assert!(!names(library), "{library}");
    }
}
