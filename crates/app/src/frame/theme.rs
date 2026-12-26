//! Every color of the program, by its role. Nowhere else stands one.

/// Colors as `0xRRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub dark: bool,
    /// Windows' high contrast: its colors, and an edge around what else only its ground would show.
    pub contrast: bool,
    pub back: u32,
    pub bar: u32,
    pub field: u32,
    pub hot: u32,
    pub on: u32,
    pub selection: u32,
    pub text: u32,
    pub muted: u32,
    /// What cannot be used now. Too weak to read on purpose.
    pub off: u32,
    pub accent: u32,
    pub heading: u32,
    pub danger: u32,
    pub notice: u32,
    /// Edges of what can be used.
    pub frame: u32,
    /// Only separates.
    pub line: u32,
    /// The line of a slider, as far as it is not reached, and the same on a chosen row.
    pub rail: u32,
    pub chosen_rail: u32,
    /// Words and signs on `hot`, `on` and `selection`: only high contrast has others than `text` and `accent` there.
    pub hot_text: u32,
    pub on_text: u32,
    pub chosen_text: u32,
    pub chosen_accent: u32,
    pub hot_edge: u32,
    pub on_edge: u32,
}

/// A color by its role, for what a screen draws by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Bar,
    Hot,
    Selection,
    Muted,
    Accent,
    Frame,
    Line,
}

/// The wheel's light is drawn on black in every theme, with an edge that is seen on it.
pub const WHEEL: u32 = 0x000000;
pub const WHEEL_EDGE: u32 = 0x757C86;

pub const DARK: Theme = Theme {
    dark: true,
    contrast: false,
    back: 0x1E1F22,
    bar: 0x2B2D31,
    field: 0x242529,
    hot: 0x393C41,
    on: 0x4B4F56,
    selection: 0x234F1B,
    text: 0xDADDE2,
    muted: 0x9198A1,
    off: 0x5C6169,
    accent: 0x44D62C,
    heading: 0x6BE257,
    danger: 0xFF7B72,
    notice: 0xFFA657,
    frame: 0x757C86,
    line: 0x3D444D,
    rail: 0x757C86,
    chosen_rail: 0x9198A1,
    hot_text: 0xDADDE2,
    on_text: 0xDADDE2,
    chosen_text: 0xDADDE2,
    chosen_accent: 0x44D62C,
    hot_edge: 0x9198A1,
    on_edge: 0xDADDE2,
};

pub const LIGHT: Theme = Theme {
    dark: false,
    contrast: false,
    back: 0xFFFFFF,
    bar: 0xF3F4F6,
    field: 0xFFFFFF,
    hot: 0xE2E5E9,
    on: 0xD0D6DD,
    selection: 0xC3EFBB,
    text: 0x1F2328,
    muted: 0x656D76,
    off: 0xACB2BA,
    accent: 0x1C7510,
    heading: 0x17660C,
    danger: 0xCF222E,
    notice: 0x8A5C00,
    frame: 0x868E96,
    line: 0xD1D9E0,
    rail: 0x868E96,
    chosen_rail: 0x656D76,
    hot_text: 0x1F2328,
    on_text: 0x1F2328,
    chosen_text: 0x1F2328,
    chosen_accent: 0x1C7510,
    hot_edge: 0x656D76,
    on_edge: 0x1F2328,
};

/// What Windows gives for its high contrast.
#[derive(Debug, Clone, Copy)]
pub struct System {
    pub window: u32,
    pub text: u32,
    pub highlight: u32,
    pub highlight_text: u32,
    pub grey: u32,
    pub hot: u32,
}

/// The black theme of Windows, which tests pretend.
#[cfg(any(test, feature = "recorded"))]
pub const BLACK: System = System {
    window: 0x000000,
    text: 0xFFFFFF,
    highlight: 0x1AEBFF,
    highlight_text: 0x000000,
    grey: 0x3FF23F,
    hot: 0xFFFF00,
};

