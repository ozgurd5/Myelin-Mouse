//! Lays a page out. There are three ways: from the top down (`Ui`), one beside the other (`line`), and at places of its
//! own (`free`). All numbers of a screen are units of 1/96 inch.
//!
//! What a control gets as its `Id` comes back in the `Action`. A control that is grey says why beside it, and in
//! `helped` as well, for whoever does not see it. `screens/all.rs` has an example of every control.

use std::rc::Rc;
use std::time::Duration;

use windows::Win32::Foundation::RECT;

use super::drawing::Drawing;
use super::node::{Acts, Id, Kind, Look, Node, Role, Tone, Value};
use super::note::{note, Told};
use super::range::{Range, Say};
use super::sizes::*;
use crate::frame::draw::{Face, Kit, Side};
use crate::frame::theme::Ink;

/// Where pointer and keyboard are, for a page that says something about it.
#[derive(Debug, Clone, Copy, Default)]
pub struct AtHand {
    pub hot: Option<Id>,
    pub focus: Option<Id>,
}

pub struct Ui<'a> {
    pub(super) kit: &'a Kit,
    pub(super) nodes: Vec<Node>,
    pub(super) left: i32,
    pub(super) right: i32,
    /// Where the next thing goes.
    pub(super) y: i32,
    above: Above,
    texts: u16,
    marks: u16,
    /// The one sentence of the screen, which stands in the strip above it.
    sentence: String,
    at_hand: AtHand,
    asked: Option<&'static str>,
    /// Lines beside a column, and where that ends.
    lines: Vec<(Id, i32)>,
    again: Option<Duration>,
}

/// What a heading comes after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Above {
    Nothing,
    Notices,
    Section,
}

/// A page that was laid out.
pub struct Page {
    pub nodes: Vec<Node>,
    pub high: i32,
    pub sentence: String,
    /// The page says something about the one of this name that is pointed at or has the keyboard.
    pub asked: Option<&'static str>,
    to_the_end: Vec<Id>,
    /// After this time it has to be laid out again.
    pub again: Option<Duration>,
}

impl Page {
    /// Its lines beside a column go down to its end, or to that of the room it is `seen` in, where that is lower.
    pub fn reach_down(&mut self, seen: i32) {
        for line in self.nodes.iter_mut().filter(|n| self.to_the_end.contains(&n.id)) {
            line.place.bottom = self.high.max(seen);
        }
    }
}

/// How wide a column is.
#[derive(Debug, Clone, Copy)]
pub enum Wide {
    Units(i32),
    /// So many parts of what the others leave.
    Part(i32),
}

/// A control that was just laid out, or several that are one.
pub struct Put<'n>(&'n mut [Node]);

impl Put<'_> {
    pub fn usable(self, yes: bool) -> Self {
        for node in self
            .0
            .iter_mut()
            .filter(|n| n.acts != Acts::Never || matches!(n.role, Role::Group | Role::Field | Role::Recorder))
        {
            node.enabled = yes;
            node.stop &= yes;
        }
        self
    }

    /// For a screen reader: why it is grey, or what it means.
    pub fn helped(self, text: &str) -> Self {
        // "?" keeps its own explanation.
        for node in self.0.iter_mut().filter(|n| !matches!(n.look, Look::Help(_))) {
            node.help = Some(text.into());
        }
        self
    }
}

/// A slider with its name, "?", limits, number box and unit.
pub struct RangeRow<'t> {
    pub id: Id,
    pub name: &'t str,
    pub explained: Option<&'t str>,
    /// Which values there are.
    pub limits: &'t str,
    pub range: Range,
    /// How the box writes the number: without its unit.
    pub boxed: fn(f64) -> String,
    pub unit: &'t str,
    pub writing: bool,
    pub usable: bool,
}

impl<'a> Ui<'a> {
    pub fn new(kit: &'a Kit, left: i32, right: i32, at_hand: AtHand) -> Self {
        Self {
            kit,
            nodes: Vec::new(),
            left,
            right,
            y: 0,
            above: Above::Nothing,
            texts: 0,
            marks: 0,
            sentence: String::new(),
            at_hand,
            asked: None,
            lines: Vec::new(),
            again: None,
        }
    }

    pub fn done(mut self) -> Page {
        for node in &self.nodes {
            // Nobody who hears the window would find it.
            let is_held = |holder| self.nodes.iter().any(|n| n.id == holder);
            debug_assert!(node.parent.is_none_or(is_held), "{:?} needs its Ui::group", node.id);
            let same = |n: &&Node| n.id == node.id;
            debug_assert!(self.nodes.iter().filter(same).count() == 1, "{:?} stands there twice", node.id);
        }
        // What holds others is as large as they are together.
        for at in 0..self.nodes.len() {
            if matches!(self.nodes[at].role, Role::List | Role::Group) {
                let id = self.nodes[at].id;
                let inside = self.nodes.iter().filter(|n| n.parent == Some(id)).map(|n| n.place);
                if let Some(all) = inside.reduce(around) {
                    self.nodes[at].place = all;
                }
            }
        }
        // With something below it, a line ends where the columns do.
        let to_the_end = self.lines.iter().filter(|(_, end)| *end == self.y).map(|(id, _)| *id).collect();
        Page {
            nodes: self.nodes,
            high: self.y + self.kit.px(LAST),
            sentence: self.sentence,
            asked: self.asked,
            to_the_end,
            again: self.again,
        }
    }

    pub fn sentence(&mut self, text: &str) {
        text.clone_into(&mut self.sentence);
    }

    /// How much room there is beside each other.
    pub fn width(&self) -> i32 {
        units(self.kit, self.right - self.left)
    }

    /// How wide a text is.
    pub fn wide(&self, text: &str) -> i32 {
        units(self.kit, self.kit.wide(text, Face::Words))
    }

    /// Of the choices of this name the one that is pointed at, else the one that has the keyboard: its number. The page
    /// is laid out again when that changes.
    pub fn meant(&mut self, name: &'static str) -> Option<u16> {
        self.asked = Some(name);
        let AtHand { hot, focus } = self.at_hand;
        [hot, focus].into_iter().flatten().find(|id| id.0 == name).map(|id| id.1)
    }

    /// What the page says is no longer true after this time from now, such as "2 minutes ago": then it is laid out
    /// again. Of several the shortest holds, until the next layout, which says it anew.
    pub fn again_after(&mut self, after: Duration) {
        self.again = Some(self.again.map_or(after, |before| before.min(after)));
    }

