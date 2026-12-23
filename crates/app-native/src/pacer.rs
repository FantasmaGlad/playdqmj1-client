use std::time::{Duration, Instant};

use playdqmj1_engine::{Cadence, FrameLimit};

const RETRY: Duration = Duration::from_millis(50);
const HIDDEN_CHECK: Duration = Duration::from_millis(250);
const SIGNAL_LIFE: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Draw,
    AskRedraw,
    Due(Instant),
    WaitUntil(Instant),
    Sleep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visibility {
    pub minimized: bool,
    pub unpaced: bool,
    pub limit: FrameLimit,
    pub refresh: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pacer {
    start: Instant,
    cadence: Cadence,
    occluded: bool,
    signal: Option<Instant>,
    skipped: Option<Instant>,
}

impl Pacer {
    pub fn new(start: Instant) -> Self {
        Self {
            start,
            cadence: Cadence::default(),
            occluded: false,
            signal: None,
            skipped: None,
        }
    }

    pub const fn set_occluded(&mut self, occluded: bool) {
        self.occluded = occluded;
    }

    pub fn redraw_signaled(&mut self, now: Instant, unpaced: bool) -> bool {
        let scheduled = unpaced && self.is_on_screen(now);
        self.signal = Some(now);
        !scheduled
    }

    fn is_on_screen(&self, now: Instant) -> bool {
        self.signal
            .is_some_and(|signal| now.duration_since(signal) < SIGNAL_LIFE)
    }

    pub fn started(&mut self, now: Instant) {
        self.cadence.drawn(now.duration_since(self.start));
    }

    pub fn drawn(&mut self, presented: bool, now: Instant) {
        self.skipped = (!presented).then_some(now);
    }

    pub fn next(&mut self, now: Instant, visibility: Visibility) -> Next {
        if self.occluded {
            return Next::Sleep;
        }
        if visibility.minimized {
            return Next::WaitUntil(now + HIDDEN_CHECK);
        }
        if let Some(skipped) = self.skipped {
            let retry = skipped + RETRY;
            return if now < retry {
                Next::WaitUntil(retry)
            } else {
                Next::Draw
            };
        }
        let free = visibility.unpaced && self.is_on_screen(now);
        let lead = if free {
            Duration::ZERO
        } else {
            visibility.refresh / 2
        };
        let elapsed = now.duration_since(self.start);
        if let Some(due) = self.cadence.wait(visibility.limit, elapsed, lead) {
            return Next::Due(self.start + due);
        }
        if free { Next::Draw } else { Next::AskRedraw }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOWN: Visibility = Visibility {
        minimized: false,
        unpaced: false,
        limit: FrameLimit::Unlimited,
        refresh: Duration::from_millis(10),
    };
    const UNPACED: Visibility = Visibility {
        unpaced: true,
        ..SHOWN
    };

    fn limited(visibility: Visibility, id: &str) -> Visibility {
        Visibility {
            limit: FrameLimit::from_id(id).unwrap_or_default(),
            ..visibility
        }
    }

    #[test]
    fn a_hidden_window_never_draws() {
        let now = Instant::now();
        let mut pacer = Pacer::new(now);
        assert!(pacer.redraw_signaled(now, false));
        pacer.drawn(true, now);
        assert_eq!(pacer.next(now, SHOWN), Next::AskRedraw);
        let minimized = Visibility {
            minimized: true,
            ..UNPACED
        };
        let check = Next::WaitUntil(now + HIDDEN_CHECK);
        assert_eq!(pacer.next(now, minimized), check);
        pacer.set_occluded(true);
        assert_eq!(pacer.next(now, minimized), Next::Sleep);
        assert_eq!(pacer.next(now, SHOWN), Next::Sleep);
        pacer.set_occluded(false);
        assert_eq!(pacer.next(now, SHOWN), Next::AskRedraw);
    }

    #[test]
    fn a_skipped_frame_waits_before_the_next_try() {
        let now = Instant::now();
        let mut pacer = Pacer::new(now);
        pacer.drawn(false, now);
        assert_eq!(pacer.next(now, SHOWN), Next::WaitUntil(now + RETRY));
        assert_eq!(pacer.next(now + RETRY, SHOWN), Next::Draw);
        pacer.drawn(true, now + RETRY);
        assert_eq!(pacer.next(now + RETRY, SHOWN), Next::AskRedraw);
    }

    #[test]
    fn an_unpaced_window_draws_freely_only_while_the_compositor_answers() {
        let now = Instant::now();
        let mut pacer = Pacer::new(now);
        assert_eq!(pacer.next(now, UNPACED), Next::AskRedraw);
        assert!(pacer.redraw_signaled(now, true));
        assert_eq!(pacer.next(now, UNPACED), Next::Draw);
        assert!(!pacer.redraw_signaled(now, true));
        assert_eq!(pacer.next(now + SIGNAL_LIFE, UNPACED), Next::AskRedraw);
        assert!(pacer.redraw_signaled(now + SIGNAL_LIFE, true));
    }

    #[test]
    fn a_free_window_draws_when_its_limit_says_and_never_before() {
        let now = Instant::now();
        let mut pacer = Pacer::new(now);
        pacer.redraw_signaled(now, true);
        let limited = limited(UNPACED, "500");
        assert_eq!(pacer.next(now, limited), Next::Draw);
        pacer.started(now);
        pacer.drawn(true, now);
        let due = now + Duration::from_millis(2);
        assert_eq!(pacer.next(now, limited), Next::Due(due));
        assert_eq!(pacer.next(due, limited), Next::Draw);
    }

    #[test]
    fn a_window_drawn_while_it_is_resized_goes_on_after_one_period() {
        let start = Instant::now();
        let mut pacer = Pacer::new(start);
        let limited = limited(SHOWN, "50");
        assert_eq!(pacer.next(start, limited), Next::AskRedraw);
        let mut now = start;
        for _ in 0..300 {
            now += Duration::from_millis(7);
            assert!(pacer.redraw_signaled(now, false));
            pacer.started(now);
            pacer.drawn(true, now);
        }
        let due = now + Duration::from_millis(20);
        assert_eq!(pacer.next(now, limited), Next::Due(due));
        assert_eq!(pacer.next(due, limited), Next::AskRedraw);
    }

    #[test]
    fn a_paced_window_asks_for_the_refresh_nearest_to_its_limit() {
        let now = Instant::now();
        let mut pacer = Pacer::new(now);
        let limited = limited(SHOWN, "50");
        assert_eq!(pacer.next(now, limited), Next::AskRedraw);
        pacer.started(now);
        pacer.drawn(true, now);
        let half_a_refresh_early = now + Duration::from_millis(15);
        assert_eq!(pacer.next(now, limited), Next::Due(half_a_refresh_early));
        assert_eq!(pacer.next(half_a_refresh_early, limited), Next::AskRedraw);
    }
}
