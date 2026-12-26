//! Records the next key somebody presses, with what is held down. A key is its place on the keyboard, so nothing in
//! here depends on the layout. What Windows does unasked with some keys is taken out here.

use super::node::What;
use crate::model::keys::modifier;

/// Where Windows puts these, in one number: the scan code, and `0xE000` with it for an extended key.
const LEFT_CTRL: u16 = 0x1D;
const RIGHT_ALT: u16 = 0xE038;
const SHIFTS: [u16; 2] = [0x2A, 0x36];
/// Print Screen, and what it is called while `Alt` is held.
const PRINT_SCREEN: [u16; 2] = [0xE037, 0x54];

/// A key that goes down or comes up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stroke {
    pub place: u16,
    pub down: bool,
    /// It was down already, and Windows only repeats it.
    pub again: bool,
    /// When, as Windows counts it. What it adds itself comes in the same moment.
    pub time: u32,
}

/// What goes on while the keyboard is in the recorder.
#[derive(Debug, Default)]
pub struct Recorder {
    /// The places of the modifiers that are down.
    held: Vec<u16>,
    /// What the screen was told last of them.
    told: u8,
    /// The last key that went down and is no modifier.
    key: Option<u16>,
    last: Option<Stroke>,
}

impl Recorder {
    /// The keyboard comes here while these modifiers are down already.
    pub fn begin(mut held: Vec<u16>) -> Self {
        if held.contains(&RIGHT_ALT) {
            held.retain(|&place| place != LEFT_CTRL); // most likely the one that `AltGr` brings along
        }
        let told = bits(&held);
        Self { held, told, ..Self::default() }
    }

    /// What the screen has to hear of it, if anything.
    pub fn takes(&mut self, stroke: Stroke) -> Option<What> {
        let last = self.last.replace(stroke);
        // Whether Windows made the last one itself, together with this one.
        let with = |place: u16, down: bool| {
            last.is_some_and(|l| (l.place, l.down, l.again, l.time) == (place, down, false, stroke.time))
        };
        let place = stroke.place;
        if modifier(place).is_some() {
            if stroke.down && !stroke.again {
                if place == RIGHT_ALT && with(LEFT_CTRL, true) {
                    self.held.retain(|&held| held != LEFT_CTRL); // `AltGr` is told as `Ctrl` and `Alt`
                }
                self.held.push(place);
            } else if !stroke.down {
                self.held.retain(|&held| held != place);
            }
            return self.tells();
        }
        if !stroke.down {
            // Print Screen is only told when it comes up.
            let only_up = PRINT_SCREEN.contains(&place) && self.key != Some(place);
            self.key = None;
            return only_up.then(|| self.recorded(place, bits(&self.held)));
        }
        if stroke.again {
            return None;
        }
        self.key = Some(place);
        // With `Num Lock` on, Windows lets go of `Shift` for the moment in which a key of the number block is pressed.
        let hidden = SHIFTS.into_iter().filter(|&shift| (0x47..=0x53).contains(&place) && with(shift, false));
        let held = bits(&self.held) | bits(&hidden.collect::<Vec<_>>());
        Some(self.recorded(place, held))
    }

    fn recorded(&self, place: u16, held: u8) -> What {
        What::Recorded { place, held }
    }

    /// Nothing more will be heard of the keys that are down.
    pub fn gone(&mut self) -> Option<What> {
        self.held.clear();
        (self.key, self.last) = (None, None);
        self.tells()
    }

    fn tells(&mut self) -> Option<What> {
        let now = bits(&self.held);
        (std::mem::replace(&mut self.told, now) != now).then_some(What::Held(now))
    }
}

