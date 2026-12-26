//! Smooth curves, which GDI does not have: the drawing of the mouse, and what is round in a page. A shape becomes
//! polygons, and each pixel gets exactly the part of it that the shape covers. No library: waking one would cost the
//! start more than all of this drawing.

use windows::Win32::Foundation::RECT;

/// Closed polygons, in pixels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shape(Vec<Vec<(f32, f32)>>);

/// Flat pieces of a curve per unit of the square root of its size: finer cannot be seen.
const FINENESS: f32 = 2.5;

impl Shape {
    /// The outline of an SVG path. Each part is taken as closed, as every path of a drawing is. `None` for a letter
    /// that is not known, so that a new drawing which needs one is noticed by its test.
    pub fn path(d: &str) -> Option<Self> {
        let mut shape = Self::default();
        let (mut at, mut first) = ((0.0, 0.0), (0.0, 0.0));
        let mut words = words(d).peekable();
        let mut letter = ' ';
        while let Some(word) = words.peek() {
            if let Word::Letter(next) = *word {
                letter = next;
                words.next();
                if letter.eq_ignore_ascii_case(&'z') {
                    at = first;
                    continue;
                }
            }
            let from = if letter.is_ascii_lowercase() { at } else { (0.0, 0.0) };
            let mut number = || match words.next() {
                Some(Word::Number(n)) => Some(n),
                _ => None,
            };
            let mut point = || Some((from.0 + number()?, from.1 + number()?));
            match letter.to_ascii_uppercase() {
                'M' => {
                    at = point()?;
                    first = at;
                    shape.0.push(vec![at]);
                    // Further pairs after a move are lines.
                    letter = if letter == 'm' { 'l' } else { 'L' };
                }
                'L' => {
                    at = point()?;
                    shape.to(at);
                }
                'H' => {
                    at.0 = from.0 + number()?;
                    shape.to(at);
                }
                'V' => {
                    at.1 = from.1 + number()?;
                    shape.to(at);
                }
                'Q' => {
                    let (c, end) = (point()?, point()?);
                    let third = |a: f32, b: f32| a + (b - a) * 2.0 / 3.0;
                    shape.curve(at, (third(at.0, c.0), third(at.1, c.1)), (third(end.0, c.0), third(end.1, c.1)), end);
                    at = end;
                }
                'C' => {
                    let (a, b, end) = (point()?, point()?, point()?);
                    shape.curve(at, a, b, end);
                    at = end;
                }
                _ => return None,
            }
        }
        Some(shape)
    }

    pub fn rounded(x: f32, y: f32, width: f32, height: f32, radius: f32) -> Self {
        let r = radius.min(width / 2.0).min(height / 2.0);
        // How far the handles of a curve lie out for a quarter of a circle.
        let h = r * (1.0 - 0.552_284_8);
        let (right, bottom) = (x + width, y + height);
        let mut shape = Self(vec![vec![(x + r, y)]]);
        shape.to((right - r, y));
        shape.curve((right - r, y), (right - h, y), (right, y + h), (right, y + r));
        shape.to((right, bottom - r));
        shape.curve((right, bottom - r), (right, bottom - h), (right - h, bottom), (right - r, bottom));
        shape.to((x + r, bottom));
        shape.curve((x + r, bottom), (x + h, bottom), (x, bottom - h), (x, bottom - r));
        shape.to((x, y + r));
        shape.curve((x, y + r), (x, y + h), (x + h, y), (x + r, y));
        shape
    }

    pub fn circle(x: f32, y: f32, radius: f32) -> Self {
        Self::rounded(x - radius, y - radius, 2.0 * radius, 2.0 * radius, radius)
    }

    /// Moved first, then made larger.
    pub fn placed(mut self, dx: f32, dy: f32, scale: f32) -> Self {
        for p in self.0.iter_mut().flatten() {
            *p = ((p.0 + dx) * scale, (p.1 + dy) * scale);
        }
        self
    }

