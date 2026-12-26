//! The tray icon, drawn at a real pixel size (PRODUCT.md, The tray icon) by the rules of `design/system/tray-icon.js`.
//! Each size is drawn for its own grid rather than scaled, and all on whole pixels: the mouse as rows of pixels, the
//! batteries as rectangles, digits of bars. Only a mark, cut into the bottom-right corner, is round and has soft edges.

use crate::system::HighContrast;

/// What the icon shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shows {
    Mouse,
    Battery,
    Number,
    MouseBattery,
    Stage,
    StageBattery,
}

impl Shows {
    /// Every choice, in the order they are offered.
    pub const ALL: [Self; 6] =
        [Self::Mouse, Self::Battery, Self::Number, Self::MouseBattery, Self::Stage, Self::StageBattery];

    /// Its word in the settings file.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Mouse => "mouse",
            Self::Battery => "battery",
            Self::Number => "number",
            Self::MouseBattery => "mouse-battery",
            Self::Stage => "stage",
            Self::StageBattery => "stage-battery",
        }
    }

    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|shows| shows.name() == name)
    }
}

/// What a click on the icon does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Open,
    Nothing,
}

/// What nobody chooses about the icon, in one place: a choice of it needs a setting and nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    /// Whether a low battery has its mark; that the mouse cannot be reached is always shown.
    pub low_mark: bool,
    pub left_click: Click,
    pub middle_click: Click,
}

impl Style {
    #[must_use]
    pub const fn usual() -> Self {
        Self { low_mark: true, left_click: Click::Open, middle_click: Click::Nothing }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// An exclamation mark: the battery is at or below the warning level.
    Low,
    /// A dash: the mouse cannot be reached; the icon is drawn hollow as well.
    Unreachable,
}

pub type Rgb = [u8; 3];

/// The colours of one drawing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colours {
    icon: Rgb,
    low: Rgb,
    away: Rgb,
    sign: Rgb,
    /// How strongly a mouse that cannot be reached is drawn.
    away_alpha: f64,
}

impl Colours {
    /// White on a dark taskbar, black on a light one, as Windows' own icons.
    #[must_use]
    pub const fn on_taskbar(light: bool) -> Self {
        let icon = if light { [0; 3] } else { [0xff; 3] };
        Self { icon, low: [0xf5, 0xa5, 0x24], away: [0x9a, 0xa0, 0xaa], sign: [0x11; 3], away_alpha: 0.55 }
    }

    /// Nothing but the two colours of Windows' high contrast mode, so nothing is drawn faintly either.
    #[must_use]
    pub const fn high_contrast(mode: HighContrast) -> Self {
        let HighContrast { background, text } = mode;
        Self { icon: text, low: text, away: text, sign: background, away_alpha: 1.0 }
    }
}

/// Everything one drawing needs.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    /// 16, 20, 24 or 32 (see [`size_for`]).
    pub size: u32,
    pub shows: Shows,
    pub colours: Colours,
    /// 0–100.
    pub battery: u8,
    /// 1–5.
    pub stage: u8,
    pub mark: Option<Mark>,
}

/// A digit's size in pixels.
#[derive(Debug, Clone, Copy)]
struct Digit {
    width: usize,
    height: usize,
    /// How thick its bars are.
    bar: usize,
}

const fn digit(width: usize, height: usize, bar: usize) -> Digit {
    Digit { width, height, bar }
}

/// Digits are about 0.7 of the icon high at every size, as large as two of them fit side by side. Beside them the gap
/// between two, and the height of two above a mark.
const fn digit_size(n: usize) -> (Digit, usize, usize) {
    match n {
        0..=16 => (digit(6, 11, 2), 2, 10),
        17..=20 => (digit(8, 14, 2), 2, 12),
        21..=24 => (digit(10, 17, 3), 2, 14),
        _ => (digit(13, 22, 4), 3, 20),
    }
}

/// One digit with the icon to itself can be larger.
const fn lone_digit_size(n: usize) -> Digit {
    match n {
        0..=16 => digit(8, 12, 2),
        17..=20 => digit(10, 15, 3),
        21..=24 => digit(12, 18, 3),
        _ => digit(16, 24, 4),
    }
}

