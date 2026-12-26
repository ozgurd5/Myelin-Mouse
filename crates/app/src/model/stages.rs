//! The sensitivity stages: the changes a person makes to them, and what changed between two of them. A stage is counted
//! from 1, as the mouse counts.

use myelin_core::value::{Dpi, Stages};

/// The number typed for a DPI, with or without separators, brought to the nearest end when it is outside. `None` when
/// it is not a whole number.
pub fn typed_dpi(text: &str, min: u16, max: u16) -> Option<u16> {
    let digits: String =
        text.chars().filter(|c| !c.is_whitespace() && !matches!(c, '.' | ',' | '\'' | '\u{2019}')).collect();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Too many digits for a number are more than the mouse takes.
    let typed = digits.parse::<u32>().unwrap_or(u32::MAX);
    Some(typed.clamp(u32::from(min), u32::from(max)) as u16)
}

/// Whether a stage holds different values for sideways and up-down.
pub fn differ(stages: &Stages) -> bool {
    stages.stages.iter().any(|dpi| dpi.x != dpi.y)
}

/// The value of a stage, if there is one with this number.
pub fn dpi_of(stages: &Stages, stage: u8) -> Option<Dpi> {
    stages.stages.get(usize::from(stage).checked_sub(1)?).copied()
}

pub fn with_value(mut stages: Stages, stage: u8, dpi: Dpi) -> Stages {
    if let Some(held) = usize::from(stage).checked_sub(1).and_then(|at| stages.stages.get_mut(at)) {
        *held = dpi;
    }
    stages
}

/// A new last stage, a copy of the one before it. The active one stays active.
pub fn with_added(mut stages: Stages) -> Stages {
    stages.stages.extend(stages.stages.last().copied());
    stages
}

/// Without this stage. Removing the active one makes the one before it active; the first stays first.
pub fn without(mut stages: Stages, stage: u8) -> Stages {
    if dpi_of(&stages, stage).is_some() && stages.stages.len() > 1 {
        stages.stages.remove(usize::from(stage) - 1);
        if stage <= stages.active {
            stages.active = (stages.active - 1).max(1);
        }
    }
    stages
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// Every stage with one value for both directions.
pub fn with_one_axis(mut stages: Stages, keep: Axis) -> Stages {
    for dpi in &mut stages.stages {
        let one = if keep == Axis::Horizontal { dpi.x } else { dpi.y };
        *dpi = Dpi { x: one, y: one };
    }
    stages
}

/// What a person did to the stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    Value(u8, Dpi),
    Active(u8, Dpi),
    Added(u8, Dpi),
    Removed(u8),
    /// More than one thing.
    Many,
}

/// The one thing that changed from `before` to `after`. Where nothing did, the active stage was chosen again, because
/// the mouse was at a DPI that is not its own.
pub fn changed(before: &Stages, after: &Stages) -> Changed {
    let (b, a) = (&before.stages, &after.stages);
    let number = |at: usize| at as u8 + 1;
    if a.len() == b.len() + 1 && a.starts_with(b) {
        return a.last().map_or(Changed::Many, |&dpi| Changed::Added(number(b.len()), dpi));
    }
    if a.len() + 1 == b.len() {
        let gone = a.iter().zip(b).position(|(now, then)| now != then).unwrap_or(a.len());
        return if a[gone..] == b[gone + 1..] { Changed::Removed(number(gone)) } else { Changed::Many };
    }
    if a.len() != b.len() {
        return Changed::Many;
    }
    let mut others = (0..a.len()).filter(|&at| a[at] != b[at]);
    match (others.next(), others.next()) {
        (Some(at), None) if before.active == after.active => Changed::Value(number(at), a[at]),
        (None, _) => after.active_dpi().map_or(Changed::Many, |dpi| Changed::Active(after.active, dpi)),
        _ => Changed::Many,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stages(values: &[u16], active: u8) -> Stages {
        Stages { stages: values.iter().map(|&v| both(v)).collect(), active }
    }

    fn both(v: u16) -> Dpi {
        Dpi { x: v, y: v }
    }

    fn five() -> Stages {
        stages(&[400, 800, 1600, 3200, 6400], 3)
    }

    #[test]
    fn a_dpi_is_taken_as_people_write_it_and_kept_in_range() {
        let typed = |text| typed_dpi(text, 100, 18000);
        for (text, dpi) in [("1610", 1610), (" 1.600 ", 1600), ("1,600", 1600), ("1\u{2019}600", 1600)] {
            assert_eq!(typed(text), Some(dpi), "{text}");
        }
        assert_eq!((typed("50"), typed("99999"), typed("99999999999999")), (Some(100), Some(18000), Some(18000)));
        for text in ["", " ", "abc", "16.5k", "-400", "+400"] {
            assert_eq!(typed(text), None, "{text}");
        }
    }

    #[test]
    fn removing_the_active_stage_makes_the_one_before_it_active() {
        assert_eq!(without(five(), 3), stages(&[400, 800, 3200, 6400], 2));
        assert_eq!(without(five(), 1), stages(&[800, 1600, 3200, 6400], 2), "the same one stays active");
        assert_eq!(without(five(), 5), stages(&[400, 800, 1600, 3200], 3));
        assert_eq!(without(stages(&[400, 800], 1), 1), stages(&[800], 1), "the first stays first");
        assert_eq!(without(stages(&[400], 1), 1), stages(&[400], 1), "one stays");
        assert_eq!(without(five(), 6), five());
    }

    #[test]
    fn a_new_stage_copies_the_last_and_one_axis_can_be_kept() {
        assert_eq!(with_added(stages(&[400, 800], 1)), stages(&[400, 800, 800], 1));
        let xy = Stages { stages: vec![Dpi { x: 400, y: 800 }], active: 1 };
        assert!(differ(&xy) && !differ(&five()));
        assert_eq!(with_one_axis(xy.clone(), Axis::Horizontal), stages(&[400], 1));
        assert_eq!(with_one_axis(xy, Axis::Vertical), stages(&[800], 1));
    }

    #[test]
    fn the_one_thing_that_changed_is_named() {
        let four = without(five(), 5);
        for (before, after, what) in [
            (five(), with_value(five(), 3, both(1800)), Changed::Value(3, both(1800))),
            (five(), Stages { active: 1, ..five() }, Changed::Active(1, both(400))),
            (four.clone(), with_added(four.clone()), Changed::Added(5, both(3200))),
            (five(), without(five(), 2), Changed::Removed(2)),
            (five(), four, Changed::Removed(5)),
            (five(), without(five(), 3), Changed::Removed(3)),
            (five(), five(), Changed::Active(3, both(1600))),
            (five(), with_value(Stages { active: 1, ..five() }, 1, both(500)), Changed::Many),
            (five(), with_value(with_value(five(), 1, both(500)), 2, both(900)), Changed::Many),
            (five(), stages(&[400, 900, 3200, 6400], 3), Changed::Many),
            (five(), stages(&[400], 1), Changed::Many),
            (stages(&[400], 1), five(), Changed::Many),
            (stages(&[400, 800], 1), stages(&[500, 800, 800], 1), Changed::Many),
        ] {
            assert_eq!(changed(&before, &after), what, "{before:?} to {after:?}");
        }
    }
}
