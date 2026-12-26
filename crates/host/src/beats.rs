//! What the worker does without being asked, and when. [`Schedule`] is told the time instead of looking at a clock, so
//! its rules can be tried over hours in no time.

use std::time::{Duration, Instant};

/// How often the worker does what nobody asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beats {
    /// While a mouse is there but does not answer or cannot be opened, or while Synapse runs: how often to look again,
    /// with the window open and with only the tray. Each look takes the process list for Synapse first, and a mouse
    /// sleeps most of the day.
    pub look_again: Duration,
    pub look_again_tray: Duration,
    /// After news of a device, or after a mouse stopped answering, the mouse is looked for again this long at
    /// the window's pace: a device is announced before it can be opened, and then nothing more is told of it.
    pub look_after_news: Duration,
    /// Synapse is looked for this often with the window open, and with only the tray. Taking the process list costs
    /// processor time, too much for the tray at the window's pace; nothing is sent to the mouse without a look right
    /// before it in any case.
    pub synapse: Duration,
    pub synapse_tray: Duration,
    /// The battery, the stages and the current DPI are read this often with the window open, and with only the tray.
    pub battery: Duration,
    pub battery_tray: Duration,
    /// Right after the mouse wakes or comes onto a connection it reports its battery as full (255) for a few seconds,
    /// until it has measured it (PROTOCOL.md). Within this time of a connection a full battery is read again instead of
    /// told, `battery_again` later.
    pub battery_settles: Duration,
    pub battery_again: Duration,
    /// News of a device while a mouse is connected makes the worker read from it, to notice that it is gone: at most
    /// this often, as news comes in bursts and mostly of other devices.
    pub news_apart: Duration,
}

impl Beats {
    #[must_use]
    pub const fn usual() -> Self {
        Self {
            look_again: Duration::from_secs(2),
            look_again_tray: Duration::from_secs(10),
            look_after_news: Duration::from_secs(10),
            synapse: Duration::from_secs(5),
            synapse_tray: Duration::from_secs(60),
            battery: Duration::from_secs(60),
            battery_tray: Duration::from_secs(300),
            battery_settles: Duration::from_secs(10),
            battery_again: Duration::from_secs(1),
            news_apart: Duration::from_secs(2),
        }
    }
}

/// What is to be done now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    /// Look for the mouse.
    Look,
    /// Look for Synapse.
    Synapse,
    /// Read what changes without Myelin Mouse.
    Moves,
    /// Nothing for this long; without a time, nothing until somebody asks.
    Wait(Option<Duration>),
}

/// What a look for the mouse without success found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// Windows knows of no mouse: it will tell when one comes.
    Absent,
    /// Asleep, not to be opened, or Synapse in the way: Windows tells nothing when that ends.
    Unreachable,
}

#[derive(Debug)]
enum State {
    /// No mouse. `next` is the next look, `until` how long an absent mouse is looked for again.
    Looking {
        next: Option<Instant>,
        until: Instant,
    },
    Connected {
        synapse: Instant,
        moves: Instant,
    },
}

#[derive(Debug)]
pub struct Schedule {
    beats: Beats,
    state: State,
    /// When what moves was last read.
    read: Instant,
}

impl Schedule {
    /// The first look is due at once.
    pub const fn new(beats: Beats, now: Instant) -> Self {
        Self { beats, state: State::Looking { next: Some(now), until: now }, read: now }
    }

    /// The pace of Synapse and of the battery, by whether the window is open.
    const fn paces(&self, window_open: bool) -> (Duration, Duration) {
        if window_open {
            (self.beats.synapse, self.beats.battery)
        } else {
            (self.beats.synapse_tray, self.beats.battery_tray)
        }
    }

    /// What is due now. What it names counts as done; a look is answered with [`missed`](Self::missed) or
    /// [`connected`](Self::connected).
    pub fn due(&mut self, now: Instant, window_open: bool) -> Due {
        let (synapse_every, moves_every) = self.paces(window_open);
        match &mut self.state {
            State::Looking { next, .. } => {
                if window_open {
                    *next = next.map(|at| at.min(now + self.beats.look_again));
                }
                match *next {
                    Some(at) if at <= now => {
                        *next = None;
                        Due::Look
                    }
                    next => Due::Wait(next.map(|at| at - now)),
                }
            }
            State::Connected { synapse, moves } => {
                // A window opened since the last time brings the next one forward to its own pace.
                *synapse = (*synapse).min(now + synapse_every);
                *moves = (*moves).min(now + moves_every);
                if *synapse <= now {
                    *synapse = now + synapse_every;
                    Due::Synapse
                } else if *moves <= now {
                    *moves = now + moves_every;
                    self.read = now;
                    Due::Moves
                } else {
                    Due::Wait(Some((*synapse).min(*moves) - now))
                }
            }
        }
    }