    pub fn gap(&mut self, units: i32) {
        self.y += self.kit.px(units);
    }

    /// So wide at most, in the middle.
    pub fn centered(&mut self, wide: i32, lay: impl FnOnce(&mut Self)) {
        let (left, right) = (self.left, self.right);
        let wide = self.kit.px(wide).min(right - left);
        self.left += (right - left - wide) / 2;
        self.right = self.left + wide;
        lay(self);
        (self.left, self.right) = (left, right);
    }

    // --- One beside the other

    /// So high at least; what is lower stands in the middle.
    pub fn line(&mut self, high: i32, lay: impl FnOnce(&mut Line<'_, 'a>)) {
        let (left, right, top) = (self.left, self.right, self.y);
        self.y += self.line_at(RECT { left, top, right, bottom: top + self.kit.px(high) }, lay);
    }

    /// Gives how high it became.
    fn line_at(&mut self, r: RECT, lay: impl FnOnce(&mut Line<'_, 'a>)) -> i32 {
        let mut line = Line { at: r.left, right: r.right, items: Vec::new(), ends: Vec::new(), ui: self };
        lay(&mut line);
        let (items, ends) = (std::mem::take(&mut line.items), std::mem::take(&mut line.ends));
        let high = items.iter().map(|(.., high)| *high).chain(ends.iter().map(|(_, high)| *high));
        let high = high.fold(r.bottom - r.top, i32::max);
        for (from, to, its) in items {
            for node in &mut self.nodes[from..to] {
                node.shift(0, r.top + (high - its) / 2);
            }
        }
        for (mut nodes, its) in ends {
            nodes.iter_mut().for_each(|n| n.shift(0, r.top + (high - its) / 2));
            self.nodes.append(&mut nodes);
        }
        high
    }

    // --- At places of its own

    /// Room for things that are laid out one by one, from its upper left corner.
    pub fn free(&mut self, high: i32, lay: impl FnOnce(&mut Free<'_, 'a>)) {
        let (left, top, right) = (self.left, self.y, self.right);
        self.y += self.kit.px(high);
        lay(&mut Free { ui: self, left, top, right });
    }

    /// Several pages beside each other; it goes on below the longest.
    pub fn columns(&mut self, wide: &[Wide], gap: i32, mut lay: impl FnMut(usize, &mut Self)) {
        let (left, right, top, above) = (self.left, self.right, self.y, self.above);
        let gap = self.kit.px(gap);
        let fixed: i32 = wide.iter().map(|w| if let Wide::Units(u) = w { self.kit.px(*u) } else { 0 }).sum();
        let parts: i32 = wide.iter().map(|w| if let Wide::Part(p) = w { *p } else { 0 }).sum();
        let rest = (right - left - fixed - gap * (wide.len() as i32 - 1)).max(0);
        let (mut at, mut bottom) = (left, top);
        for (n, wide) in wide.iter().enumerate() {
            let wide = match wide {
                Wide::Units(u) => self.kit.px(*u),
                Wide::Part(p) => rest * p / parts.max(1),
            };
            (self.left, self.right, self.y, self.above) = (at, at + wide, top, above);
            lay(n, self);
            bottom = bottom.max(self.y);
            at += wide + gap;
        }
        (self.left, self.right, self.y, self.above) = (left, right, bottom, Above::Section);
    }

    /// The same, with a line in the middle of each gap. It goes down to the end of the page, unless something is laid
    /// out below the columns.
    pub fn columns_with_line(&mut self, wide: &[Wide], gap: i32, mut lay: impl FnMut(usize, &mut Self)) {
        let (top, first) = (self.y, self.lines.len());
        self.columns(wide, gap, |n, ui| {
            if n > 0 {
                let right = ui.left - ui.kit.px(gap) / 2;
                let place = RECT { left: right - ui.kit.px(1), top, right, bottom: top };
                let line = ui.shade(Look::Fill(Ink::Line), place);
                ui.lines.push((line.id, top));
                ui.nodes.push(line);
            }
            lay(n, ui);
        });
        let end = self.y;
        for (id, its) in &mut self.lines[first..] {
            *its = end;
            if let Some(line) = self.nodes.iter_mut().find(|n| n.id == *id) {
                line.place.bottom = end;
            }
        }
    }

    /// What is laid out inside stands on the ground of a chosen row, and has the colors that belong to it.
    pub fn chosen(&mut self, lay: impl FnOnce(&mut Self)) {
        let (first, top) = (self.nodes.len(), self.y);
        lay(self);
        for node in &mut self.nodes[first..] {
            node.on_chosen = true;
        }
        let place = RECT { left: self.left, top, right: self.right, bottom: self.y };
        let strip = RECT { right: place.left + self.kit.px(STRIP), ..place };
        let ground = self.shade(Look::Fill(Ink::Selection), place);
        let strip = Node { on_chosen: true, ..self.shade(Look::Strip, strip) };
        self.nodes.splice(first..first, [ground, strip]);
    }

    pub(super) fn shade(&mut self, look: Look, place: RECT) -> Node {
        self.texts += 1;
        Node::new(Id("shade", self.texts), Role::Shade, "", look, place)
    }

    fn text_id(&mut self) -> Id {
        self.texts += 1;
        Id("text", self.texts)
    }

    fn row(&mut self, units: i32) -> RECT {
        let top = self.y;
        self.y += self.kit.px(units);
        RECT { left: self.left, top, right: self.right, bottom: self.y }
    }

    // --- From the top down

    pub fn heading(&mut self, text: &str) {
        self.head(text, |_| {});
    }

    /// A heading and what stands beside it: "?", "writing...", a link at the right end.
    pub fn head(&mut self, text: &str, lay: impl FnOnce(&mut Line<'_, 'a>)) {
        self.head_with(text, |_| {}, lay);
    }

    /// A heading that opens and closes what stands below it. `name` says what a press on it does.
    pub fn head_of(&mut self, id: Id, name: &str, open: bool, text: &str, lay: impl FnOnce(&mut Line<'_, 'a>)) {
        let before = |line: &mut Line<'_, 'a>| {
            // As high as a heading, so that it begins where every other does.
            line.chevron_of(id, name, open, HEADING);
        };
        self.head_with(text, before, lay);
    }