fn bits(places: &[u16]) -> u8 {
    places.iter().filter_map(|&place| modifier(place)).fold(0, |all, bit| all | bit)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: u8 = 0x01;
    const SHIFT: u8 = 0x02;
    const ALT: u8 = 0x04;
    const ALT_GR: u8 = 0x40;
    const E: u16 = 0x12;

    fn down(place: u16, time: u32) -> Stroke {
        Stroke { place, down: true, again: false, time }
    }

    fn up(place: u16, time: u32) -> Stroke {
        Stroke { down: false, ..down(place, time) }
    }

    /// The last thing it tells of each stroke.
    fn told(recorder: &mut Recorder, strokes: &[Stroke]) -> Vec<Option<What>> {
        strokes.iter().map(|&stroke| recorder.takes(stroke)).collect()
    }

    fn key(place: u16, held: u8) -> Option<What> {
        Some(What::Recorded { place, held })
    }

    #[test]
    fn a_shortcut_is_told_once_with_what_is_held() {
        let again = Stroke { again: true, ..down(E, 30) };
        let strokes = [down(0x1D, 1), down(0x2A, 2), down(E, 3), again, up(E, 40), up(0x2A, 41), up(0x1D, 42)];
        let held = |bits| Some(What::Held(bits));
        let wanted = [held(CTRL), held(CTRL | SHIFT), key(E, CTRL | SHIFT), None, None, held(CTRL), held(0)];
        assert_eq!(told(&mut Recorder::default(), &strokes), wanted);
    }

    #[test]
    fn alt_gr_is_no_ctrl_and_alt() {
        let mut recorder = Recorder::default();
        told(&mut recorder, &[down(LEFT_CTRL, 5), down(RIGHT_ALT, 5)]);
        // Both are repeated while they stay down.
        let again = |place| Stroke { again: true, ..down(place, 30) };
        assert_eq!(told(&mut recorder, &[again(LEFT_CTRL), again(RIGHT_ALT)]), [None, None]);
        assert_eq!(recorder.takes(down(E, 40)), key(E, ALT_GR));
        let ends = told(&mut recorder, &[up(E, 50), up(LEFT_CTRL, 60), up(RIGHT_ALT, 60)]);
        assert_eq!(ends, [None, None, Some(What::Held(0))]);
    }

    #[test]
    fn a_ctrl_that_was_really_pressed_stays() {
        let mut recorder = Recorder::default();
        told(&mut recorder, &[down(LEFT_CTRL, 5), down(RIGHT_ALT, 90)]);
        assert_eq!(recorder.takes(down(E, 100)), key(E, CTRL | ALT_GR));
        // The right one is not what `AltGr` brings.
        let mut recorder = Recorder::default();
        told(&mut recorder, &[down(0xE01D, 5), down(RIGHT_ALT, 5)]);
        assert_eq!(recorder.takes(down(E, 100)), key(E, CTRL | ALT_GR));
        assert_eq!(Recorder::begin(vec![LEFT_CTRL, RIGHT_ALT]).takes(down(E, 1)), key(E, ALT_GR));
    }

    #[test]
    fn print_screen_comes_with_its_end() {
        let mut recorder = Recorder::default();
        assert_eq!(recorder.takes(up(0xE037, 9)), key(0xE037, 0));
        told(&mut recorder, &[down(0x38, 10)]);
        assert_eq!(recorder.takes(up(0x54, 11)), key(0x54, ALT));
        // Where it is told as any other key, it counts once.
        assert_eq!(told(&mut recorder, &[down(0x54, 12), up(0x54, 13)]), [key(0x54, ALT), None]);
    }

    #[test]
    fn shift_counts_in_the_number_block_too() {
        // Shift goes down, and Windows takes it away around "Num 4".
        let mut recorder = Recorder::default();
        told(&mut recorder, &[down(0x2A, 1), up(0x2A, 20)]);
        assert_eq!(recorder.takes(down(0x4B, 20)), key(0x4B, SHIFT));
        told(&mut recorder, &[up(0x4B, 50), down(0x2A, 50)]);
        assert_eq!(recorder.takes(down(E, 60)), key(E, SHIFT));
        // Let go of really, it does not count.
        told(&mut recorder, &[up(E, 65), up(0x2A, 70)]);
        assert_eq!(recorder.takes(down(0x4B, 80)), key(0x4B, 0));
    }

    #[test]
    fn what_was_pressed_before_is_no_input() {
        let mut recorder = Recorder::begin(vec![0x2A]);
        assert_eq!(told(&mut recorder, &[up(0x1C, 1), Stroke { again: true, ..down(0x1C, 2) }]), [None, None]);
        assert_eq!(recorder.takes(down(E, 3)), key(E, SHIFT));
        assert_eq!(recorder.takes(up(0x2A, 4)), Some(What::Held(0)));
    }

    #[test]
    fn one_of_two_that_are_the_same_may_go() {
        let mut recorder = Recorder::default();
        told(&mut recorder, &[down(LEFT_CTRL, 1), down(0xE01D, 2)]);
        assert_eq!(recorder.takes(up(LEFT_CTRL, 3)), None);
        assert_eq!(recorder.takes(down(E, 4)), key(E, CTRL));
        assert_eq!(recorder.gone(), Some(What::Held(0)));
        assert_eq!(recorder.gone(), None);
    }
}
