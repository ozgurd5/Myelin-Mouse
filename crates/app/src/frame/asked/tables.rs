//! What is fixed in the program, in JSON: its colors, commands, rows of Features, and sizes.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value as Json};

use crate::controls::sizes;
use crate::frame::state::State;
use crate::frame::theme::{Theme, DARK, LIGHT};
use crate::frame::{bar, draw, features, keys, win, window};

pub fn tables(s: &State) -> Json {
    let sections: Vec<Json> = features::sections(&s.screens, s.tray_features())
        .into_iter()
        .map(|(title, rows)| {
            let rows: Vec<Json> = rows
                .iter()
                .map(|row| {
                    let commands: Vec<&str> = row.commands.iter().map(|command| keys::name(*command)).collect();
                    json!({ "name": row.name, "commands": commands, "first": features::name(row), "text": row.text })
                })
                .collect();
            json!({ "title": title, "rows": rows })
        })
        .collect();
    let commands: Vec<Json> = keys::all()
        .map(|command| json!({ "name": keys::name(command), "keys": keys::shown(command), "tip": keys::tip(command) }))
        .collect();
    json!({
        "colors": {
            "dark": colors(&DARK),
            "light": colors(&LIGHT),
            "contrast": colors(&Theme::contrast(win::contrast_colors())),
        },
        "commands": commands,
        "features": sections,
        "sizes": sizes(),
    })
}

/// Every color, by the name it has in the program. A new one cannot be forgotten here.
fn colors(theme: &Theme) -> BTreeMap<&'static str, String> {
    macro_rules! named {
        ($($name:ident)*) => {{
            let Theme { dark: _, contrast: _, $($name),* } = theme;
            BTreeMap::from([$((stringify!($name), format!("#{:06X}", $name))),*])
        }};
    }
    named!(back bar field hot on selection text muted off accent heading danger notice frame line rail chosen_rail
        hot_text on_text chosen_text chosen_accent hot_edge on_edge)
}

/// In units of 1/96 inch, those of two numbers as width and height.
fn sizes() -> Json {
    macro_rules! named {
        ($($name:ident)*) => { [$((stringify!($name).to_lowercase(), json!(sizes::$name))),*] };
    }
    let controls = named!(LINE HEADING SECTION LAST CONTROL PADDING ROW BOX GAP SIGN HELP HELP_AREA LINK LOW_CHOICE KNOB
        RAIL HUE_RAIL STRIP TIME_LINE RING BATTERY LARGE_BATTERY WHEEL LABEL LABELS RECORDER NUMBER UNIT EXPLANATION AROUND);
    json!({
        "controls": controls.into_iter().collect::<Map<_, _>>(),
        "bar": bar::BAR,
        "list": bar::LIST,
        "window": window::FIRST,
        "window_smallest": window::SMALLEST,
        "features": window::FEATURES_SIZE,
        "features_smallest": window::FEATURES_SMALLEST,
        "text": draw::TEXT,
        "heading_text": draw::HEADING,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shared_size_is_told() {
        let written = include_str!("../../controls/sizes.rs").matches("pub const ").count();
        assert_eq!(sizes()["controls"].as_object().map(Map::len), Some(written));
    }
}
