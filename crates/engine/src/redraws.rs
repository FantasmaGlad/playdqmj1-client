use core::time::Duration;

use crate::cadence::{Cadence, FrameLimit};
use crate::diagnostics::Reading;
use crate::screen_rate::ScreenRate;

#[derive(Debug, Default)]
pub struct Redraws {
    cadence: Cadence,
    clock: Duration,
    held_ms: f32,
    screen_rate: ScreenRate,
}

impl Redraws {
    pub fn due_after(
        &mut self,
        dt_ms: f32,
        limit: FrameLimit,
        work_ms: Option<f32>,
    ) -> Option<f32> {
        let callback = Duration::try_from_secs_f32(dt_ms / 1_000.0).unwrap_or_default();
        self.screen_rate.follow(dt_ms, work_ms);
        self.clock += callback;
        self.held_ms += dt_ms;
        let early = self.cadence.wait(limit, self.clock, callback / 2);
        if early.is_some() {
            return None;
        }
        self.cadence.drawn(self.clock);
        Some(core::mem::take(&mut self.held_ms))
    }

    pub fn screen_hz(&self) -> Reading {
        self.screen_rate.hertz()
    }

    pub fn forget_screen(&mut self) {
        self.screen_rate.forget();
    }
}