    /// The line along its edge: half of `width` outside, half inside.
    pub fn outline(&self, width: f32) -> Self {
        let mut line = Self::default();
        for ring in &self.0 {
            let mut points = ring.clone();
            points.dedup_by(|a, b| (a.0 - b.0).hypot(a.1 - b.1) < 1e-3);
            while points.len() > 1 && distance(points[0], points[points.len() - 1]) < 1e-3 {
                points.pop();
            }
            if points.len() < 3 {
                continue;
            }
            line.0.push(beside(&points, width / 2.0));
            let mut inner = beside(&points, -width / 2.0);
            inner.reverse();
            line.0.push(inner);
        }
        line
    }

    /// The line along its edge in dashes of so many units with gaps between them.
    pub fn dashes(&self, width: f32, (dash, gap): (f32, f32)) -> Self {
        let mut line = Self::default();
        for ring in self.0.iter().filter(|ring| ring.len() > 1) {
            let mut left = dash;
            let mut now = vec![ring[0]];
            for i in 0..ring.len() {
                let (mut from, to) = (ring[i], ring[(i + 1) % ring.len()]);
                // From one end of a dash or a gap to the next, as long as this piece of the edge goes.
                while distance(from, to) > left {
                    let part = left / distance(from, to);
                    from = (from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
                    if now.is_empty() {
                        (now, left) = (vec![from], dash);
                    } else {
                        now.push(from);
                        line.0.extend(stroke(&std::mem::take(&mut now), width));
                        left = gap;
                    }
                }
                left -= distance(from, to);
                if !now.is_empty() {
                    now.push(to);
                }
            }
            line.0.extend(stroke(&now, width));
        }
        line
    }

    /// A line through these points, which does not go back to the first.
    pub fn line(points: &[(f32, f32)], width: f32) -> Self {
        Self(stroke(points, width).into_iter().collect())
    }

    /// Whether the point lies inside of it.
    pub fn holds(&self, x: f32, y: f32) -> bool {
        let crossed = |(p, q): ((f32, f32), (f32, f32))| {
            (p.1 > y) != (q.1 > y) && x < p.0 + (q.0 - p.0) * (y - p.1) / (q.1 - p.1)
        };
        let count = |ring: &Vec<(f32, f32)>| {
            (0..ring.len()).filter(|&i| crossed((ring[i], ring[(i + 1) % ring.len()]))).count()
        };
        self.0.iter().map(count).sum::<usize>() % 2 == 1
    }

    pub fn place(&self) -> RECT {
        let (left, top, right, bottom) = self.bounds();
        RECT { left, top, right, bottom }
    }

    /// left, top, right, bottom of the pixels it touches.
    pub fn bounds(&self) -> (i32, i32, i32, i32) {
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in self.0.iter().flatten() {
            b = (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1));
        }
        if b.0 > b.2 {
            return (0, 0, 0, 0);
        }
        (b.0.floor() as i32, b.1.floor() as i32, b.2.ceil() as i32, b.3.ceil() as i32)
    }

    fn to(&mut self, p: (f32, f32)) {
        match self.0.last_mut() {
            Some(ring) => ring.push(p),
            None => self.0.push(vec![p]),
        }
    }

