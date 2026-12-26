//! Colors, sizes and keys, from one table to the next: the program has those of the design and of `docs/PRODUCT.md`, and
//! these follow the standard of the Simple apps, but for the green and for what a program without files does not have.
//!
//! The standard is a file of its own and no part of this repository. `SIMPLE_STANDARD` names it (its `standard.json`);
//! without it that comparison is left out, and `tools/check.ps1` says so.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::{env, fs};

use common::{hidden, inside, until, App, Home};
use serde_json::{json, Value};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_F1;

/// Green in place of the standard's blue.
const OURS: [&str; 3] = ["accent", "heading", "selection"];
/// What nothing here has: marked text, code, a line with the caret, a message of success.
const NOT_HERE: [&str; 6] = ["warn", "warnText", "codeBack", "monoBack", "caretLine", "success"];

type Colors = BTreeMap<String, String>;

/// The colors named in one block of the design's table, as `#RRGGBB`.
fn colors(css: &str, block: &str) -> Colors {
    let begin = css.find(block).unwrap_or_else(|| panic!("no {block} in tokens.css"));
    let end = begin + css[begin..].find('}').expect("its end");
    css[begin..end]
        .lines()
        .filter_map(|line| line.trim().strip_prefix("--")?.split_once(':'))
        .map(|(name, value)| (name.to_owned(), value.trim_start()))
        .filter(|(_, value)| value.starts_with('#'))
        .map(|(name, value)| (name, value[..7].to_uppercase()))
        .collect()
}

/// Everything in which the colors of a theme differ from the standard without being meant to.
fn differences(standard: &Value, theme: &str, ours: &Colors) -> Vec<String> {
    let mut found = Vec::new();
    let table = standard["colors"].as_object().expect("the colors of the standard");
    for (name, color) in table {
        let wanted = color[theme].as_str().expect("a color");
        match ours.get(name) {
            None if NOT_HERE.contains(&name.as_str()) => {}
            None => found.push(format!("{theme}: {name} is missing")),
            Some(is) if OURS.contains(&name.as_str()) => {
                if is == wanted {
                    found.push(format!("{theme}: {name} is the standard's blue {is}"));
                }
            }
            Some(is) if is != wanted => found.push(format!("{theme}: {name} is {is}, the standard has {wanted}")),
            Some(_) => {}
        }
    }
    for name in ours.keys().filter(|name| !table.contains_key(*name)) {
        found.push(format!("{theme}: {name} is no color of the standard"));
    }
    found
}

/// A file of the repository, whatever its lines end with here.
fn file(name: &str) -> String {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(name);
    let text = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    text.replace("\r\n", "\n")
}

fn design() -> String {
    file("design/system/tokens.css")
}

/// `None` where nobody has named it.
fn standard() -> Option<Value> {
    let file = PathBuf::from(env::var_os("SIMPLE_STANDARD")?);
    let text = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    Some(serde_json::from_str(&text).expect("the standard is JSON"))
}

const DARK: &str = "[data-theme=\"dark\"]";
const LIGHT: &str = "[data-theme=\"light\"]";
const CONTRAST: &str = "[data-theme=\"contrast\"]";

#[test]
fn the_colors_are_the_standards_but_for_the_green() {
    let Some(standard) = standard() else { return };
    let css = design();
    for (theme, block) in [("dark", DARK), ("light", LIGHT)] {
        let found = differences(&standard, theme, &colors(&css, block));
        assert!(found.is_empty(), "{found:#?}");
    }
}

#[test]
fn both_themes_name_the_same_colors() {
    let css = design();
    let [dark, light] = [DARK, LIGHT].map(|block| colors(&css, block));
    assert_eq!(dark.len(), 15, "{dark:?}");
    assert_eq!(dark.keys().collect::<Vec<_>>(), light.keys().collect::<Vec<_>>());
}

#[test]
fn a_wrong_color_is_found() {
    let standard = serde_json::json!({ "colors": {
        "back": { "dark": "#1E1F22" }, "accent": { "dark": "#58A6FF" }, "warn": { "dark": "#78500A" },
        "text": { "dark": "#DADDE2" },
    }});
    let look = |css: &str| differences(&standard, "dark", &colors(&format!("{DARK} {{\n{css}\n}}"), DARK));
    let right = "  --back: #1e1f22; /* windows */\n  --accent: #44D62C;\n  --text: #DADDE2;\n  --on-text: var(--text);";
    assert_eq!(look(right), Vec::<String>::new());
    assert_eq!(look(&right.replace("1e1f22", "1E1F23")), ["dark: back is #1E1F23, the standard has #1E1F22"]);
    assert_eq!(look(&right.replace("44D62C", "58A6FF")), ["dark: accent is the standard's blue #58A6FF"]);
    assert_eq!(look(&right.replace("--text: #DADDE2;", "")), ["dark: text is missing"]);
    assert_eq!(look(&format!("{right}\n  --pink: #FF00FF;")), ["dark: pink is no color of the standard"]);
}