    fn head_with(&mut self, text: &str, before: impl FnOnce(&mut Line<'_, 'a>), lay: impl FnOnce(&mut Line<'_, 'a>)) {
        self.gap(match self.above {
            Above::Nothing => 0,
            Above::Notices => 12,
            Above::Section => SECTION,
        });
        self.above = Above::Section;
        self.line(HEADING, |line| {
            before(line);
            line.of(text, Face::Heading, Tone::Heading, Role::Heading, HEADING);
            lay(line);
        });
    }

    /// The first words of what stands instead of a screen.
    pub fn title(&mut self, text: &str) {
        let (id, place) = (self.text_id(), self.row(20));
        self.nodes.push(Node::new(id, Role::Heading, text, one_line(text, Face::Heading, Tone::Text), place));
    }

    /// Above them.
    pub fn large_sign(&mut self, sign: char) {
        const HIGH: i32 = 32;
        let place = RECT { right: self.left + self.kit.px(HIGH), ..self.row(HIGH) };
        let mark = self.shade(Look::Mark(sign, Face::LargeSigns, Tone::Muted), place);
        self.nodes.push(mark);
    }

    pub fn words(&mut self, text: &str, tone: Tone) {
        let lines = self.kit.wrapped(text, self.right - self.left, Face::Words);
        let (id, place) = (self.text_id(), self.row(LINE * lines.len() as i32));
        let look = Look::Words { lines, face: Face::Words, tone, side: Side::Left };
        self.nodes.push(Node::new(id, Role::Words, text, look, place));
    }

    /// Words behind the sign for a caution.
    pub fn caution(&mut self, text: &str) {
        self.marked('\u{E7BA}', Tone::Notice, text);
    }

    /// Words behind any other sign.
    pub fn marked(&mut self, sign: char, tone: Tone, text: &str) {
        let top = self.y;
        let place = RECT { left: self.left, top, right: self.left + self.kit.px(BOX), bottom: top + self.kit.px(LINE) };
        let mark = self.shade(Look::Mark(sign, Face::Signs, tone), place);
        self.nodes.push(mark);
        let left = self.left;
        self.left += self.kit.px(BOX + GAP);
        self.words(text, Tone::Text);
        self.left = left;
    }

    /// A message of the page itself. They stand above everything else.
    pub fn notice(&mut self, id: Id, text: &str, buttons: &[(Id, &str)]) {
        let told = Told { id, kind: Kind::Caution, text, buttons, close: None };
        self.y = note(self.kit, &mut self.nodes, (self.left, self.y, self.right), &told);
        self.above = Above::Notices;
    }

    /// Name and value in two columns, the first so wide.
    pub fn fact(&mut self, column: i32, name: &str, value: &str) {
        self.fact_behind(column, name, value, 0);
    }

    /// The battery, with how full it is; `None` is not known.
    pub fn battery_fact(&mut self, column: i32, name: &str, percent: Option<u8>) {
        let Some(percent) = percent else { return self.fact(column, name, "Unknown") };
        let (left, top) = (self.left + self.kit.px(column), self.y + self.kit.px(5));
        let (wide, high) = (self.kit.px(BATTERY.0), self.kit.px(BATTERY.1));
        self.fact_behind(column, name, &format!("{percent}%"), BATTERY.0 + PADDING);
        let place = RECT { left, top, right: left + wide, bottom: top + high };
        let shade = self.shade(Look::Battery(percent), place);
        self.nodes.push(shade);
    }

    fn fact_behind(&mut self, column: i32, name: &str, value: &str, before: i32) {
        let second = self.left + self.kit.px(column + before);
        let right = self.kit.wrapped_keys(value, self.right - second, Face::Words);
        let (id, mut place) = (self.text_id(), self.row(LINE * right.len() as i32 + 4));
        (place.top, place.bottom) = (place.top + self.kit.px(2), place.bottom - self.kit.px(2));
        let look = Look::Pair { left: vec![name.into()], right, second, tones: (Tone::Muted, Tone::Text) };
        self.nodes.push(Node::new(id, Role::Words, format!("{name}: {value}"), look, place));
    }

    /// Holds the choices of this name that are laid out after it, with `Line::radio`.
    pub fn group(&mut self, name: &'static str, label: &str) {
        self.nodes.push(Node::new(Id::group(name), Role::Group, label, Look::Nothing, RECT::default()));
    }

