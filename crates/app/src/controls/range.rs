//! The numbers of a slider: what can be chosen, where it lies on the line, and what each key makes of it.

use std::fmt;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP,
};

/// How a number is written for a person.
#[derive(Clone, Copy)]
pub struct Say(pub fn(f64) -> String);

impl fmt::Debug for Say {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Say")
    }
}

impl PartialEq for Say {
    /// It belongs to the control and does not change with what the control shows.
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// A number between two ends.
#[derive(Debug, Clone, PartialEq)]
pub struct Range {
    pub low: f64,
    pub high: f64,
    pub step: f64,
    pub at: f64,
    /// Four times as much is as far away everywhere, as for the sensitivity: 100 to 400 like 4500 to 18000.
    pub growing: bool,
    pub say: Say,
}

impl Range {
    pub fn even((low, high): (f64, f64), step: f64, at: f64, say: fn(f64) -> String) -> Self {
        Self { low, high, step, at, growing: false, say: Say(say) }
    }

    pub fn growing((low, high): (f64, f64), step: f64, at: f64, say: fn(f64) -> String) -> Self {
        Self { growing: true, ..Self::even((low, high), step, at, say) }
    }

    /// The nearest number that can be chosen.
    pub fn nearest(&self, to: f64) -> f64 {
        let steps = ((to - self.low) / self.step).round();
        (self.low + steps * self.step).clamp(self.low, self.high)
    }

    /// How far along the line it is, from 0 to 1.
    pub fn part(&self, at: f64) -> f64 {
        let at = at.clamp(self.low, self.high);
        if self.high <= self.low {
            0.0
        } else if self.growing {
            (at / self.low).ln() / (self.high / self.low).ln()
        } else {
            (at - self.low) / (self.high - self.low)
        }
    }

    /// The number that can be chosen nearest to a place on the line.
    pub fn at_part(&self, part: f64) -> f64 {
        let part = part.clamp(0.0, 1.0);
        self.nearest(if self.growing {
            self.low * (self.high / self.low).powf(part)
        } else {
            self.low + part * (self.high - self.low)
        })
    }

    /// What a key makes of `from`: an arrow the next step, also from a number between two steps, a page key a tenth
    /// (of the number, or of the line) and one step at least. `None` for a key that moves nothing.
    pub fn keyed(&self, key: VIRTUAL_KEY, from: f64) -> Option<f64> {
        let steps = (from - self.low) / self.step;
        let up = self.low + ((steps + 1e-9).floor() + 1.0) * self.step;
        let down = self.low + ((steps - 1e-9).ceil() - 1.0) * self.step;
        let tenth = (self.high - self.low) / 10.0;
        let to = match key {
            VK_RIGHT | VK_UP => up,
            VK_LEFT | VK_DOWN => down,
            VK_PRIOR => (from + self.step).max(if self.growing { from * 1.1 } else { from + tenth }),
            VK_NEXT => (from - self.step).min(if self.growing { from / 1.1 } else { from - tenth }),
            VK_HOME => self.low,
            VK_END => self.high,
            _ => return None,
        };
        Some(self.nearest(to))
    }

    /// How much a page key changes now.
    pub fn large(&self) -> f64 {
        self.keyed(VK_PRIOR, self.at).map_or(self.step, |to| (to - self.at).max(self.step))
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_TAB;

    use super::*;

    fn dpi(at: f64) -> Range {
        Range::growing((100.0, 18000.0), 50.0, at, |n| n.to_string())
    }

    #[test]
    fn it_gives_only_what_can_be_chosen() {
        let r = dpi(800.0);
        assert_eq!(r.nearest(824.0), 800.0);
        assert_eq!(r.nearest(826.0), 850.0);
        assert_eq!(r.nearest(-5.0), 100.0);
        assert_eq!(r.nearest(99999.0), 18000.0);
    }

    #[test]
    fn four_times_as_much_is_as_far_away_everywhere() {
        let r = dpi(800.0);
        assert_eq!((r.part(100.0), r.part(18000.0)), (0.0, 1.0));
        assert!((r.part(400.0) - (r.part(18000.0) - r.part(4500.0))).abs() < 1e-9);
        let even = Range::even((0.0, 100.0), 1.0, 30.0, |n| n.to_string());
        assert_eq!((even.part(25.0), even.at_part(0.254)), (0.25, 25.0));
    }

    #[test]
    fn every_place_gives_a_step_and_every_stage_is_found_again() {
        let r = dpi(800.0);
        // On a line as short as the smallest window has.
        for place in 0..=300 {
            assert_eq!((r.at_part(f64::from(place) / 300.0) - 100.0) % 50.0, 0.0);
        }
        for stage in [100.0, 400.0, 800.0, 1600.0, 3200.0, 6400.0, 18000.0] {
            assert_eq!(r.at_part(r.part(stage)), stage);
        }
    }

    #[test]
    fn keys_move_it_by_steps_and_stop_at_the_ends() {
        let r = dpi(1600.0);
        for (key, from, to) in [
            (VK_RIGHT, 1600.0, 1650.0),
            (VK_LEFT, 1600.0, 1550.0),
            (VK_UP, 1610.0, 1650.0),
            (VK_DOWN, 1610.0, 1600.0),
            (VK_LEFT, 100.0, 100.0),
            (VK_RIGHT, 18000.0, 18000.0),
            (VK_HOME, 1600.0, 100.0),
            (VK_END, 1600.0, 18000.0),
            (VK_PRIOR, 1600.0, 1750.0),
            (VK_PRIOR, 100.0, 150.0),
            (VK_NEXT, 100.0, 100.0),
        ] {
            assert_eq!(r.keyed(key, from), Some(to), "{key:?} from {from}");
        }
        assert_eq!(r.keyed(VK_TAB, 1600.0), None);
        let brightness = Range::even((0.0, 100.0), 1.0, 33.0, |n| n.to_string());
        assert_eq!((brightness.keyed(VK_PRIOR, 33.0), brightness.large()), (Some(43.0), 10.0));
        // Steps that no number of the computer hits exactly.
        let minutes = Range::even((1.0, 15.0), 0.1, 4.8, |n| n.to_string());
        let up = minutes.keyed(VK_RIGHT, minutes.nearest(4.8)).unwrap_or_default();
        assert!((up - 4.9).abs() < 1e-6, "{up}");
    }
}
