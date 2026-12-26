//! The time of a confirmation. It goes by itself, and a line at its lower edge shows how much time is left. While the
//! pointer or the keyboard is on it, both stand still.

use super::*;
use crate::controls::sizes::TIME_LINE;

/// How long a confirmation stands.
const TIME: Duration = Duration::from_secs(3);
/// Between two pictures of its line, in milliseconds.
const STEP: u32 = 15;

/// The confirmation that is shown, and how much of its time is left.
pub(super) struct Shown {
    pub id: u16,
    /// It stands at the left, as something that is in use would be under it at the right.
    pub aside: bool,
    left: Duration,
    since: Option<Instant>,
    /// Whether its line may move.
    moves: bool,
}

impl Shown {
    pub fn new(id: u16, aside: bool) -> Self {
        Self { id, aside, left: TIME, since: None, moves: moves() }
    }

    fn left_now(&self) -> Duration {
        self.left.saturating_sub(self.since.map_or(Duration::ZERO, |since| since.elapsed()))
    }
}

impl State {
    /// Lets the time run, or stops it. It runs only while nobody is on it.
    pub(super) fn time_note(&mut self) {
        let Some(main) = &self.main else { return };
        let window = main.window;
        let shown = self.model.notices().iter().find(|n| n.kind == Kind::Done).map(|n| n.id);
        let mut shown = match (shown, self.shown.take()) {
            (Some(id), Some(shown)) if shown.id == id => shown,
            (Some(id), _) => Shown::new(id, false),
            (None, before) => {
                if before.is_some() {
                    win::stop_timer(window, NOTE_TIMER);
                    win::stop_timer(window, STEP_TIMER);
                }
                return;
            }
        };
        let under_pointer = self.pointer.is_some_and(|(which, x, y)| {
            let place = main.top.node(Id(bar::NOTE, shown.id)).map(|n| n.place);
            which == Which::Main && place.is_some_and(|place| holds(&place, x, y))
        });
        let held = under_pointer || (self.by_keyboard && bar::is_note(self.focus.1)) || stays();
        if held {
            shown.left = shown.left_now();
            shown.since = None;
            // Of the one before it too, whose time may still run.
            win::stop_timer(window, NOTE_TIMER);
            win::stop_timer(window, STEP_TIMER);
        } else if shown.since.is_none() {
            shown.since = Some(Instant::now());
            win::timer(window, NOTE_TIMER, shown.left.as_millis().max(1) as u32);
            if shown.moves {
                win::timer(window, STEP_TIMER, STEP);
            }
        }
        self.shown = Some(shown);
        self.draw_time();
    }

    /// The line is as long as what is left of the time.
    pub(super) fn draw_time(&mut self) {
        let left = self.time_left();
        let (Some(main), Some(shown)) = (&mut self.main, &self.shown) else { return };
        let left = left.filter(|_| shown.moves);
        if main.top.time == left {
            return;
        }
        main.top.time = left;
        if let Some(note) = main.top.node(Id(bar::NOTE, shown.id)) {
            win::redraw(main.window, Some(RECT { top: note.place.bottom - main.kit.px(TIME_LINE + 1), ..note.place }));
        }
    }

    /// How much of the time of the confirmation is left: 1 at its beginning, 0 at its end.
    pub fn time_left(&self) -> Option<f32> {
        self.shown.as_ref().map(|shown| shown.left_now().as_secs_f32() / TIME.as_secs_f32())
    }
}

/// Whether confirmations wait until they are closed: a test on a busy computer would come too late.
#[cfg(feature = "recorded")]
fn stays() -> bool {
    super::super::pretend::Messages::now() == super::super::pretend::Messages::Stay
}

#[cfg(not(feature = "recorded"))]
const fn stays() -> bool {
    false
}

/// Whether things in windows may move, as whoever uses this computer has told Windows.
#[cfg(feature = "recorded")]
fn moves() -> bool {
    super::super::pretend::Messages::now() != super::super::pretend::Messages::Still
}

#[cfg(not(feature = "recorded"))]
use win::moves;