/// Which bars a digit has: a top, b upper right, c lower right, d bottom, e lower left, f upper left, g middle. The 1
/// is drawn by itself.
const BARS: [&str; 10] = ["abcdef", "", "abged", "abgcd", "fgbc", "afgcd", "afgedc", "abc", "abcdefg", "abcdfg"];

/// One digit as rows of pixels, true where it is lit. Bars laid over each other would show where they cross when the
/// icon is drawn faintly.
fn digit_pixels(value: usize, Digit { width: w, height: h, bar: t }: Digit) -> Vec<Vec<bool>> {
    let middle = t + (h - 3 * t) / 2;
    let low = h - t;
    let mut lit = vec![vec![false; w]; h];
    let mut fill = |x: usize, y: usize, wide: usize, high: usize, on: bool| {
        for row in &mut lit[y..y + high] {
            row[x..x + wide].fill(on);
        }
    };
    if value == 1 {
        // A stem on a foot, with its flag.
        let stem = (w - t) / 2;
        fill(stem, 0, t, h, true);
        fill(0, low, w, t, true);
        fill(stem + 1 - t, t - 1, t - 1, t, true);
        return lit;
    }
    let has = |bar: char| BARS[value].contains(bar);
    for (bar, x, y, wide, high) in [
        ('a', 0, 0, w, t),
        ('g', 0, middle, w, t),
        ('d', 0, low, w, t),
        ('f', 0, 0, t, middle + t),
        ('b', w - t, 0, t, middle + t),
        ('e', 0, middle, t, h - middle),
        ('c', w - t, middle, t, h - middle),
    ] {
        if has(bar) {
            fill(x, y, wide, high, true);
        }
    }
    // Corners where two bars meet are rounded, or a small 0, 6, 8 and 9 look alike.
    let cut = t / 2;
    for n in 0..cut {
        for (one, other, x, y) in
            [('a', 'f', 0, n), ('a', 'b', w - cut + n, n), ('d', 'e', 0, h - 1 - n), ('d', 'c', w - cut + n, h - 1 - n)]
        {
            if has(one) && has(other) {
                fill(x, y, cut - n, 1, false);
            }
        }
    }
    // The waist: without it a 3 is hard to tell from a 9 cut short, and an 8 from a 0.
    let (from, rows) = if t > 2 { (middle + 1, t - 2) } else { (middle, t) };
    if matches!(value, 3 | 8) {
        fill(w - 1, from, 1, rows, false);
    }
    if value == 8 {
        fill(0, from, 1, rows, false);
    }
    lit
}

/// The mouse drawn for one size: `#` is lit, `|` is the line between its two buttons, which a hollow mouse does not
/// have.
const MOUSE_16: &[&str] = &[
    "..###..", ".#.|.#.", "#..|..#", "#..|..#", "#######", "#.....#", "#.....#", "#.....#", "#.....#", "#.....#",
    "#.....#", ".#...#.", "..###..",
];
const MOUSE_20: &[&str] = &[
    "..#####..",
    ".#..|..#.",
    "#...|...#",
    "#...|...#",
    "#...|...#",
    "#...|...#",
    "#########",
    "#.......#",
    "#.......#",
    "#.......#",
    "#.......#",
    "#.......#",
    "#.......#",
    "#.......#",
    ".#.....#.",
    "..#####..",
];
const MOUSE_24: &[&str] = &[
    "....####....",
    "..########..",
    ".###.||.###.",
    ".##..||..##.",
    "##...||...##",
    "##...||...##",
    "##...||...##",
    "############",
    "############",
    "##........##",
    "##........##",
    "##........##",
    "##........##",
    "##........##",
    "##........##",
    "##........##",
    ".##......##.",
    ".###....###.",
    "..########..",
    "....####....",
];

/// A rectangle in pixels: left, top, width, height.
type Rect = [usize; 4];

/// A battery's body and its tip, which touch and never lie over each other.
struct Battery {
    body: Rect,
    tip: Rect,
}