    /// Radio buttons in so many columns, one below the other.
    pub fn radios(
        &mut self,
        name: &'static str,
        label: &str,
        choices: &[&str],
        chosen: Option<usize>,
        columns: usize,
    ) -> Put<'_> {
        let first = self.nodes.len();
        self.group(name, label);
        let each = choices.len().div_ceil(columns.max(1));
        let wide = self.width() / columns.max(1) as i32;
        self.free(ROW * each as i32, |free| {
            for (n, text) in choices.iter().enumerate() {
                let (column, row) = ((n / each.max(1)) as i32, (n % each.max(1)) as i32);
                free.at(4 + column * wide, row * ROW, wide - 4, ROW, |line| {
                    line.radio(Id(name, n as u16), text, chosen == Some(n));
                });
            }
        });
        Put(&mut self.nodes[first..])
    }

    /// A list whose chosen row shows more. Choosing one of them may already write something, so the arrows only move,
    /// and `Space` or `Enter` chooses. `None`: the mouse holds something else.
    pub fn options(&mut self, name: &'static str, label: &str, rows: &[&str], chosen: Option<usize>) -> Put<'_> {
        let first = self.nodes.len();
        self.list(name, label);
        for (n, text) in rows.iter().enumerate() {
            let cells = vec![(12, (*text).to_owned(), Tone::Text)];
            self.row_of(Id(name, n as u16), ROW, Role::Option, cells, chosen == Some(n));
        }
        Put(&mut self.nodes[first..])
    }

    /// A list with columns, each so wide, with a line around it. The last one takes the rest. The arrows choose. Each
    /// row has a number of its own, which is that of its `Id`: with new rows above it, the chosen one and the keyboard
    /// stay with it. What `below` lays out stands under the chosen row, inside the list.
    pub fn table(
        &mut self,
        name: &'static str,
        label: &str,
        columns: &[(i32, &str)],
        rows: &[(u16, Vec<(String, Tone)>)],
        chosen: Option<u16>,
        below: impl FnOnce(&mut Self),
    ) {
        const HIGH: i32 = 22;
        let top = self.y;
        let starts: Vec<i32> = columns
            .iter()
            .scan(8, |at, (wide, _)| {
                let start = *at;
                *at += wide;
                Some(start)
            })
            .collect();
        self.gap(1);
        let head = self.row(HIGH);
        for (n, (_, text)) in columns.iter().enumerate() {
            let left = self.left + self.kit.px(starts[n]);
            let right = starts.get(n + 1).map_or(head.right, |next| self.left + self.kit.px(*next));
            let (id, look) = (self.text_id(), one_line(text, Face::Words, Tone::Muted));
            self.nodes.push(Node::new(id, Role::Words, *text, look, RECT { left, right, ..head }));
        }
        let line = self.row(1);
        let line = self.shade(Look::Fill(Ink::Line), line);
        self.nodes.push(line);
        self.list(name, label);
        let mut below = Some(below);
        for (number, cells) in rows {
            let cells = starts.iter().zip(cells).map(|(start, (text, tone))| (*start, text.clone(), *tone)).collect();
            let is_chosen = chosen == Some(*number);
            self.row_of(Id(name, *number), HIGH, Role::Row, cells, is_chosen);
            if let Some(below) = below.take_if(|_| is_chosen) {
                // As far from the lines as the cells.
                let (left, right, above) = (self.left, self.right, self.above);
                (self.left, self.right) = (left + self.kit.px(8), right - self.kit.px(8));
                below(self);
                (self.left, self.right, self.above) = (left, right, above);
            }
        }
        self.gap(1);
        let (one, all) = (self.kit.px(1), RECT { left: self.left, top, right: self.right, bottom: self.y });
        for side in [
            RECT { bottom: all.top + one, ..all },
            RECT { top: all.bottom - one, ..all },
            RECT { right: all.left + one, ..all },
            RECT { left: all.right - one, ..all },
        ] {
            let side = self.shade(Look::Fill(Ink::Line), side);
            self.nodes.push(side);
        }
    }

    /// Holds the rows of this name that come after it.
    fn list(&mut self, name: &'static str, label: &str) {
        self.nodes.push(Node::new(Id::group(name), Role::List, label, Look::Nothing, RECT::default()));
    }

    fn row_of(&mut self, id: Id, high: i32, role: Role, cells: Vec<(i32, String, Tone)>, chosen: bool) {
        let place = self.row(high);
        let words = cells.iter().map(|(_, text, _)| text.as_str()).collect::<Vec<_>>().join(", ");
        self.nodes.push(Node {
            parent: Some(Id::group(id.0)),
            role,
            value: Value::Chosen(chosen),
            acts: Acts::OnPress,
            ..Node::button(id, words, Look::Cells(cells), place)
        });
    }

    pub fn range(&mut self, row: RangeRow) -> Put<'_> {
        let first = self.nodes.len();
        let RangeRow { id, name, explained, limits, range, boxed, unit, writing, usable } = row;
        self.free(48, |free| {
            let wide = free.width();
            free.at(0, 0, 204, 24, |line| {
                line.words(name, if usable { Tone::Text } else { Tone::Muted });
                if let Some(text) = explained {
                    line.gap(4);
                    line.help(name, text);
                }
            });
            free.at(0, 24, 190, LINE, |line| {
                if writing {
                    line.writing(true);
                } else {
                    line.words(limits, Tone::Muted);
                }
            });
            let text = boxed(range.at);
            free.at(204, 4, wide - 204 - 124, CONTROL, |line| {
                line.slider(id, name, range, Some(boxed)).usable(usable);
            });
            let name = if unit.is_empty() { name.to_owned() } else { format!("{name}, {unit}") };
            free.at(wide - 36 - NUMBER, 4, NUMBER, CONTROL, |line| {
                line.number(id, &name, text, NUMBER).usable(usable);
            });
            free.at(wide - UNIT, 9, UNIT, LINE, |line| line.words(unit, Tone::Muted));
        });
        Put(&mut self.nodes[first..])
    }

    /// `name` is what a screen reader says for it. As large as the drawing is at this scale, or as there is room.
    #[cfg(feature = "recorded")] // Only the pages for the tests have one alone.
    pub fn drawing(&mut self, name: &str, drawing: &Rc<Drawing>) {
        let (left, top, right, bottom) = drawing.bounds();
        self.line(0, |line| line.mouse(name, drawing, ((right - left).ceil() as i32, (bottom - top).ceil() as i32)));
    }

    // Those that often stand alone.

    pub fn button(&mut self, id: Id, label: &str) -> Put<'_> {
        self.line(CONTROL, |line| {
            line.button(id, label);
        });
        self.last()
    }

    pub fn check(&mut self, id: Id, label: &str, ticked: bool) -> Put<'_> {
        self.line(ROW, |line| {
            line.check(id, label, ticked);
        });
        self.last()
    }

    /// Takes the next key somebody presses, and tells it as `What::Recorded`. `text` is what was recorded or is held;
    /// `None`: nothing yet.
    pub fn recorder(&mut self, id: Id, name: &str, text: Option<&str>) -> Put<'_> {
        const WAITS: &str = "Press a key...";
        let wide = self.right - self.left - self.kit.px(16);
        let lines = self.kit.wrapped_keys(text.unwrap_or(WAITS), wide, Face::Words);
        // Higher where two lines are not enough.
        let place = self.row(RECORDER.max(LINE * lines.len() as i32 + 12));
        let node = Node::new(id, Role::Recorder, name, Look::Recorder { lines, waits: text.is_none() }, place);
        self.nodes.push(Node { value: Value::Words(text.unwrap_or(WAITS).into()), stop: true, ..node });
        self.last()
    }

    fn last(&mut self) -> Put<'_> {
        self.put_since(self.nodes.len().saturating_sub(1))
    }

    /// Everything that was laid out since then.
    pub(super) fn put_since(&mut self, first: usize) -> Put<'_> {
        Put(&mut self.nodes[first..])
    }
}

/// Things beside each other. Each takes the room it needs, those that say so all that is left.
pub struct Line<'u, 'a> {
    ui: &'u mut Ui<'a>,
    /// Where the next thing goes, and where the room ends.
    at: i32,
    right: i32,
    /// From which to which node, and how high.
    items: Vec<(usize, usize, i32)>,
    ends: Vec<(Vec<Node>, i32)>,
}