    /// A look found no mouse that can be used.
    pub fn missed(&mut self, now: Instant, missing: Missing, window_open: bool) {
        let until = match self.state {
            State::Looking { until, .. } => until,
            State::Connected { .. } => now,
        };
        let again = if now < until || (missing == Missing::Unreachable && window_open) {
            Some(self.beats.look_again)
        } else if missing == Missing::Unreachable {
            Some(self.beats.look_again_tray)
        } else {
            None
        };
        self.state = State::Looking { next: again.map(|again| now + again), until };
    }

    /// A look found the mouse, and everything was read from it.
    pub fn connected(&mut self, now: Instant, window_open: bool) {
        let (synapse, moves) = self.paces(window_open);
        self.state = State::Connected { synapse: now + synapse, moves: now + moves };
        self.read = now;
    }

    /// The mouse stopped answering, or was let go: it is looked for at once.
    pub fn disconnected(&mut self, now: Instant) {
        self.state = State::Looking { next: Some(now), until: now + self.beats.look_after_news };
    }

    /// Somebody asked for something while there is no mouse: it is looked for at once.
    pub fn look_at_once(&mut self, now: Instant) {
        if let State::Looking { next, .. } = &mut self.state {
            *next = Some(now);
        }
    }

    /// Windows told that some device came or went.
    pub fn news(&mut self, now: Instant) {
        match &mut self.state {
            State::Looking { next, until } => {
                // Within the time after earlier news the next look is near already.
                if next.is_none() {
                    *next = Some(now);
                }
                *until = now + self.beats.look_after_news;
            }
            // Put off when something was read a moment ago, never dropped: that reading may have been too early to miss
            // a mouse taken out.
            State::Connected { moves, .. } => *moves = (*moves).min((self.read + self.beats.news_apart).max(now)),
        }
    }