/// The shapes of one size.
struct Shapes {
    mouse: &'static [&'static str],
    /// How many pixels one of the mouse's rows and columns takes.
    scale: usize,
    /// Where the mouse stands: its left when it is alone, its left beside a battery, its top.
    mouse_at: [usize; 3],
    wide: Battery,
    slim: Battery,
    /// How thick a battery's outline is.
    line: usize,
}

const fn shapes(n: usize) -> Shapes {
    match n {
        0..=16 => Shapes {
            mouse: MOUSE_16,
            scale: 1,
            mouse_at: [5, 2, 2],
            wide: Battery { body: [1, 5, 13, 7], tip: [14, 7, 1, 3] },
            slim: Battery { body: [11, 2, 4, 12], tip: [12, 1, 2, 1] },
            line: 1,
        },
        17..=20 => Shapes {
            mouse: MOUSE_20,
            scale: 1,
            mouse_at: [6, 2, 2],
            wide: Battery { body: [1, 6, 16, 9], tip: [17, 9, 1, 3] },
            slim: Battery { body: [14, 3, 5, 15], tip: [15, 2, 3, 1] },
            line: 1,
        },
        21..=24 => Shapes {
            mouse: MOUSE_24,
            scale: 1,
            mouse_at: [6, 2, 2],
            wide: Battery { body: [1, 7, 20, 11], tip: [21, 10, 2, 5] },
            slim: Battery { body: [17, 3, 6, 18], tip: [18, 1, 4, 2] },
            line: 2,
        },
        // The mouse of 16, doubled.
        _ => Shapes {
            mouse: MOUSE_16,
            scale: 2,
            mouse_at: [9, 4, 3],
            wide: Battery { body: [2, 9, 26, 14], tip: [28, 13, 2, 6] },
            slim: Battery { body: [22, 4, 8, 24], tip: [24, 2, 4, 2] },
            line: 2,
        },
    }
}

/// The radius of a mark, in pixels.
fn mark_radius(n: usize) -> usize {
    ((n as f64 * 0.19).round() as usize).max(3)
}

/// The exclamation mark in a mark of this radius: where its bar begins below the mark's top and how high it is, then
/// the same of its dot. It is two pixels wide and on whole pixels, so never blurred.
const fn low_sign(radius: usize) -> [usize; 4] {
    match radius {
        0..=3 => [1, 2, 4, 1],
        4 => [1, 3, 5, 2],
        5 => [1, 5, 7, 2],
        _ => [2, 5, 8, 2],
    }
}

/// A square of straight-alpha RGBA pixels, painted over with coverage, as a canvas does.
struct Canvas {
    n: usize,
    px: Vec<[f64; 4]>,
}

impl Canvas {
    fn new(n: usize) -> Self {
        Self { n, px: vec![[0.0; 4]; n * n] }
    }

    /// Paints `colour` over the pixel at `alpha` (source-over).
    fn blend(&mut self, x: usize, y: usize, colour: Rgb, alpha: f64) {
        if alpha <= 0.0 {
            return;
        }
        let p = &mut self.px[y * self.n + x];
        let a = alpha.min(1.0);
        let out = a + p[3] * (1.0 - a);
        for (i, &c) in colour.iter().enumerate() {
            p[i] = (f64::from(c) * a + p[i] * p[3] * (1.0 - a)) / out;
        }
        p[3] = out;
    }

    fn rect(&mut self, [x, y, w, h]: Rect, colour: Rgb, alpha: f64) {
        for py in y..y + h {
            for px in x..x + w {
                self.blend(px, py, colour, alpha);
            }
        }
    }

    /// Paints the shape `inside` decides.
    fn shape(&mut self, colour: Rgb, inside: impl Fn(f64, f64) -> bool) {
        for y in 0..self.n {
            for x in 0..self.n {
                self.blend(x, y, colour, covered(x, y, &inside));
            }
        }
    }

    /// Clears the shape `inside` decides out of what is painted (destination-out).
    fn cut(&mut self, inside: impl Fn(f64, f64) -> bool) {
        for y in 0..self.n {
            for x in 0..self.n {
                self.px[y * self.n + x][3] *= 1.0 - covered(x, y, &inside);
            }
        }
    }