impl<'a> Line<'_, 'a> {
    fn px(&self, units: i32) -> i32 {
        self.ui.kit.px(units)
    }

    pub fn gap(&mut self, units: i32) {
        self.at += self.px(units);
    }

    /// How much room is left.
    pub fn width(&self) -> i32 {
        units(self.ui.kit, self.right - self.at)
    }

    /// Lays out at the right end; what comes later has the room before it.
    pub fn end(&mut self, lay: impl FnOnce(&mut Line<'_, 'a>)) {
        let first = self.ui.nodes.len();
        let mut line = Line { at: self.at, right: self.right, items: Vec::new(), ends: Vec::new(), ui: &mut *self.ui };
        lay(&mut line);
        let (by, items) = (self.right - line.at, std::mem::take(&mut line.items));
        let mut nodes = self.ui.nodes.split_off(first);
        for (from, to, high) in items.into_iter().rev() {
            let mut its = nodes.split_off(from - first);
            its.truncate(to - from);
            its.iter_mut().for_each(|n| n.shift(by, 0));
            self.ends.insert(0, (its, high));
        }
        self.right = self.at + by;
    }

    fn put(&mut self, high: i32, nodes: impl IntoIterator<Item = Node>) -> Put<'_> {
        let from = self.ui.nodes.len();
        self.ui.nodes.extend(nodes);
        self.items.push((from, self.ui.nodes.len(), high));
        Put(&mut self.ui.nodes[from..])
    }

    /// The next room, so wide and high.
    fn room(&mut self, wide: i32, high: i32) -> RECT {
        let left = self.at;
        self.at += wide;
        RECT { left, top: 0, right: left + wide, bottom: high }
    }

    fn of(&mut self, text: &str, face: Face, tone: Tone, role: Role, high: i32) {
        let wide = self.ui.kit.wide(text, face).min((self.right - self.at).max(0));
        let place = self.room(wide, self.px(high));
        let id = self.ui.text_id();
        self.put(place.bottom, [Node::new(id, role, text, one_line(text, face, tone), place)]);
    }

    // --- Words and signs

    /// One line. What does not fit ends in three dots.
    pub fn words(&mut self, text: &str, tone: Tone) {
        if !text.is_empty() {
            self.of(text, Face::Words, tone, Role::Words, LINE);
        }
    }

    /// The large letters of a heading, for a number that matters.
    pub fn big(&mut self, text: &str, tone: Tone) {
        self.of(text, Face::Heading, tone, Role::Words, 20);
    }

    /// In all the room that is left, in as many lines as it takes.
    pub fn rest(&mut self, text: &str, tone: Tone) {
        let wide = (self.right - self.at).max(0);
        let lines = self.ui.kit.wrapped(text, wide, Face::Words);
        let place = self.room(wide, self.px(LINE) * lines.len() as i32);
        let look = Look::Words { lines, face: Face::Words, tone, side: Side::Left };
        let id = self.ui.text_id();
        self.put(place.bottom, [Node::new(id, Role::Words, text, look, place)]);
    }

    /// "writing...", while a change is under way.
    pub fn writing(&mut self, yes: bool) {
        self.ui.marks += 1;
        let id = Id("writing", self.ui.marks);
        if yes {
            const TEXT: &str = "writing...";
            let place = self.room(self.ui.kit.wide(TEXT, Face::Words), self.px(LINE));
            self.put(
                place.bottom,
                [Node::new(id, Role::Status, TEXT, one_line(TEXT, Face::Words, Tone::Muted), place)],
            );
        }
    }

    /// A sign of Windows' font that says nothing new to whoever hears the page.
    pub fn mark(&mut self, sign: char, tone: Tone) {
        let place = self.room(self.px(BOX), self.px(BOX));
        let node = self.ui.shade(Look::Mark(sign, Face::Signs, tone), place);
        self.put(place.bottom, [node]);
    }

    /// "?" behind the name of something. The explanation begins below the start of this line.
    pub fn help(&mut self, of: &str, text: &str) {
        self.ui.marks += 1;
        let (id, left) = (Id("help", self.ui.marks), self.ui.left);
        let place = self.room(self.px(HELP_AREA), self.px(HELP_AREA));
        let node = Node::button(id, format!("About {of}"), Look::Help(left), place);
        self.put(place.bottom, [Node { help: Some(text.into()), ..node }]);
    }

    pub fn battery(&mut self, percent: u8) {
        let place = self.room(self.px(LARGE_BATTERY.0), self.px(LARGE_BATTERY.1));
        let node = self.ui.shade(Look::Battery(percent), place);
        self.put(place.bottom, [node]);
    }

    /// The wheel in the colors of its light, from the top; none when it is off.
    pub fn wheel(&mut self, name: &str, colors: &[u32]) {
        let place = self.room(self.px(WHEEL.0), self.px(WHEEL.1));
        let id = self.ui.text_id();
        self.put(place.bottom, [Node::new(id, Role::Picture, name, Look::Wheel(colors.to_vec()), place)]);
    }

    /// The mouse, as large as fits into this.
    pub fn mouse(&mut self, name: &str, drawing: &Rc<Drawing>, (wide, high): (i32, i32)) {
        let place = self.room(self.px(wide).min((self.right - self.at).max(0)), self.px(high));
        let id = self.ui.text_id();
        self.put(place.bottom, [Node::new(id, Role::Picture, name, Look::Mouse(Rc::clone(drawing)), place)]);
    }

    // --- Buttons

    pub fn button(&mut self, id: Id, label: &str) -> Put<'_> {
        let wide = self.ui.kit.wide(label, Face::Words) + 2 * self.px(PADDING);
        let place = self.room(wide, self.px(CONTROL));
        self.put(place.bottom, [Node::button(id, label, Look::Press, place)])
    }

    pub fn sign(&mut self, id: Id, name: &str, sign: char) -> Put<'_> {
        let place = self.room(self.px(SIGN.0), self.px(SIGN.1));
        self.put(place.bottom, [Node::button(id, name, Look::Sign { sign, open: false }, place)])
    }

    /// Opens and closes what stands below it.
    #[cfg(feature = "recorded")] // Only the page of all controls has one that is not in a heading.
    pub fn chevron(&mut self, id: Id, name: &str, open: bool) -> Put<'_> {
        self.chevron_of(id, name, open, SIGN.1)
    }

    fn chevron_of(&mut self, id: Id, name: &str, open: bool, high: i32) -> Put<'_> {
        let place = self.room(self.px(HELP_AREA), self.px(high));
        self.put(place.bottom, [Node { value: Value::Open(open), ..Node::button(id, name, Look::Chevron, place) }])
    }

    /// To another screen: ask for it with `Later::go`.
    pub fn link(&mut self, id: Id, label: &str) -> Put<'_> {
        let place = self.room(self.ui.kit.wide(label, Face::Words) + self.px(16), self.px(LINK));
        self.put(place.bottom, [Node { role: Role::Link, ..Node::button(id, label, Look::Link, place) }])
    }

    /// Opens a menu: ask for it with `Later::menu_at`.
    pub fn drop(&mut self, id: Id, label: &str, wide: i32) -> Put<'_> {
        let place = self.room(self.px(wide), self.px(CONTROL));
        let node = Node::button(id, label, Look::Drop, place);
        self.put(place.bottom, [Node { role: Role::Drop, acts: Acts::OnPress, ..node }])
    }

    // --- Choices

    pub fn check(&mut self, id: Id, label: &str, ticked: bool) -> Put<'_> {
        let place = self.room(self.ui.kit.wide(label, Face::Words) + self.px(BOX + GAP), self.px(ROW));
        let node = Node::button(id, label, Look::Check, place);
        self.put(place.bottom, [Node { role: Role::Check, value: Value::Ticked(ticked), ..node }])
    }

    /// One of the group of its name.
    pub fn radio(&mut self, id: Id, label: &str, chosen: bool) -> Put<'_> {
        let place = self.room(self.ui.kit.wide(label, Face::Words) + self.px(BOX + GAP), self.px(ROW));
        self.put(place.bottom, [choice(id, label, chosen, Look::Radio, place)])
    }

    /// Joined buttons, each so wide, with one line or several. `None`: the mouse holds something else.
    pub fn choices(
        &mut self,
        name: &'static str,
        label: &str,
        choices: &[&[(&str, Tone)]],
        chosen: Option<usize>,
        wide: i32,
    ) -> Put<'_> {
        let lines = choices.iter().map(|lines| lines.len()).max().unwrap_or(1) as i32;
        let high = self.px(if lines == 1 { LOW_CHOICE } else { lines * LINE + 8 });
        let mut nodes = vec![Node::new(Id::group(name), Role::Group, label, Look::Nothing, RECT::default())];
        for (n, lines) in choices.iter().enumerate() {
            let mut place = self.room(self.px(wide), high);
            if n > 0 {
                // They share an edge.
                place.left -= self.px(1);
                place.right -= self.px(1);
                self.at = place.right;
            }
            let words = lines.iter().map(|(text, _)| *text).collect::<Vec<_>>().join(", ");
            let look = Look::Choice(lines.iter().map(|(text, tone)| ((*text).to_owned(), *tone)).collect());
            nodes.push(choice(Id(name, n as u16), &words, chosen == Some(n), look, place));
        }
        self.put(high, nodes)
    }

    /// Colors with their names.
    pub fn swatches(
        &mut self,
        name: &'static str,
        label: &str,
        colors: &[(&str, u32)],
        chosen: Option<usize>,
    ) -> Put<'_> {
        let high = self.px(CONTROL);
        let mut nodes = vec![Node::new(Id::group(name), Role::Group, label, Look::Nothing, RECT::default())];
        for (n, (color, rgb)) in colors.iter().enumerate() {
            if n > 0 {
                self.gap(GAP);
            }
            let place = self.room(high, high);
            nodes.push(choice(Id(name, n as u16), color, chosen == Some(n), Look::Swatch(*rgb), place));
        }
        self.put(high, nodes)
    }

    // --- Numbers and texts

    /// In all the room that is left. `boxed`: a number box of the same `Id` shows where the knob is, written this way.
    pub fn slider(&mut self, id: Id, name: &str, range: Range, boxed: Option<fn(f64) -> String>) -> Put<'_> {
        self.slides(id, name, range, boxed, Look::Slider)
    }

    /// Over all colors, from 0 to 360 degrees.
    pub fn hue(&mut self, id: Id, name: &str, range: Range) -> Put<'_> {
        self.slides(id, name, range, None, Look::Hue)
    }

    fn slides(&mut self, id: Id, name: &str, range: Range, boxed: Option<fn(f64) -> String>, look: Look) -> Put<'_> {
        // At the ends of the line the knob stands out by half.
        let half = self.px(KNOB.0);
        let wide = (self.right - self.at).max(2 * half);
        let r = self.room(wide, self.px(CONTROL));
        let place = RECT { left: r.left - half, right: r.right + half, ..r };
        self.put(
            place.bottom,
            [Node {
                role: Role::Slider,
                value: Value::Range(range),
                acts: Acts::Dragged,
                shown_in: boxed.map(|say| (id.boxed(), Say(say))),
                ..Node::button(id, name, look, place)
            }],
        )
    }

    /// Windows' own field for a number. What is typed comes back as text, under the same `Id` as its slider.
    pub fn number(&mut self, id: Id, name: &str, text: String, wide: i32) -> Put<'_> {
        self.typed(id.boxed(), name, text, wide, true)
    }

    pub fn field(&mut self, id: Id, name: &str, text: String, wide: i32) -> Put<'_> {
        self.typed(id, name, text, wide, false)
    }

    fn typed(&mut self, id: Id, name: &str, text: String, wide: i32, number: bool) -> Put<'_> {
        let place = self.room(self.px(wide), self.px(CONTROL));
        let node = Node::new(id, Role::Field, name, Look::Field { number }, place);
        self.put(place.bottom, [Node { value: Value::Words(text), stop: true, ..node }])
    }
}

