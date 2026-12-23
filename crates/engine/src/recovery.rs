const MAX_ATTEMPTS: u32 = 12;
const FIRST_DELAY_MS: f32 = 50.0;
const MAX_DELAY_MS: f32 = 5_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Recovery {
    attempts: u32,
    delay_ms: f32,
    limit: u32,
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
        }
    }

    pub fn fail(&mut self) {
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