    fn rgba(&self) -> Vec<u8> {
        let to_byte = |v: f64| (v.clamp(0.0, 255.0)).round() as u8;
        self.px.iter().flat_map(|p| [to_byte(p[0]), to_byte(p[1]), to_byte(p[2]), to_byte(p[3] * 255.0)]).collect()
    }
}

/// The share of a pixel that the shape `inside` decides covers, by samples of it.
fn covered(x: usize, y: usize, inside: &impl Fn(f64, f64) -> bool) -> f64 {
    const ACROSS: u32 = 4;
    let at = |pixel: usize, sample: u32| pixel as f64 + (f64::from(sample) + 0.5) / f64::from(ACROSS);
    let hits = (0..ACROSS * ACROSS).filter(|s| inside(at(x, s % ACROSS), at(y, s / ACROSS))).count();
    hits as f64 / f64::from(ACROSS * ACROSS)
}

/// Draws the icon: `size × size` straight-alpha RGBA pixels, row by row.
#[must_use]
pub fn draw(look: &Look) -> Vec<u8> {
    let n = look.size as usize;
    let shapes = shapes(n);
    let mut c = Canvas::new(n);
    let hollow = look.mark == Some(Mark::Unreachable);
    let ga = if hollow { look.colours.away_alpha } else { 1.0 };
    let colour = look.colours.icon;

    let mouse = |c: &mut Canvas, beside: bool| {
        let ([alone, left, top], scale) = (shapes.mouse_at, shapes.scale);
        let x = if beside { left } else { alone };
        for (r, row) in shapes.mouse.iter().enumerate() {
            for (col, ch) in row.chars().enumerate() {
                if ch == '#' || (ch == '|' && !hollow) {
                    c.rect([x + col * scale, top + r * scale, scale, scale], colour, ga);
                }
            }
        }
    };
    // How many of the pixels inside a battery are filled.
    let filled = |inside: usize| (inside as f64 * f64::from(look.battery.min(100)) / 100.0).round() as usize;
    let outline = |c: &mut Canvas, battery: &Battery| {
        let ([x, y, w, h], line) = (battery.body, shapes.line);
        // The sides stand between top and bottom, as pixels painted twice would show when it is drawn faintly.
        let (right, below, high) = (x + w - line, y + h - line, h - 2 * line);
        for part in [[x, y, w, line], [x, below, w, line], [x, y + line, line, high], [right, y + line, line, high]] {
            c.rect(part, colour, ga);
        }
        c.rect(battery.tip, colour, ga);
    };
    let wide = |c: &mut Canvas| {
        outline(c, &shapes.wide);
        // The outline, then a gap as wide.
        let ([x, y, w, h], gap) = (shapes.wide.body, 2 * shapes.line);
        if !hollow {
            c.rect([x + gap, y + gap, filled(w - 2 * gap), h - 2 * gap], colour, ga);
        }
    };
    let slim = |c: &mut Canvas| {
        outline(c, &shapes.slim);
        // Too narrow for a gap: its fill touches the outline.
        let ([x, y, w, h], line) = (shapes.slim.body, shapes.line);
        let high = filled(h - 2 * line);
        if !hollow {
            c.rect([x + line, y + h - line - high, w - 2 * line, high], colour, ga);
        }
    };
    // Digits in the middle of the column from the left edge to `right`, in sixteenths of the icon. Beside a mark one
    // digit keeps its height and moves to the left if it must; two stand at the top and are a little less high, so that
    // the mark takes no bar from the second one.
    let digits = |c: &mut Canvas, text: &str, right: f64| {
        let values: Vec<usize> = text.chars().filter_map(|ch| ch.to_digit(10)).map(|d| d as usize).collect();
        let two = values.len() > 1;
        let (pair, gap, above) = digit_size(n);
        let mut size = if !two && right == 16.0 { lone_digit_size(n) } else { pair };
        let all = values.len() * (size.width + gap) - gap;
        let mut x = (right / 16.0 * n as f64 / 2.0 - all as f64 / 2.0).floor() as usize;
        let mut y = (n - size.height) / 2;
        if look.mark.is_some() {
            if two {
                size.height = above;
                y = 0;
            } else {
                x = x.min(n - 2 * mark_radius(n) - 1 - size.width);
            }
        }
        for value in values {
            for (r, row) in digit_pixels(value, size).iter().enumerate() {
                for (col, _) in row.iter().enumerate().filter(|(_, lit)| **lit) {
                    c.blend(x + col, y + r, colour, ga);
                }
            }
            x += size.width + gap;
        }
    };

    match look.shows {
        Shows::Mouse => mouse(&mut c, false),
        Shows::Battery => wide(&mut c),
        Shows::Number if look.battery >= 100 => wide(&mut c),
        Shows::Number => digits(&mut c, &look.battery.to_string(), 16.0),
        Shows::MouseBattery => {
            mouse(&mut c, true);
            slim(&mut c);
        }
        Shows::Stage => digits(&mut c, &look.stage.to_string(), 16.0),
        Shows::StageBattery => {
            digits(&mut c, &look.stage.to_string(), 10.5);
            slim(&mut c);
        }
    }

    // The mark, in the bottom-right corner, cut out of the icon.
    if let Some(mark) = look.mark {
        let radius = mark_radius(n);
        let middle = n - radius;
        let within = |x: f64, y: f64, r: usize| (x - middle as f64).hypot(y - middle as f64) <= r as f64;
        c.cut(|x, y| within(x, y, radius + 1));
        let disc = if mark == Mark::Low { look.colours.low } else { look.colours.away };
        c.shape(disc, |x, y| within(x, y, radius));
        let sign = look.colours.sign;
        if mark == Mark::Low {
            let [bar, bar_height, dot, dot_height] = low_sign(radius);
            c.rect([middle - 1, middle - radius + bar, 2, bar_height], sign, 1.0);
            c.rect([middle - 1, middle - radius + dot, 2, dot_height], sign, 1.0);
        } else {
            // A dash: "can't reach".
            let half = if radius < 5 { 2 } else { 3 };
            c.rect([middle - half, middle - 1, 2 * half, 2], sign, 1.0);
        }
    }
    c.rgba()
}