/// Room where each thing has a place of its own.
pub struct Free<'u, 'a> {
    ui: &'u mut Ui<'a>,
    left: i32,
    top: i32,
    right: i32,
}

impl<'a> Free<'_, 'a> {
    pub fn width(&self) -> i32 {
        units(self.ui.kit, self.right - self.left)
    }

    fn place(&self, left: i32, top: i32, wide: i32, high: i32) -> RECT {
        let px = |units| self.ui.kit.px(units);
        let (left, top) = (self.left + px(left), self.top + px(top));
        RECT { left, top, right: left + px(wide), bottom: top + px(high) }
    }

    /// A line there: what is lower than it stands in its middle.
    pub fn at(&mut self, left: i32, top: i32, wide: i32, high: i32, lay: impl FnOnce(&mut Line<'_, 'a>)) {
        let place = self.place(left, top, wide, high);
        self.ui.line_at(place, lay);
    }

    pub fn fill(&mut self, left: i32, top: i32, wide: i32, high: i32, ink: Ink) {
        let place = self.place(left, top, wide, high);
        let node = self.ui.shade(Look::Fill(ink), place);
        self.ui.nodes.push(node);
    }

    /// A word of a scale, with its middle there; at either end it stays in the room. Only for the eye: a slider says
    /// by itself between which ends it is.
    pub fn scale_word(&mut self, x: i32, top: i32, text: &str) {
        const HIGH: i32 = 16;
        let wide = self.ui.kit.wide(text, Face::Words);
        let left = (self.left + self.ui.kit.px(x) - wide / 2).min(self.right - wide).max(self.left);
        let place = RECT { left, right: left + wide, ..self.place(0, top, 0, HIGH) };
        let node = self.ui.shade(one_line(text, Face::Words, Tone::Muted), place);
        self.ui.nodes.push(node);
    }
}