// --- The program against the design

/// What one block of the design's table says, by name.
fn written(css: &str, block: &str) -> BTreeMap<String, String> {
    let begin = css.find(block).unwrap_or_else(|| panic!("no {block} in tokens.css"));
    let end = begin + css[begin..].find('}').expect("its end");
    let lines = css[begin..end].lines().filter_map(|line| line.trim().strip_prefix("--")?.split_once(':'));
    lines.map(|(name, value)| (name.into(), value.split(';').next().unwrap_or_default().trim().into())).collect()
}

/// Every color of a theme as a page shows it: what a theme does not say is as in the dark one, and one color can be
/// named by another.
fn shown(css: &str, block: &str) -> Colors {
    let mut all = written(css, DARK);
    all.extend(written(css, block));
    let mut found = Colors::new();
    for name in all.keys() {
        let mut value = &all[name];
        while let Some(other) = value.strip_prefix("var(--").and_then(|rest| rest.strip_suffix(')')) {
            value = all.get(other).unwrap_or_else(|| panic!("{name} is {other}, which is no color"));
        }
        found.insert(name.clone(), value.to_uppercase());
    }
    found
}

/// Everything in which the program's colors differ from those of the design.
fn other_colors(theme: &str, design: &Colors, program: &Value) -> Vec<String> {
    let table = program.as_object().expect("the colors of the program");
    let mut found = Vec::new();
    let mut known = BTreeSet::new();
    for (name, is) in table {
        let is = is.as_str().expect("a color");
        // The rest of a slider's line has a name of its own in the program.
        let named = match name.as_str() {
            "rail" => "frame".into(),
            "chosen_rail" => "chosen-muted".into(),
            other => other.replace('_', "-"),
        };
        match design.get(&named) {
            None => found.push(format!("{theme}: the design has no {named}")),
            Some(wanted) if is != wanted => found.push(format!("{theme}: {name} is {is}, not {wanted}")),
            Some(_) => {}
        }
        known.insert(named);
    }
    found.extend(design.keys().filter(|name| !known.contains(*name)).map(|name| format!("{theme}: no {name}")));
    found
}

#[test]
fn the_program_has_the_colors_of_the_design() {
    hidden();
    let home = Home::new();
    let program = App::on(&home, "Overview").asks("tables");
    let css = design();
    for (theme, block) in [("dark", DARK), ("light", LIGHT), ("contrast", CONTRAST)] {
        let found = other_colors(theme, &shown(&css, block), &program["colors"][theme]);
        assert!(found.is_empty(), "{found:#?}");
    }
}

#[test]
fn another_color_in_the_program_is_found() {
    let css = format!(
        "{DARK} {{\n --frame: #111111; /* edge */\n --text: #222222;\n --on-text: var(--text);\n}}\n\
         {LIGHT} {{\n --text: #333333;\n}}"
    );
    let light = shown(&css, LIGHT);
    let right = json!({ "frame": "#111111", "rail": "#111111", "text": "#333333", "on_text": "#333333" });
    assert_eq!(other_colors("light", &light, &right), Vec::<String>::new());
    let mut wrong = right.clone();
    wrong["on_text"] = "#222222".into();
    assert_eq!(other_colors("light", &light, &wrong), ["light: on_text is #222222, not #333333"]);
    wrong = right.clone();
    wrong["pink"] = "#FF00FF".into();
    assert_eq!(other_colors("light", &light, &wrong), ["light: the design has no pink"]);
    wrong = right;
    wrong.as_object_mut().expect("a table").remove("on_text");
    assert_eq!(other_colors("light", &light, &wrong), ["light: no on-text"]);
}