/// The icon size Windows asks for at a display scaling (1.0 = 100%): 16, 20, 24 or 32.
#[must_use]
pub fn size_for(scale: f64) -> u32 {
    let want = 16.0 * scale;
    *[16u32, 20, 24, 32]
        .iter()
        .min_by(|a, b| (f64::from(**a) - want).abs().total_cmp(&(f64::from(**b) - want).abs()))
        .unwrap_or(&16)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [u32; 4] = [16, 20, 24, 32];

    fn look(shows: Shows, size: u32) -> Look {
        Look { size, shows, colours: Colours::on_taskbar(false), battery: 41, stage: 3, mark: None }
    }

    /// The icon as text: `#` fully covered, `+` in part, `.` clear.
    fn picture(look: &Look) -> Vec<String> {
        let sign = |p: &[u8]| match p[3] {
            0 => '.',
            255 => '#',
            _ => '+',
        };
        draw(look).chunks(look.size as usize * 4).map(|row| row.chunks(4).map(sign).collect()).collect()
    }

    #[test]
    fn every_choice_draws_at_every_size() {
        for shows in Shows::ALL {
            assert_eq!(Shows::parse(shows.name()), Some(shows));
            for size in SIZES {
                for mark in [None, Some(Mark::Low), Some(Mark::Unreachable)] {
                    for battery in [0, 5, 41, 99, 100, 255] {
                        let rgba = draw(&Look { mark, battery, ..look(shows, size) });
                        assert_eq!(rgba.len(), (size * size * 4) as usize);
                        assert!(rgba.chunks(4).any(|p| p[3] == 255), "{shows:?} at {size} px draws something");
                    }
                }
            }
        }
    }

    #[test]
    fn nothing_but_a_mark_has_a_soft_edge() {
        for shows in Shows::ALL {
            for size in SIZES {
                let rows = picture(&look(shows, size));
                assert!(rows.iter().all(|row| !row.contains('+')), "{shows:?} at {size} px: {rows:#?}");
            }
        }
        // The mouse stands where it is drawn, its buttons parted.
        let rows = picture(&look(Shows::Mouse, 20));
        assert_eq!((&rows[1], &rows[2][6..15], &rows[3][6..15]), (&".".repeat(20), "..#####..", ".#..#..#."));
        let hollow = picture(&Look { mark: Some(Mark::Unreachable), ..look(Shows::Mouse, 20) });
        assert_eq!(&hollow[3][6..15], ".+.....+.");
    }

    #[test]
    fn a_battery_fills_from_its_left_or_from_below() {
        let rows = picture(&Look { battery: 50, ..look(Shows::Battery, 16) });
        let drawn =
            [".#############..", ".#...........#..", ".#.#####.....##.", ".#.#####.....##.", ".#.#####.....##."];
        assert_eq!(rows[5..10], drawn, "a gap parts the fill from the outline");
        let rows = picture(&Look { battery: 50, ..look(Shows::MouseBattery, 20) });
        assert_eq!(rows[2], "....#####......###..");
        assert_eq!(rows[3], "...#..#..#....#####.");
        assert_eq!(rows[9], "..#.......#...#...#.", "the upper half is empty: 7 of 13 are filled");
        assert_eq!(rows[10], "..#.......#...#####.", "the fill touches the outline");
        assert_eq!(rows[17], "....#####.....#####.");
    }

    #[test]
    fn a_hollow_battery_is_one_even_outline() {
        for shows in [Shows::Battery, Shows::MouseBattery, Shows::StageBattery] {
            for size in SIZES {
                let away = Look { mark: Some(Mark::Unreachable), battery: 100, ..look(shows, size) };
                let rgba = draw(&away);
                let alpha = |x: usize, y: usize| rgba[(y * size as usize + x) * 4 + 3];
                let shapes = shapes(size as usize);
                let battery = if shows == Shows::Battery { &shapes.wide } else { &shapes.slim };
                let ([x, y, w, _], line) = (battery.body, shapes.line);
                let faint = (away.colours.away_alpha * 255.0).round() as u8;
                assert_eq!([alpha(x, y), alpha(x + w - 1, y), alpha(x, y + line)], [faint; 3], "no part painted twice");
                assert_eq!(alpha(x + w / 2, y + 2 * line), 0, "nothing inside: {shows:?} at {size} px");
            }
        }
    }

    #[test]
    fn a_batterys_tip_touches_its_body() {
        for shapes in [16, 20, 24, 32].map(shapes) {
            let ([x, y, w, h], [left, top, _, high]) = (shapes.wide.body, shapes.wide.tip);
            assert!(left == x + w && top > y && top + high < y + h);
            assert_eq!(top - y, y + h - top - high, "in the middle");
            let ([x, y, w, _], [left, top, wide, high]) = (shapes.slim.body, shapes.slim.tip);
            assert!(top + high == y && left - x == x + w - left - wide);
        }
    }

    #[test]
    fn two_digits_fill_the_icon_and_make_room_for_a_mark() {
        let number = Look { battery: 58, ..look(Shows::Number, 16) };
        let clear = "................";
        let digits = [
            "..#####...####..",
            ".######..######.",
            ".##......##..##.",
            ".##......##..##.",
            ".######...####..",
            ".######...####..",
            ".....##..##..##.",
            ".....##..##..##.",
            ".....##..##..##.",
            ".######..######.",
            ".#####....####..",
        ];
        let rows = picture(&number);
        assert_eq!(rows[2..13], digits);
        assert!(rows[..2].iter().chain(&rows[13..]).all(|row| row == clear), "{rows:#?}");

        // Two stand at the top and are one pixel lower, one keeps its height; the mark takes no bar of either.
        let marked = picture(&Look { mark: Some(Mark::Low), ..number });
        assert_eq!(marked[..8], digits[..8]);
        assert_eq!((marked[8].as_str(), &marked[9][..10]), (digits[9], ".#####...."));
        let stage = look(Shows::Stage, 16);
        let left = |rows: &[String]| rows.iter().filter_map(|row| row.find('#')).min();
        assert_eq!(
            (left(&picture(&stage)), left(&picture(&Look { mark: Some(Mark::Low), ..stage }))),
            (Some(4), Some(1))
        );
    }

    #[test]
    fn a_three_and_an_eight_have_a_waist() {
        let rows = |value| -> Vec<String> {
            let row = |row: &Vec<bool>| row.iter().map(|&lit| if lit { '#' } else { '.' }).collect();
            digit_pixels(value, digit(6, 11, 2)).iter().map(row).collect()
        };
        assert_eq!(rows(3)[3..7], ["....##", "#####.", "#####.", "....##"]);
        assert_eq!(rows(8)[3..7], ["##..##", ".####.", ".####.", "##..##"]);
    }

    #[test]
    fn no_digit_is_drawn_as_another() {
        for size in SIZES.map(|n| n as usize) {
            for of in [digit_size(size).0, lone_digit_size(size)] {
                let all: Vec<_> = (0..10).map(|value| digit_pixels(value, of)).collect();
                for one in 0..10 {
                    for other in 0..one {
                        assert_ne!(all[one], all[other], "{one} and {other} at {size}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_battery_beside_something_shows_its_level_at_every_size() {
        for size in SIZES {
            let lit = |battery| {
                let rgba = draw(&Look { battery, ..look(Shows::MouseBattery, size) });
                rgba.chunks(4).filter(|p| p[3] == 255).count()
            };
            assert!(lit(0) < lit(20) && lit(20) < lit(50) && lit(50) < lit(100), "at {size} px");
        }
    }

    #[test]
    fn the_icon_is_white_or_black_and_high_contrast_has_two_colours() {
        let colours = |colours, mark| {
            let rgba = draw(&Look { colours, mark, ..look(Shows::Number, 32) });
            let mut found: Vec<[u8; 4]> =
                rgba.chunks(4).filter(|p| p[3] == 255).map(|p| [p[0], p[1], p[2], p[3]]).collect();
            found.sort_unstable();
            found.dedup();
            found
        };
        assert_eq!(colours(Colours::on_taskbar(false), None), [[255; 4]]);
        assert_eq!(colours(Colours::on_taskbar(true), None), [[0, 0, 0, 255]]);
        let mode = HighContrast { background: [1, 2, 3], text: [250, 251, 0] };
        let two = [[1, 2, 3, 255], [250, 251, 0, 255]];
        for mark in [Mark::Low, Mark::Unreachable] {
            assert_eq!(colours(Colours::high_contrast(mode), Some(mark)), two, "{mark:?}");
        }
        let low = colours(Colours::on_taskbar(false), Some(Mark::Low));
        assert!(low.contains(&[0xf5, 0xa5, 0x24, 255]) && low.contains(&[0x11, 0x11, 0x11, 255]), "{low:?}");
    }

    #[test]
    fn a_mouse_that_cannot_be_reached_is_drawn_hollow_and_faintly() {
        for shows in [Shows::Battery, Shows::Mouse, Shows::MouseBattery] {
            let lit = |mark| picture(&Look { mark, ..look(shows, 16) }).concat().replace('.', "").len();
            assert!(lit(Some(Mark::Unreachable)) < lit(Some(Mark::Low)), "{shows:?}: less of it is drawn");
        }
        let mode = HighContrast { background: [0; 3], text: [255; 3] };
        for (colours, alpha) in [(Colours::on_taskbar(true), 140), (Colours::high_contrast(mode), 255)] {
            let rgba = draw(&Look { colours, mark: Some(Mark::Unreachable), ..look(Shows::Number, 16) });
            // The upper end of the 4, in the second row of pixels.
            assert_eq!(rgba[(16 + 2) * 4 + 3], alpha, "55%, but for a mode that has no third colour");
        }
    }

    #[test]
    fn the_size_follows_the_scaling() {
        assert_eq!((size_for(1.0), size_for(1.25), size_for(1.5), size_for(2.0)), (16, 20, 24, 32));
        assert_eq!((size_for(1.75), size_for(3.0)), (24, 32));
    }
}
