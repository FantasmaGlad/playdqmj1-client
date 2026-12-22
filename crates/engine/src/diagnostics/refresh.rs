const DRIFT: f32 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MissedRefreshes {
    late: f32,
}

impl MissedRefreshes {
    pub fn follow(&mut self, frame_ms: f32, refresh_hz: f32) -> u64 {
        let refreshes = frame_ms * refresh_hz / 1_000.0;
        let settled = self.late - self.late.clamp(-DRIFT, DRIFT);
        let late = (settled + refreshes - 1.0).max(-0.5);
        let missed = late.round().max(0.0);
        self.late = late - missed;
        missed as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::Metric;
    use crate::session::{PAUSE_MS, Session};

    #[test]
    fn as_many_refreshes_are_missed_as_the_frames_last_too_long() {
        for (frame_ms, refresh_hz, frames, expected) in [
            (1_000.0 / 60.0, 60.0, 6_000, 0),
            (1_000.0 / 59.94, 60.0, 6_000, 0),
            (1_000.0 / 75.0, 60.0, 6_000, 0),
            (20.0, 60.0, 600, 120),
            (10.0, 144.0, 1_000, 440),
            (1_000.0 / 30.0, 60.0, 300, 300),
            (100.0, 60.0, 60, 300),
        ] {
            let mut refreshes = MissedRefreshes::default();
            let missed: u64 = (0..frames)
                .map(|_| refreshes.follow(frame_ms, refresh_hz))
                .sum();
            let error = missed.abs_diff(expected);
            assert!(error <= expected / 100, "{frame_ms} ms: {missed}");
        }
    }

    #[test]
    fn a_frame_of_two_refreshes_always_misses_one() {
        for before in [0.1, 8.0, 12.0, 16.0, 17.0, 20.0, 24.0] {
            let mut refreshes = MissedRefreshes::default();
            for _ in 0..50 {
                refreshes.follow(before, 60.0);
                let mut late = refreshes;
                assert!(late.follow(1_000.0 / 30.0, 60.0) > 0, "after {before} ms");
            }
        }
    }

    #[test]
    fn a_pause_forgets_how_late_the_frames_before_it_were() {
        let mut session = Session::new(0);
        session.readings.refresh_hz = Ok(60.0);
        for (frame_ms, missed) in [
            (16.0, 0.0),
            (24.0, 0.0),
            (PAUSE_MS, 0.0),
            (20.0, 0.0),
            (24.0, 1.0),
            (20.0, 1.0),
        ] {
            session.advance(frame_ms, 1.0);
            let history = &session.history;
            let total = history.columns(Metric::MissedRefreshes, 1, &mut Vec::new());
            assert_eq!(total.sum, missed, "{frame_ms} ms");
        }
    }

    #[test]
    fn a_late_frame_that_the_next_one_catches_up_misses_nothing() {
        let mut refreshes = MissedRefreshes::default();
        for _ in 0..1_000 {
            for frame_ms in [9.5, 23.8] {
                assert_eq!(refreshes.follow(frame_ms, 60.0), 0);
            }
        }
    }
}