    fn curve(&mut self, from: (f32, f32), a: (f32, f32), b: (f32, f32), end: (f32, f32)) {
        let long = distance(from, a) + distance(a, b) + distance(b, end);
        let pieces = (long.sqrt() * FINENESS).ceil().clamp(2.0, 64.0);
        for i in 1..=pieces as u32 {
            let t = i as f32 / pieces;
            let u = 1.0 - t;
            let mix = |p: f32, q: f32, r: f32, s: f32| {
                u * u * u * p + 3.0 * u * u * t * q + 3.0 * u * t * t * r + t * t * t * s
            };
            self.to((mix(from.0, a.0, b.0, end.0), mix(from.1, a.1, b.1, end.1)));
        }
    }
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// An open line as a ring around it: along one side and back along the other. `None` for a point.
fn stroke(points: &[(f32, f32)], width: f32) -> Option<Vec<(f32, f32)>> {
    let mut points = points.to_vec();
    points.dedup_by(|a, b| distance(*a, *b) < 1e-3);
    let last = points.len().checked_sub(2)?;
    let side = |by: f32| {
        let points = &points;
        (0..points.len()).map(move |i| {
            let (a, b) = (points[i.saturating_sub(1).min(last)], points[i.saturating_sub(1).min(last) + 1]);
            let (c, d) = (points[i.min(last)], points[i.min(last) + 1]);
            moved(points[i], normal(a, b), normal(c, d), by)
        })
    };
    let mut ring: Vec<_> = side(width / 2.0).collect();
    ring.extend(side(-width / 2.0).rev());
    Some(ring)
}

/// To the side of a line.
fn normal(p: (f32, f32), q: (f32, f32)) -> (f32, f32) {
    let long = distance(p, q).max(1e-6);
    ((q.1 - p.1) / long, (p.0 - q.0) / long)
}

/// A corner between two pieces that look this way, moved so far to their side.
fn moved(here: (f32, f32), a: (f32, f32), b: (f32, f32), by: f32) -> (f32, f32) {
    let (x, y) = (a.0 + b.0, a.1 + b.1);
    let far = by / ((x * x + y * y) / 2.0).max(0.25);
    (here.0 + x * far, here.1 + y * far)
}

/// The ring moved outwards by `by`, or inwards when that is negative, whichever way round it goes. Corners stay
/// pointed, up to a limit.
fn beside(ring: &[(f32, f32)], by: f32) -> Vec<(f32, f32)> {
    let n = ring.len();
    let area: f32 = (0..n).map(|i| (ring[i], ring[(i + 1) % n])).map(|(p, q)| p.0 * q.1 - q.0 * p.1).sum();
    let by = if area < 0.0 { -by } else { by };
    (0..n)
        .map(|i| {
            let (before, here, after) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            moved(here, normal(before, here), normal(here, after), by)
        })
        .collect()
}

enum Word {
    Letter(char),
    Number(f32),
}

/// The letters and numbers of a path. What is neither is left out; a number that is none becomes a letter nobody knows.
fn words(d: &str) -> impl Iterator<Item = Word> + '_ {
    let mut rest = d;
    std::iter::from_fn(move || {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        let first = rest.chars().next()?;
        if first.is_ascii_alphabetic() {
            rest = &rest[1..];
            return Some(Word::Letter(first));
        }
        let mut dots = 0;
        let end = rest
            .char_indices()
            .find(|&(i, c)| {
                dots += usize::from(c == '.');
                !(c.is_ascii_digit() || (c == '.' && dots == 1) || (i == 0 && (c == '-' || c == '+')))
            })
            .map_or(rest.len(), |(i, _)| i);
        let word = &rest[..end];
        rest = if end == 0 { "" } else { &rest[end..] };
        Some(word.parse().map_or(Word::Letter('?'), Word::Number))
    })
}

/// A picture that lies over what is there: colors already multiplied by how much of them covers, as Windows wants it.
#[derive(Debug)]
pub struct Picture<'a> {
    /// Where its first pixel lies, in the units of the shapes.
    pub left: i32,
    pub top: i32,
    pub width: i32,
    /// `0xAARRGGBB`, row by row from the top.
    pub pixels: &'a mut [u32],
}

/// An edge of a polygon, from its upper end to its lower one.
struct Edge {
    top: f32,
    bottom: f32,
    x: f32,
    lean: f32,
    way: f32,
}

