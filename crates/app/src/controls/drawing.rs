//! The drawing of a mouse, from its file in `devices/`: only `path` and `rect`, moved by the `translate` of the group
//! around them.

use std::rc::Rc;

use crate::frame::curves::Shape;

#[derive(Debug, PartialEq)]
pub struct Drawing {
    pub width: f32,
    pub height: f32,
    pub parts: Vec<Part>,
}

#[derive(Debug)]
pub struct Part {
    /// The control of the mouse, or `body`.
    pub id: String,
    pub shape: Shape,
    /// Where its label belongs, for a control of the mouse.
    pub spot: Option<Spot>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// Where the line from the label ends.
    pub anchor: (f32, f32),
    /// The upper edge of the label, and whether it stands at the right.
    pub top: f32,
    pub right: bool,
}

impl PartialEq for Part {
    /// By name: a drawing is read once and never changes.
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Drawing {
    /// `None` when something in it is not understood.
    pub fn read(svg: &str) -> Option<Rc<Self>> {
        let (mut parts, mut size, mut moved) = (Vec::new(), None, (0.0, 0.0));
        for (name, attributes) in tags(svg) {
            let number = |of: &str| attribute(attributes, of)?.trim().parse::<f32>().ok();
            let shape = match name {
                "svg" => {
                    let numbers: Vec<f32> =
                        attribute(attributes, "viewBox")?.split_whitespace().filter_map(|n| n.parse().ok()).collect();
                    size = Some((*numbers.get(2)?, *numbers.get(3)?));
                    continue;
                }
                "g" => {
                    if let Some(how) = attribute(attributes, "transform") {
                        let inside = how.trim().strip_prefix("translate(")?.strip_suffix(')')?;
                        let mut by = inside.split([' ', ',']).filter(|n| !n.is_empty()).map(str::parse::<f32>);
                        moved = (by.next()?.ok()?, by.next().map_or(Some(0.0), Result::ok)?);
                    }
                    continue;
                }
                "path" => Shape::path(attribute(attributes, "d")?)?,
                "rect" => {
                    let round = number("rx").unwrap_or(0.0);
                    Shape::rounded(number("x")?, number("y")?, number("width")?, number("height")?, round)
                }
                _ => return None,
            };
            let id = attribute(attributes, "id").unwrap_or_default().to_owned();
            let spot = number("data-anchor-x").zip(number("data-anchor-y")).zip(number("data-label-y"));
            let right = attribute(attributes, "data-side") == Some("right");
            let spot = spot.map(|(anchor, top)| Spot { anchor, top, right });
            parts.push(Part { id, shape: shape.placed(moved.0, moved.1, 1.0), spot });
        }
        let (width, height) = size?;
        Some(Rc::new(Self { width, height, parts }))
    }

    /// Its shapes inside the drawing's own size, `scale` times as large, with the corner at `x`, `y`.
    pub fn shapes(&self, x: f32, y: f32, scale: f32) -> impl Iterator<Item = Shape> + '_ {
        self.parts.iter().map(move |part| part.shape.clone().placed(x / scale, y / scale, scale))
    }

    /// left, top, right, bottom of what is really drawn, in the drawing's own units.
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        self.parts.iter().map(|part| part.shape.bounds()).fold((f32::MAX, f32::MAX, 0.0, 0.0), |all, b| {
            (all.0.min(b.0 as f32), all.1.min(b.1 as f32), all.2.max(b.2 as f32), all.3.max(b.3 as f32))
        })
    }
}

/// Name and attributes of every tag that opens; comments and closing tags are left out.
fn tags(svg: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = svg;
    std::iter::from_fn(move || loop {
        rest = &rest[rest.find('<')? + 1..];
        if let Some(comment) = rest.strip_prefix("!--") {
            rest = &comment[comment.find("-->")?..];
            continue;
        }
        let end = rest.find('>')?;
        let tag = rest[..end].trim_end_matches('/');
        rest = &rest[end..];
        if tag.starts_with(['/', '?', '!']) {
            continue;
        }
        return Some(tag.split_at(tag.find(char::is_whitespace).unwrap_or(tag.len())));
    })
}

fn attribute<'a>(attributes: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = attributes;
    loop {
        let (key, after) = rest.split_once("=\"")?;
        let (value, next) = after.split_once('"')?;
        if key.trim() == name {
            return Some(value);
        }
        rest = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drawing_in_devices_is_understood() {
        for mouse in myelin_core::mouse::embedded().expect("the mouse files") {
            let name = &mouse.header.drawing;
            let svg = myelin_core::mouse::drawing(name).unwrap_or_else(|| panic!("no {name} in devices/"));
            let drawing = Drawing::read(svg).unwrap_or_else(|| {
                panic!("{name} is not understood: docs/ADD_YOUR_MOUSE.md says what the app can draw")
            });
            let (left, top, right, bottom) = drawing.bounds();
            assert!(
                left >= 0.0 && top >= 0.0 && right <= drawing.width && bottom <= drawing.height,
                "{name}: it does not fit into its viewBox"
            );
            assert!(
                drawing.parts.iter().any(|part| part.id == "body"),
                "{name}: no shape has id=\"body\", the outline"
            );
            for Part { id, spot, .. } in &drawing.parts {
                assert!(!id.is_empty(), "{name}: a shape has no id");
                assert!(
                    spot.is_some() || id == "body",
                    "{name}: {id} does not say where its label goes (data-anchor-x ...)"
                );
            }
        }
    }

    #[test]
    fn a_group_moves_its_parts() {
        let svg = r#"<svg viewBox="0 0 20 10"><!-- <path/> --><g transform="translate(-5 2)" fill="x">
            <rect id="a"
                  x="6" y="1" width="4" height="3"
                  data-anchor-x="2" data-anchor-y="4" data-label-y="1" data-side="right"/></g></svg>"#;
        let drawing = Drawing::read(svg).expect("a drawing");
        assert_eq!((drawing.width, drawing.height), (20.0, 10.0));
        assert_eq!(drawing.parts[0].id, "a");
        assert_eq!(drawing.bounds(), (1.0, 3.0, 5.0, 6.0));
        let spot = Spot { anchor: (2.0, 4.0), top: 1.0, right: true };
        assert_eq!(drawing.parts[0].spot, Some(spot), "in the units of the whole drawing");
    }

    #[test]
    fn what_is_not_known_is_told() {
        assert!(Drawing::read(r#"<svg viewBox="0 0 1 1"><circle r="1"/></svg>"#).is_none());
    }
}