    /// The battery told nothing yet: what moves is read again shortly.
    pub fn read_again(&mut self, now: Instant) {
        if let State::Connected { moves, .. } = &mut self.state {
            *moves = (*moves).min(now + self.beats.battery_again);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEATS: Beats = Beats::usual();

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    /// Lets `span` pass and returns what was done, each with the second it was done at. `answer` says how a look ends.
    fn pass(
        schedule: &mut Schedule,
        start: Instant,
        span: Duration,
        window_open: bool,
        answer: Option<Missing>,
    ) -> Vec<(u64, Due)> {
        let (mut now, mut done) = (start, Vec::new());
        loop {
            match schedule.due(now, window_open) {
                Due::Wait(wait) => match wait.map(|wait| now + wait).filter(|next| *next < start + span) {
                    Some(next) => now = next,
                    None => return done,
                },
                due => {
                    done.push(((now - start).as_secs(), due));
                    if due == Due::Look {
                        match answer {
                            Some(missing) => schedule.missed(now, missing, window_open),
                            None => schedule.connected(now, window_open),
                        }
                    }
                }
            }
            assert!(done.len() < 10_000, "it never waits");
        }
    }

    fn count(done: &[(u64, Due)], what: Due) -> usize {
        done.iter().filter(|(_, due)| *due == what).count()
    }

    fn connected(window_open: bool) -> (Schedule, Instant) {
        let now = Instant::now();
        let mut schedule = Schedule::new(BEATS, now);
        assert_eq!(schedule.due(now, window_open), Due::Look);
        schedule.connected(now, window_open);
        (schedule, now)
    }

    #[test]
    fn synapse_and_the_battery_are_looked_at_less_often_with_only_the_tray() {
        for (window_open, synapse, moves) in [(true, 12, 1), (false, 1, 0)] {
            let (mut schedule, now) = connected(window_open);
            let minute = pass(&mut schedule, now, secs(61), window_open, None);
            assert_eq!((count(&minute, Due::Synapse), count(&minute, Due::Moves)), (synapse, moves), "{minute:?}");
        }
        let (mut schedule, now) = connected(false);
        let hour = pass(&mut schedule, now, secs(3601), false, None);
        assert_eq!((count(&hour, Due::Synapse), count(&hour, Due::Moves)), (60, 12));
    }

    #[test]
    fn a_window_that_opens_brings_both_forward_to_its_own_pace() {
        let (mut schedule, now) = connected(false);
        let done = pass(&mut schedule, now, secs(61), true, None);
        assert_eq!((count(&done, Due::Synapse), count(&done, Due::Moves)), (12, 1));
    }

    #[test]
    fn a_mouse_that_is_there_but_not_reached_is_looked_for_less_often_with_only_the_tray() {
        for (window_open, looks) in [(true, 30), (false, 6)] {
            let now = Instant::now();
            let mut schedule = Schedule::new(BEATS, now);
            let done = pass(&mut schedule, now, secs(60), window_open, Some(Missing::Unreachable));
            assert_eq!(count(&done, Due::Look), looks);
        }
    }

    #[test]
    fn a_window_that_opens_brings_the_next_look_forward() {
        let now = Instant::now();
        let mut schedule = Schedule::new(BEATS, now);
        pass(&mut schedule, now, secs(1), false, Some(Missing::Unreachable));
        assert_eq!(schedule.due(now + secs(1), false), Due::Wait(Some(secs(9))));
        assert_eq!(schedule.due(now + secs(1), true), Due::Wait(Some(secs(2))));
    }

    #[test]
    fn after_news_the_tray_looks_as_often_as_the_window() {
        let now = Instant::now();
        let mut schedule = Schedule::new(BEATS, now);
        pass(&mut schedule, now, secs(1), false, Some(Missing::Absent));
        schedule.news(now + secs(1));
        let done = pass(&mut schedule, now + secs(1), secs(31), false, Some(Missing::Unreachable));
        assert_eq!(done.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [0, 2, 4, 6, 8, 10, 20, 30]);
    }

    #[test]
    fn a_mouse_that_is_not_there_is_looked_for_again_only_after_news() {
        let now = Instant::now();
        let mut schedule = Schedule::new(BEATS, now);
        let done = pass(&mut schedule, now, secs(3600), true, Some(Missing::Absent));
        assert_eq!(done, [(0, Due::Look)], "one look at the start, then none for an hour");

        let later = now + secs(3600);
        schedule.news(later);
        let done = pass(&mut schedule, later, secs(3600), true, Some(Missing::Absent));
        assert_eq!(done.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [0, 2, 4, 6, 8, 10], "and then it waits again");
    }

    #[test]
    fn more_news_while_looking_makes_it_look_longer_not_more_often() {
        let now = Instant::now();
        let mut schedule = Schedule::new(BEATS, now);
        pass(&mut schedule, now, secs(1), true, Some(Missing::Absent));
        schedule.news(now + secs(1));
        pass(&mut schedule, now + secs(1), secs(5), true, Some(Missing::Absent));
        schedule.news(now + secs(6));
        let done = pass(&mut schedule, now + secs(6), secs(60), true, Some(Missing::Absent));
        assert_eq!(done.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [1, 3, 5, 7, 9, 11]);
    }

    #[test]
    fn a_question_while_there_is_no_mouse_looks_once() {
        let now = Instant::now();
        let mut schedule = Schedule::new(BEATS, now);
        pass(&mut schedule, now, secs(1), true, Some(Missing::Absent));
        schedule.look_at_once(now + secs(30));
        let done = pass(&mut schedule, now + secs(30), secs(60), true, Some(Missing::Absent));
        assert_eq!(done, [(0, Due::Look)]);
    }

    #[test]
    fn news_with_a_mouse_reads_from_it_at_most_once_in_two_seconds_and_is_never_dropped() {
        let (mut schedule, now) = connected(true);
        let news = now + secs(20);
        schedule.due(news, true); // Synapse
        schedule.news(news);
        assert_eq!(schedule.due(news, true), Due::Moves, "at once: nothing was read for a while");
        // A second one half a second later, perhaps the receiver taken out right after another device came.
        let second = news + Duration::from_millis(500);
        schedule.news(second);
        assert_eq!(schedule.due(second, true), Due::Wait(Some(Duration::from_millis(1500))), "put off");
        assert_eq!(schedule.due(news + secs(2), true), Due::Moves, "not dropped");
    }

    #[test]
    fn a_lost_mouse_is_looked_for_at_once_and_for_a_while_even_when_it_is_gone() {
        let (mut schedule, now) = connected(true);
        schedule.disconnected(now + secs(3));
        let done = pass(&mut schedule, now + secs(3), secs(600), true, Some(Missing::Absent));
        assert_eq!(done.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [0, 2, 4, 6, 8, 10]);
    }

    #[test]
    fn a_battery_not_measured_yet_is_read_again_a_second_later() {
        let (mut schedule, now) = connected(false);
        schedule.read_again(now);
        assert_eq!(schedule.due(now, false), Due::Wait(Some(secs(1))));
        assert_eq!(schedule.due(now + secs(1), false), Due::Moves);
    }
}