impl Picture<'_> {
    /// Lays a shape in one color over what is there. `color` is `0xRRGGBB`.
    pub fn lay(&mut self, shape: &Shape, color: u32) {
        self.lay_in(shape, |_, _| color);
    }

    /// The same with a color for each pixel.
    pub fn lay_in(&mut self, shape: &Shape, color: impl Fn(i32, i32) -> u32) {
        if self.width <= 0 {
            return;
        }
        let (left, top, right, bottom) = shape.bounds();
        let mut edges: Vec<Edge> = shape.0.iter().flat_map(|ring| edges(ring)).collect();
        edges.sort_by(|a, b| a.top.total_cmp(&b.top));
        // Of each pixel of a row, by how much the covered part changes there from its left neighbor (one more at each
        // end).
        let width = (right - left) as usize;
        let mut change = vec![0.0f32; width + 2];
        let (mut next, mut crossing) = (0, Vec::new());
        for y in top..bottom {
            while edges.get(next).is_some_and(|e| e.top < (y + 1) as f32) {
                crossing.push(next);
                next += 1;
            }
            crossing.retain(|&i: &usize| edges[i].bottom > y as f32);
            let Ok(row) = usize::try_from(y - self.top) else { continue };
            let Some(line) = self.pixels.chunks_exact_mut(self.width as usize).nth(row) else { break };
            for &i in &crossing {
                edges[i].cross(&mut change, left as f32, y as f32);
            }
            let (mut covered, mut part) = (0.0f32, 0);
            for (x, by) in change[..width].iter().enumerate() {
                if *by != 0.0 {
                    covered += by;
                    part = (covered.abs().min(1.0) * 255.0 + 0.5) as u32;
                }
                if part > 0 {
                    let at = usize::try_from(left + x as i32 - self.left).ok();
                    if let Some(pixel) = at.and_then(|at| line.get_mut(at)) {
                        let color = color(left + x as i32, y);
                        *pixel = if part == 255 { 0xFF00_0000 | color } else { over(*pixel, color, part) };
                    }
                }
            }
            change.fill(0.0);
        }
    }
}

fn over(under: u32, color: u32, part: u32) -> u32 {
    let one = |shift: u32, above: u32| {
        let below = (under >> shift) & 255;
        ((above * part + below * (255 - part) + 127) / 255) << shift
    };
    one(24, 255) | one(16, (color >> 16) & 255) | one(8, (color >> 8) & 255) | one(0, color & 255)
}

fn edges(ring: &[(f32, f32)]) -> impl Iterator<Item = Edge> + '_ {
    (0..ring.len()).filter_map(|i| {
        let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
        let (way, p, q) = if p.1 < q.1 { (1.0, p, q) } else { (-1.0, q, p) };
        let high = q.1 - p.1;
        (high > f32::EPSILON).then(|| Edge { top: p.1, bottom: q.1, x: p.0, lean: (q.0 - p.0) / high, way })
    })
}