/// The text with every line break and indent as one space.
fn flowing(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn the_program_has_the_sizes_of_the_design() {
    hidden();
    let home = Home::new();
    let app = App::start(&home, &["--controls"]);
    let sizes = &app.asks("tables")["sizes"];
    let css = design();
    let last = &css[css.rfind(":root {").expect("the sizes")..];
    let design = written(last, ":root {");
    let of = |name: &str| -> i32 {
        let size = design.get(name).unwrap_or_else(|| panic!("the design has no {name}"));
        size.trim_end_matches("px").parse().unwrap_or_else(|_| panic!("{name} is {size}"))
    };
    for (name, ours) in [
        ("row-text", &sizes["controls"]["line"]),
        ("h-heading", &sizes["controls"]["heading"]),
        ("h-control", &sizes["controls"]["control"]),
        ("h-row", &sizes["controls"]["row"]),
        ("s-box", &sizes["controls"]["box"]),
        ("s-help", &sizes["controls"]["help"]),
        ("between", &sizes["controls"]["section"]),
        ("w-strip", &sizes["controls"]["strip"]),
        ("w-callout", &sizes["controls"]["label"]),
        ("w-nav", &sizes["list"]),
    ] {
        assert_eq!(*ours, json!(of(name)), "{name}");
    }
    assert_eq!(sizes["bar"], json!(of("h-bar") + 1), "with the line below it");

    // The same, as they stand in the window.
    let place = |role, name| common::screen::place(&app, role, name);
    let [_, top, wide, high] = place("row", "Overview");
    assert_eq!((wide, high, top > of("h-bar")), (of("w-nav") - 1, of("h-nav"), true), "without the line beside it");
    assert_eq!(place("words", "Every control in every state.")[3], of("h-strip"));
    assert_eq!(place("button", "Refresh")[2..], [32, 30]);
    assert_eq!(place("heading", "Buttons")[0], of("w-nav") + of("edge-left"));
    assert_eq!(place("heading", "Buttons")[3], of("h-heading"));
    assert_eq!(place("button", "Press")[3], of("h-control"));
    assert_eq!(place("field", "Color value")[3], of("h-control"));
    assert_eq!(place("check", "Wake on lift")[3], of("h-row"));

    // The documents name them in their sentences.
    let pair = |name: &str| format!("{} x {}", sizes[name][0], sizes[name][1]);
    let (first, smallest, features) = (pair("window"), pair("window_smallest"), pair("features"));
    let product = flowing(&file("docs/PRODUCT.md"));
    for sentence in [
        format!("{first} at first and never less than {smallest}, in units of 1/96 inch"),
        format!("A window of its own, {features}, that lists everything"),
    ] {
        assert!(product.contains(&sentence), "docs/PRODUCT.md does not say: {sentence}");
    }
    let looks = flowing(&file("design/README.md"));
    for sentence in [
        format!("{smallest} at least, {first} at first"),
        format!("| Features | {features} |"),
        format!("{} for everything, {} bold for headings", sizes["text"], sizes["heading_text"]),
    ] {
        assert!(looks.contains(&sentence), "design/README.md does not say: {sentence}");
    }
}

// --- Keys

/// Of the standard's keys, those for files, which nothing here has.
const FOR_FILES: [&str; 2] = ["Open", "Show in folder"];
/// It is the button that opens the menu, and has no row of its own in Features.
const NO_ROW: &str = "Menu";

/// The keys of PRODUCT.md, as its table has them.
fn promised(product: &str) -> BTreeSet<String> {
    let begin = product.find("\n### Keys\n").expect("the keys in PRODUCT.md") + 1;
    let end = begin + 3 + product[begin + 3..].find("\n#").expect("its end");
    let rows = product[begin..end].lines().filter_map(|line| line.strip_prefix("| `")?.split_once('`'));
    rows.map(|(key, _)| key.to_owned()).collect()
}

/// Everything that is wrong with the commands and keys of a program: with themselves, with the list in Features, and
/// with the standard, if there is one.
fn wrong_keys(tables: &Value, standard: Option<&Value>) -> Vec<String> {
    let words = |value: &Value, which: &str| value[which].as_str().unwrap_or_default().to_owned();
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let commands: Vec<(String, String)> =
        list(&tables["commands"]).iter().map(|command| (words(command, "name"), words(command, "keys"))).collect();
    let rows: Vec<Value> = list(&tables["features"]).iter().flat_map(|section| list(&section["rows"])).collect();
    let mut found = Vec::new();
    let mut taken = BTreeMap::new();
    for (name, keys) in &commands {
        if !keys.is_empty() {
            if let Some(other) = taken.insert(keys, name) {
                found.push(format!("{keys} is {other} and {name}"));
            }
        }
        let has_row = rows.iter().any(|row| {
            list(&row["commands"]).iter().any(|command| command == name.as_str()) || words(row, "name") == *name
        });
        if !has_row && name != NO_ROW {
            found.push(format!("{name} has no row in Features"));
        }
    }
    let Some(standard) = standard else { return found };
    let wanted: Vec<(String, String)> = [&standard["commands"], &standard["commands_where_used"]]
        .into_iter()
        .flat_map(list)
        .map(|command| (words(&command, "label"), words(&command, "keys")))
        .collect();
    for (name, keys) in &commands {
        // One name may stand there more than once, for two kinds of programs.
        let theirs: Vec<&String> = wanted.iter().filter(|(label, _)| label == name).map(|(_, keys)| keys).collect();
        if !theirs.is_empty() && !theirs.contains(&keys) {
            found.push(format!("{name} is {keys:?}, the standard has {theirs:?}"));
        }
        let jobs: Vec<&String> = wanted.iter().filter(|(_, other)| other == keys).map(|(label, _)| label).collect();
        if !jobs.is_empty() && !jobs.contains(&name) {
            found.push(format!("{keys} is {name}, the standard has {jobs:?} there"));
        }
    }
    for needed in list(&standard["commands"]).iter().map(|command| words(command, "label")) {
        if !FOR_FILES.contains(&needed.as_str()) && !commands.iter().any(|(name, _)| *name == needed) {
            found.push(format!("{needed} is missing"));
        }
    }
    found
}

#[test]
fn the_keys_are_those_of_the_standard_and_of_the_documents() {
    hidden();
    let home = Home::new();
    let app = App::on(&home, "Overview");
    let tables = app.asks("tables");
    let standard = standard();
    assert_eq!(wrong_keys(&tables, standard.as_ref()), Vec::<String>::new());

    // `Esc` belongs to whatever is open, so it is no command.
    let commands = tables["commands"].as_array().expect("the commands");
    let keys = commands.iter().filter_map(|command| command["keys"].as_str()).filter(|keys| !keys.is_empty());
    let ours: BTreeSet<String> = keys.chain(["Esc"]).map(String::from).collect();
    assert_eq!(ours, promised(&file("docs/PRODUCT.md")));

    // Features begins with the screens, in their order, and ends with the key that opens it.
    let sections = tables["features"].as_array().expect("the sections");
    let titles: Vec<&str> = sections.iter().filter_map(|section| section["title"].as_str()).collect();
    let screens = app.list("Screens").choices();
    assert_eq!(titles[..screens.len()], screens[..], "{titles:?}");
    assert_eq!(titles[screens.len()..], ["Every change", "Tray", "About", "Keys"]);
    let last = sections.last().expect("the last section");
    let row = last["rows"].as_array().and_then(|rows| rows.last()).expect("its last row");
    assert_eq!(row["first"], "F1");
    if let Some(standard) = &standard {
        let texts = standard["texts"]["all"].as_array().expect("the texts of every app");
        assert!(texts.contains(&row["text"]), "{} is none of {texts:?}", row["text"]);
        let size = &standard["sizes"]["features window"];
        assert_eq!(tables["sizes"]["features"], json!([size["kWidth"], size["kHeight"]]));
        app.press(VK_F1, &[]);
        let window = until("Features", || app.features());
        let first = &app.asks("parts features")[0]["place"][0];
        let left = first.as_i64().expect("a place") - i64::from(inside(window).left);
        assert_eq!(json!(left), size["kEdge"], "the edge beside its rows");
    }
}

#[test]
fn a_wrong_key_is_found() {
    let table = |commands: &[(&str, &str)], rows: &[&str]| {
        let commands: Vec<Value> = commands.iter().map(|(name, keys)| json!({ "name": name, "keys": keys })).collect();
        let rows: Vec<Value> = rows.iter().map(|name| json!({ "name": "", "commands": [name] })).collect();
        json!({ "commands": commands, "features": [{ "title": "Keys", "rows": rows }] })
    };
    let standard = json!({
        "commands": [{ "label": "Open", "keys": "Ctrl+O" }, { "label": "Features", "keys": "F1" }],
        "commands_where_used": [{ "label": "Refresh", "keys": "F5" }, { "label": "Full screen", "keys": "F11" }],
    });
    let look = |commands: &[(&str, &str)], rows: &[&str]| wrong_keys(&table(commands, rows), Some(&standard));
    let both = ["Features", "Refresh"];
    assert_eq!(look(&[("Features", "F1"), ("Refresh", "F5"), ("Menu", "")], &both), Vec::<String>::new());
    let mixed = look(&[("Features", "F1"), ("Refresh", "F5"), ("Pair", "F5")], &["Features", "Refresh", "Pair"]);
    assert_eq!(mixed, ["F5 is Refresh and Pair", "F5 is Pair, the standard has [\"Refresh\"] there"]);
    assert_eq!(look(&[("Features", "F1"), ("Refresh", "F5")], &["Features"]), ["Refresh has no row in Features"]);
    assert_eq!(look(&[("Features", "F1"), ("Refresh", "F6")], &both), ["Refresh is \"F6\", the standard has [\"F5\"]"]);
    assert_eq!(look(&[("Refresh", "F5")], &both), ["Features is missing"]);
}
