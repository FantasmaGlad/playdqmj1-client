const FIRST_DELAY_MS: f32 = 2_000.0;
const LONGEST_DELAY_MS: f32 = FIRST_DELAY_MS * 256.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Patience {
    rested_ms: f32,
    delay_ms: f32,
    has_risen: bool,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            rested_ms: 0.0,
            delay_ms: FIRST_DELAY_MS,
            has_risen: false,
        }
    }
}

impl Patience {
    pub fn rests(&mut self, elapsed_ms: f32) -> bool {
        self.rested_ms += elapsed_ms;
        self.rested_ms >= self.delay_ms
    }

    pub const fn restart(&mut self) {
        self.rested_ms = 0.0;
    }

    pub const fn rise(&mut self) {
        self.has_risen = true;
        self.rested_ms = 0.0;
    }

    pub const fn fall(&mut self) {
        if core::mem::replace(&mut self.has_risen, false) {
            self.delay_ms = (self.delay_ms * 2.0).min(LONGEST_DELAY_MS);
        }
        self.rested_ms = 0.0;
    }
}