impl Edge {
    /// Adds, for the row at `y`, how much of each pixel lies to the right of it.
    fn cross(&self, change: &mut [f32], left: f32, y: f32) {
        let (start, end) = (y.max(self.top), (y + 1.0).min(self.bottom));
        let (a, b) = (self.x + self.lean * (start - self.top) - left, self.x + self.lean * (end - self.top) - left);
        let widest = (change.len() - 2) as f32;
        let (from, to) = (a.min(b).clamp(0.0, widest), a.max(b).clamp(0.0, widest));
        let by = self.way * (end - start);
        let (first, last) = (from.floor() as usize, to.ceil() as usize);
        if last <= first + 1 {
            let middle = 0.5 * (from + to) - first as f32;
            change[first] += by * (1.0 - middle);
            change[first + 1] += by * middle;
            return;
        }
        // It leans over several pixels: the part to its right grows from one to the next.
        let mut before = 0.0;
        for (i, change) in change.iter_mut().enumerate().take(last + 1).skip(first) {
            let (start, end) = ((i as f32).max(from).min(to), ((i + 1) as f32).min(to));
            let crossed = (start - from) + (end - start) * ((i + 1) as f32 - 0.5 * (start + end));
            let covered = if start < to { crossed / (to - from) } else { 1.0 };
            *change += by * (covered - before);
            before = covered;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covered(shape: &Shape, bounds: (i32, i32, i32, i32)) -> Vec<u32> {
        let (left, top, right, bottom) = bounds;
        let mut pixels = vec![0; ((right - left) * (bottom - top)) as usize];
        Picture { left, top, width: right - left, pixels: &mut pixels }.lay(shape, 0xFF_FFFF);
        pixels.iter().map(|p| p >> 24).collect()
    }

    #[test]
    fn a_line_is_as_wide_as_it_should_be_and_stays_open() {
        // Down and to the right, 2 wide: 10 long and 10 long, with a pointed corner.
        let line = Shape::line(&[(5.0, 0.0), (5.0, 10.0), (15.0, 10.0)], 2.0);
        assert_eq!(line.bounds(), (4, 0, 15, 11));
        assert!(line.holds(4.5, 5.0) && line.holds(10.0, 9.5) && !line.holds(9.0, 5.0), "nothing closes it");
        assert_eq!(Shape::line(&[(1.0, 1.0), (1.0, 1.0)], 2.0), Shape::default());
    }

    #[test]
    fn dashes_leave_gaps_all_around() {
        // Around a square of 20: 80 long, in dashes of 3 with gaps of 2.
        let dashes = Shape::rounded(0.0, 0.0, 20.0, 20.0, 0.0).dashes(1.0, (3.0, 2.0));
        assert_eq!(dashes.0.len(), 16);
        let along = |x: f32| dashes.holds(x, 0.1);
        assert!(along(1.0) && along(2.9) && !along(3.1) && !along(4.9) && along(5.1), "3 and 2");
        assert!(!dashes.holds(10.0, 10.0));
    }

    #[test]
    fn a_shape_holds_what_lies_inside() {
        let round = Shape::circle(10.0, 10.0, 5.0);
        assert!(round.holds(10.0, 10.0) && round.holds(13.0, 13.0));
        assert!(!round.holds(14.5, 14.5) && !round.holds(20.0, 10.0));
    }

    #[test]
    fn a_square_between_pixels_covers_their_exact_parts() {
        let square = Shape::path("M0.5 0.5 H2.5 V2.5 H0.5 Z").expect("a square");
        let parts = covered(&square, (0, 0, 3, 3));
        assert_eq!(parts, [64, 128, 64, 128, 255, 128, 64, 128, 64]);
    }

    #[test]
    fn it_is_the_same_whichever_way_round_it_goes() {
        let there = Shape::path("M1 1 L9 3 L5 9 Z").expect("a triangle");
        let back = Shape::path("M1 1 L5 9 L9 3 Z").expect("a triangle");
        assert_eq!(covered(&there, (0, 0, 10, 10)), covered(&back, (0, 0, 10, 10)));
        assert_eq!(covered(&there.outline(1.5), (0, 0, 10, 10)), covered(&back.outline(1.5), (0, 0, 10, 10)));
    }

    #[test]
    fn a_circle_covers_the_area_of_a_circle() {
        for radius in [3.0f32, 8.0, 40.3] {
            let sum: u32 = covered(&Shape::circle(50.2, 50.7, radius), (0, 0, 100, 100)).iter().sum();
            let area = std::f32::consts::PI * radius * radius;
            assert!(
                (sum as f32 / 255.0 - area).abs() < area * 0.01 + 0.2,
                "{radius}: {} for {area}",
                sum as f32 / 255.0
            );
        }
    }

    #[test]
    fn a_leaning_edge_covers_the_area_of_its_triangle() {
        let flat = Shape::path("M0.3 0.2 L19.6 3.1 L0.3 5.9 Z").expect("a triangle");
        let sum: u32 = covered(&flat, (0, 0, 20, 6)).iter().sum();
        assert!((sum as f32 / 255.0 - 0.5 * 19.3 * 5.7).abs() < 0.3, "{}", sum as f32 / 255.0);
    }

    #[test]
    fn an_outline_has_the_area_of_its_length() {
        let ring = Shape::circle(50.0, 50.0, 30.0).outline(1.2);
        let sum: u32 = covered(&ring, (0, 0, 100, 100)).iter().sum();
        let area = 2.0 * std::f32::consts::PI * 30.0 * 1.2;
        assert!((sum as f32 / 255.0 - area).abs() < area * 0.02, "{} for {area}", sum as f32 / 255.0);
    }

    #[test]
    fn a_letter_nobody_knows_is_told() {
        assert!(Shape::path("M0 0 A5 5 0 0 1 10 10 Z").is_none());
        assert!(Shape::path("M0 0 L1").is_none());
    }

    #[test]
    fn what_lies_outside_the_picture_is_left_out() {
        assert_eq!(covered(&Shape::rounded(-5.0, -5.0, 12.0, 12.0, 2.0), (0, 0, 2, 2)), [255; 4]);
    }
}
