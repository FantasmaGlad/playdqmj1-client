const MAX_ATTEMPTS: u32 = 12;
const FIRST_DELAY_MS: f32 = 50.0;
const MAX_DELAY_MS: f32 = 5_000.0;
const STEADY_MS: f32 = 5_000.0;
pub(crate) const LONGEST_STEP_MS: f32 = 1_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Recovery {
    attempts: u32,
    delay_ms: f32,
    limit: u32,
    steady_ms: Option<f32>,
}

impl Default for Recovery {
    fn default() -> Self {
        Self::limited(MAX_ATTEMPTS)
    }
}

impl Recovery {
    pub const fn limited(limit: u32) -> Self {
        Self {
            attempts: 0,
            delay_ms: 0.0,
            limit,
            steady_ms: None,
        }
    }

    pub fn show(&mut self) {
        self.steady_ms.get_or_insert(0.0);
    }

    pub fn last(&mut self, elapsed_ms: f32) {
        let Some(steady_ms) = self.steady_ms.as_mut() else {
            return;
        };
        *steady_ms += elapsed_ms.clamp(0.0, LONGEST_STEP_MS);
        if *steady_ms >= STEADY_MS {
            self.reset();
        }
    }

    pub fn fail(&mut self) {
        self.steady_ms = None;
        self.attempts = self.attempts.saturating_add(1);
        self.delay_ms = match self.attempts {
            0 | 1 => 0.0,
            n => (FIRST_DELAY_MS * 2f32.powi(n.min(MAX_ATTEMPTS).cast_signed() - 2))
                .min(MAX_DELAY_MS),
        };
    }

    pub fn due(&mut self, elapsed_ms: f32) -> bool {
        if self.is_exhausted() {
            return false;
        }
        self.delay_ms -= elapsed_ms.max(0.0);
        self.delay_ms <= 0.0
    }

    pub const fn is_exhausted(&self) -> bool {
        self.attempts > self.limit
    }

    pub fn retry_now(&mut self) {
        self.attempts = self.attempts.min(self.limit);
        self.delay_ms = 0.0;
    }

    pub const fn reset(&mut self) {
        *self = Self::limited(self.limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_seconds_after_the_first_image_forget_the_failures() {
        for (steps, shows, is_forgotten) in [(9, true, false), (10, true, true), (20, false, false)]
        {
            let mut recovery = Recovery::limited(1);
            recovery.fail();
            if shows {
                recovery.show();
            }
            for _ in 0..steps {
                recovery.last(500.0);
            }
            recovery.fail();
            assert_eq!(recovery.is_exhausted(), !is_forgotten, "{steps} {shows}");
        }
    }

    #[test]
    fn the_time_before_a_failure_and_a_long_pause_do_not_count() {
        let mut recovery = Recovery::limited(2);
        for _ in 0..3 {
            assert!(!recovery.is_exhausted());
            recovery.show();
            for _ in 0..3 {
                recovery.last(3_600_000.0);
            }
            recovery.fail();
        }
        assert!(recovery.is_exhausted());
    }
}