fn choice(id: Id, name: &str, chosen: bool, look: Look, place: RECT) -> Node {
    Node {
        parent: Some(Id::group(id.0)),
        role: Role::Choice,
        value: Value::Chosen(chosen),
        ..Node::button(id, name, look, place)
    }
}

fn one_line(text: &str, face: Face, tone: Tone) -> Look {
    Look::Words { lines: vec![text.into()], face, tone, side: Side::Left }
}

fn units(kit: &Kit, pixels: i32) -> i32 {
    pixels * 96 / kit.dpi as i32
}

pub(super) fn around(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(page: &Page, id: Id) -> (i32, i32, i32, i32) {
        let r = page.nodes.iter().find(|n| n.id == id).expect("it is there").place;
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    }

    /// The page of the smallest window: 755 wide.
    fn page(lay: impl FnOnce(&mut Ui)) -> Page {
        let kit = Kit::new(96, "Consolas");
        let mut ui = Ui::new(&kit, 20, 775, AtHand::default());
        lay(&mut ui);
        ui.done()
    }

    #[test]
    fn a_range_stands_where_the_design_has_it() {
        let page = page(|ui| {
            ui.heading("Sleep");
            ui.range(RangeRow {
                id: Id("sleep", 0),
                name: "Sleep after",
                explained: Some("How long the mouse waits."),
                limits: "1 to 15 minutes",
                range: Range::even((1.0, 15.0), 0.5, 5.0, |n| n.to_string()),
                boxed: |n| n.to_string(),
                unit: "min",
                writing: false,
                usable: true,
            });
        });
        // The line runs from 204 to 124 before the end; the knob stands out by 5 at either end.
        assert_eq!(at(&page, Id("sleep", 0)), (20 + 204 - 5, 28 + 4, 755 - 204 - 124 + 10, 28));
        assert_eq!(at(&page, Id("sleep", 0).boxed()), (775 - 36 - 72, 32, 72, 28));
        assert_eq!(page.high, 28 + 48 + 8);
    }

    #[test]
    fn what_stands_at_the_end_of_a_line_leaves_the_rest_to_the_others() {
        let page = page(|ui| {
            ui.line(32, |line| {
                line.end(|line| {
                    line.sign(Id("a", 0), "a", 'a');
                    line.gap(8);
                    line.sign(Id("b", 0), "b", 'b');
                });
                line.rest(&"word ".repeat(60), Tone::Muted);
            });
        });
        let text = page.nodes.iter().find(|n| n.role == Role::Words).expect("the text").place;
        let high = text.bottom - text.top;
        assert!(high > 32 && high % 18 == 0, "it takes several lines: {high}");
        assert_eq!(at(&page, Id("b", 0)), (775 - 32, (high - 30) / 2, 32, 30));
        assert_eq!(at(&page, Id("a", 0)).0, 775 - 32 - 8 - 32);
        assert_eq!(text.right, 775 - 72);
        assert_eq!(page.nodes[0].role, Role::Words, "it is read first");
    }

    #[test]
    fn a_row_of_choices_shares_its_edges() {
        let page = page(|ui| {
            ui.line(44, |line| {
                let hz: [&[(&str, Tone)]; 2] =
                    [&[("125 Hz", Tone::Text), ("every 8 ms", Tone::Muted)], &[("500 Hz", Tone::Text)]];
                line.choices("rate", "Report rate", &hz, Some(1), 104).usable(false);
            });
        });
        assert_eq!(at(&page, Id("rate", 0)), (20, 0, 104, 44));
        assert_eq!(at(&page, Id("rate", 1)), (123, 0, 104, 44));
        assert_eq!(at(&page, Id::group("rate")), (20, 0, 207, 44), "what holds them");
        assert!(page.nodes.iter().all(|n| !n.enabled && !n.stop));
    }

    #[test]
    fn columns_go_on_below_the_longest() {
        let page = page(|ui| {
            ui.columns(&[Wide::Part(1), Wide::Units(248)], 16, |n, ui| {
                ui.heading("One");
                if n == 1 {
                    ui.button(Id("one", 0), "One");
                }
            });
            ui.heading("Below");
        });
        assert_eq!(at(&page, Id("one", 0)).0, 775 - 248);
        let below = page.nodes.iter().find(|n| n.name == "Below").expect("it is there").place;
        assert_eq!(below.top, 28 + 28 + 16);
    }

    #[test]
    fn a_line_beside_a_column_goes_down_to_the_end_unless_something_stands_below() {
        let both = |ui: &mut Ui| {
            ui.heading("Above");
            ui.columns_with_line(&[Wide::Part(1), Wide::Units(248)], 16, |n, ui| {
                (0..=n).for_each(|_| ui.words("One line", Tone::Text));
            });
        };
        let line = |page: &Page| {
            let mut lines = page.nodes.iter().filter(|n| matches!(n.look, Look::Fill(Ink::Line)));
            let r = lines.next().expect("a line").place;
            assert!(lines.next().is_none(), "one gap, one line");
            (r.left, r.right - r.left, r.top, r.bottom)
        };
        let (at, columns, high) = (775 - 248 - 9, 28 + 2 * 18, 28 + 2 * 18 + 8);
        let mut last = page(both);
        last.reach_down(500);
        assert_eq!(line(&last), (at, 1, 28, 500), "to the end of what is in sight");
        let mut long = page(both);
        long.reach_down(30);
        assert_eq!((line(&long), long.high), ((at, 1, 28, high), high), "to the end of the page");
        let mut more = page(|ui| {
            both(ui);
            ui.heading("Below");
        });
        more.reach_down(500);
        assert_eq!(line(&more), (at, 1, 28, columns), "not through what stands below");
    }

    #[test]
    fn a_row_has_its_own_number_and_shows_more_below_it() {
        let cells = |text: &str| vec![(text.to_owned(), Tone::Text), ("ok".to_owned(), Tone::Muted)];
        let rows = [(9, cells("new")), (7, cells("chosen")), (6, cells("old"))];
        let table = |chosen: Option<u16>| {
            page(|ui| {
                ui.table("log", "Log", &[(80, "Time"), (100, "Answer")], &rows, chosen, |ui| {
                    ui.words("More of it", Tone::Text);
                });
                ui.button(Id("after", 0), "After");
            })
        };
        let shut = table(None);
        assert!(!shut.nodes.iter().any(|n| n.name == "More of it"));
        let open = table(Some(7));
        let more = open.nodes.iter().find(|n| n.name == "More of it").expect("it is there").place;
        let place = |page: &Page, number: u16| at(page, Id("log", number)).1;
        assert_eq!(place(&open, 9), place(&shut, 9));
        assert_eq!((more.left, more.top), (28, place(&open, 7) + 22));
        assert_eq!(place(&open, 6), more.bottom, "the next row makes room");
        assert_eq!(at(&open, Id("after", 0)).1, at(&shut, Id("after", 0)).1 + 18);
        let chosen = open.nodes.iter().filter(|n| n.value == Value::Chosen(true)).map(|n| n.id).collect::<Vec<_>>();
        assert_eq!(chosen, [Id("log", 7)]);
    }

    #[test]
    fn a_long_shortcut_is_shown_whole() {
        let long = "Ctrl+Shift+Alt+Win+Print Screen";
        let kit = Kit::new(96, "Consolas");
        let wide = 120 + kit.letters(9);
        let mut ui = Ui::new(&kit, 20, 20 + wide, AtHand::default());
        ui.fact(120, "Thumb button", long);
        let high = ui.y;
        ui.recorder(Id("key", 0), "Key", Some(&[long; 9].join("+")));
        let page = ui.done();
        let Look::Pair { right, .. } = &page.nodes[0].look else { panic!("{:?}", page.nodes[0]) };
        assert_eq!((right.len(), high), (5, 5 * 18 + 4), "{right:?}");
        assert!(right.iter().all(|line| kit.wide(line, Face::Words) <= wide - 120), "{right:?}");
        let Look::Recorder { lines, .. } = &page.nodes[1].look else { panic!("{:?}", page.nodes[1]) };
        let place = page.nodes[1].place;
        assert!(lines.len() > 2 && place.bottom - place.top == lines.len() as i32 * 18 + 12, "{place:?} {lines:?}");
    }

    #[test]
    fn a_list_may_hold_none_of_them() {
        let page = page(|ui| {
            ui.options("kind", "Kind", &["One", "Another"], None);
        });
        let mut nodes = page.nodes;
        assert!(nodes.iter().all(|n| n.value != Value::Chosen(true)));
        crate::controls::group::settle(&mut nodes, None);
        assert_eq!(nodes.iter().filter(|n| n.stop).map(|n| n.id).collect::<Vec<_>>(), [Id("kind", 0)]);
    }

    #[test]
    fn a_word_of_a_scale_stands_over_its_place_and_stays_in_the_room() {
        let page = page(|ui| {
            ui.free(16, |free| {
                for x in [0, 300, 755] {
                    free.scale_word(x, 0, "1600");
                }
            });
        });
        let words: Vec<RECT> = page.nodes.iter().map(|n| n.place).collect();
        assert!(page.nodes.iter().all(|n| n.role == Role::Shade), "only for the eye");
        let wide = words[1].right - words[1].left;
        assert_eq!((words[0].left, words[1].left, words[2].right), (20, 20 + 300 - wide / 2, 775));
    }

    #[test]
    fn a_heading_that_opens_is_one_for_a_reader_too() {
        let page = page(|ui| {
            ui.heading("First");
            ui.head_of(Id("log", 0), "Show the log", false, "Log", |line| line.help("log", "What was sent."));
        });
        let heading = page.nodes.iter().find(|n| n.name == "Log").expect("the heading");
        assert_eq!((heading.role, heading.place.left), (Role::Heading, 20 + 24));
        assert_eq!(at(&page, Id("log", 0)).0, 20);
        let button = page.nodes.iter().find(|n| n.id == Id("log", 0)).expect("the chevron");
        assert_eq!((button.name.as_str(), &button.value), ("Show the log", &Value::Open(false)));
        let as_ever = self::page(|ui| {
            ui.heading("First");
            ui.heading("Log");
        });
        assert_eq!(heading.place.top, as_ever.nodes[1].place.top, "it stands as every other");
        assert_eq!(page.high, as_ever.high, "and so does what comes below it");
        assert_eq!((button.place.top, button.place.bottom), (heading.place.top, heading.place.bottom));
    }

    #[test]
    fn the_shortest_wish_to_be_laid_out_again_holds() {
        let [long, short] = [60, 5].map(Duration::from_secs);
        let page_of = |wishes: &[Duration]| page(|ui| wishes.iter().for_each(|after| ui.again_after(*after)));
        assert_eq!(page_of(&[long, short]).again, Some(short));
        assert_eq!(page_of(&[short, long]).again, Some(short));
        assert_eq!(page_of(&[]).again, None);
    }

    #[test]
    fn it_asks_for_what_is_meant_only_where_somebody_does() {
        let kit = Kit::new(96, "Consolas");
        let (hot, focus) = (Some(Id("other", 1)), Some(Id("media", 3)));
        let mut ui = Ui::new(&kit, 0, 500, AtHand { hot, focus });
        assert_eq!(ui.meant("media"), Some(3), "the keyboard, as the pointer is elsewhere");
        assert_eq!(ui.done().asked, Some("media"));
        assert_eq!(page(|ui| ui.heading("x")).asked, None);
    }
}
