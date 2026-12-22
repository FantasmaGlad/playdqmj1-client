use std::time::{Duration, Instant};

const RETRY: Duration = Duration::from_millis(50);
const HIDDEN_CHECK: Duration = Duration::from_millis(250);
const SIGNAL_LIFE: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Draw,
    AskRedraw,
    WaitUntil(Instant),
    Sleep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visibility {
    pub minimized: bool,
    pub unpaced: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pacer {
    occluded: bool,
    signal: Option<Instant>,
    skipped: Option<Instant>,
}

impl Pacer {
    pub const fn set_occluded(&mut self, occluded: bool) {
        self.occluded = occluded;
    }

    pub const fn redraw_signaled(&mut self, now: Instant) {
        self.signal = Some(now);
    }

    pub fn drawn(&mut self, presented: bool, now: Instant) {
        self.skipped = (!presented).then_some(now);
    }

    pub fn next(&self, now: Instant, visibility: Visibility) -> Next {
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
        let on_screen = self
            .signal
            .is_some_and(|signal| now.duration_since(signal) < SIGNAL_LIFE);
        if visibility.unpaced && on_screen {
            Next::Draw
        } else {
            Next::AskRedraw
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOWN: Visibility = Visibility {
        minimized: false,
        unpaced: false,
    };

    #[test]
    fn a_hidden_window_never_draws() {
        let now = Instant::now();
        let mut pacer = Pacer::default();
        pacer.redraw_signaled(now);
        pacer.drawn(true, now);
        assert_eq!(pacer.next(now, SHOWN), Next::AskRedraw);
        let minimized = Visibility {
            minimized: true,
            unpaced: true,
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
        let mut pacer = Pacer::default();
        pacer.drawn(false, now);
        assert_eq!(pacer.next(now, SHOWN), Next::WaitUntil(now + RETRY));
        assert_eq!(pacer.next(now + RETRY, SHOWN), Next::Draw);
        pacer.drawn(true, now + RETRY);
        assert_eq!(pacer.next(now + RETRY, SHOWN), Next::AskRedraw);
    }

    #[test]
    fn an_unpaced_window_draws_freely_only_while_the_compositor_answers() {
        let now = Instant::now();
        let unpaced = Visibility {
            minimized: false,
            unpaced: true,
        };
        let mut pacer = Pacer::default();
        assert_eq!(pacer.next(now, unpaced), Next::AskRedraw);
        pacer.redraw_signaled(now);
        assert_eq!(pacer.next(now, unpaced), Next::Draw);
        assert_eq!(pacer.next(now + SIGNAL_LIFE, unpaced), Next::AskRedraw);
    }
}
