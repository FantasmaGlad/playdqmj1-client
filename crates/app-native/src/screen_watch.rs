use std::time::{Duration, Instant};

use playdqmj1_engine::{Display, PlatformReport};

use crate::app::{CPU_SCOPE, TARGET};

const LIFE: Duration = Duration::from_secs(1);
const USUAL: Duration = Duration::from_nanos(16_666_667);

#[derive(Debug, Default)]
pub struct ScreenWatch {
    asked: Option<Instant>,
    refresh_mhz: Option<u32>,
}

impl ScreenWatch {
    pub const fn forget(&mut self) {
        self.asked = None;
    }

    pub const fn refresh_mhz(&self) -> Option<u32> {
        self.refresh_mhz
    }

    pub fn follow(
        &mut self,
        now: Instant,
        display: &mut Display,
        read: impl FnOnce() -> Option<u32>,
    ) -> Duration {
        let is_known = |asked: Instant| now.duration_since(asked) < LIFE;
        if !self.asked.is_some_and(is_known) {
            self.asked = Some(now);
            self.refresh_mhz = read();
        }
        let report = PlatformReport {
            refresh_mhz: self.refresh_mhz,
            ..PlatformReport::new(TARGET, CPU_SCOPE)
        };
        let refresh_hz = report.refresh_hz();
        display.set_refresh_hz(refresh_hz);
        refresh_hz.map_or(USUAL, |hz| Duration::from_secs_f32(1.0 / hz))
    }
}