impl Theme {
    pub fn contrast(system: System) -> Self {
        let System { window, text, highlight, highlight_text, grey, hot } = system;
        Self {
            dark: false,
            contrast: true,
            back: window,
            bar: window,
            field: window,
            hot: window, // it changes its words and its edge, or it would look chosen
            on: highlight,
            selection: highlight,
            text,
            muted: text,
            off: grey,
            accent: highlight,
            heading: text,
            danger: text,
            notice: text,
            frame: text,
            line: text,
            rail: text,
            chosen_rail: highlight_text,
            hot_text: hot,
            on_text: highlight_text,
            chosen_text: highlight_text,
            chosen_accent: highlight_text,
            hot_edge: hot,
            on_edge: text,
        }
    }

    /// For what stands on a chosen row.
    pub fn on_chosen(&self) -> Self {
        let Self { chosen_text: text, chosen_accent: accent, chosen_rail: rail, .. } = *self;
        Self { text, muted: text, frame: text, accent, rail, ..*self }
    }

    /// For a page whose mouse stopped answering: its values can be read, and nothing asks to be used.
    pub fn dimmed(&self) -> Self {
        let Self { muted, off, bar, .. } = *self;
        Self {
            text: muted,
            heading: muted,
            notice: muted,
            chosen_text: muted,
            accent: off,
            chosen_accent: off,
            selection: bar,
            frame: off,
            rail: off,
            chosen_rail: off,
            ..*self
        }
    }

    pub fn ink(&self, ink: Ink) -> u32 {
        match ink {
            Ink::Bar => self.bar,
            Ink::Hot => self.hot,
            Ink::Selection => self.selection,
            Ink::Muted => self.muted,
            Ink::Accent => self.accent,
            Ink::Frame => self.frame,
            Ink::Line => self.line,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(color: u32) -> f64 {
        let one = |shift: u32| {
            let c = f64::from((color >> shift) & 255) / 255.0;
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * one(16) + 0.7152 * one(8) + 0.0722 * one(0)
    }

    fn between(a: u32, b: u32) -> f64 {
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn the_measure_is_right() {
        assert!((between(0x000000, 0xFFFFFF) - 21.0).abs() < 0.01);
        assert!((between(0x777777, 0xFFFFFF) - 4.48).abs() < 0.01);
    }

    /// Every pair that may be drawn: words need 4.5, signs and edges 3.
    #[test]
    fn everything_can_be_read_on_every_ground_it_may_have() {
        for t in [DARK, LIGHT, Theme::contrast(BLACK)] {
            let pairs = [
                ("text", t.text, vec![t.back, t.bar, t.field], 4.5),
                ("text pointed at", t.hot_text, vec![t.hot], 4.5),
                ("text pressed", t.on_text, vec![t.on], 4.5),
                ("text chosen", t.chosen_text, vec![t.selection], 4.5),
                ("accent chosen", t.chosen_accent, vec![t.selection], 4.5),
                ("muted", t.muted, vec![t.back, t.bar, t.field], 4.5),
                ("accent", t.accent, vec![t.back, t.bar, t.field], 4.5),
                ("heading", t.heading, vec![t.back, t.bar], 4.5),
                ("danger", t.danger, vec![t.back, t.bar], 4.5),
                ("notice", t.notice, vec![t.back, t.bar], 4.5),
                ("sign of what is open", t.chosen_accent, vec![t.on], 3.0),
                ("rest of a slider", t.rail, vec![t.back, t.bar], 3.0),
                ("rest of a slider on a chosen row", t.on_chosen().rail, vec![t.selection], 3.0),
                ("edge pointed at", t.hot_edge, vec![t.hot], 3.0),
                ("frame", t.frame, vec![t.back, t.bar, t.field], 3.0),
                ("tick", t.back, vec![t.accent], 3.0),
            ];
            for (name, color, grounds, least) in pairs {
                for ground in grounds {
                    let is = between(color, ground);
                    assert!(is >= least, "{name} {color:06X} on {ground:06X}: {is:.2}, needs {least}");
                }
            }
            if !t.contrast {
                for (name, color, ground, least) in [
                    // In high contrast the ground of a pressed one is what shows it.
                    ("edge pressed", t.on_edge, t.on, 3.0),
                    ("accent on hot", t.accent, t.hot, 4.5),
                    ("accent on selection", t.accent, t.selection, 4.5),
                ] {
                    assert!(between(color, ground) >= least, "{name}: {:.2}", between(color, ground));
                }
            }
        }
    }
}
