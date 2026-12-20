#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PsgOsc {
    phase: f32,
    duty: u8,
}

impl PsgOsc {
    pub fn new(duty: u8) -> Self {
        Self {
            phase: 0.0,
            duty: duty & 7,
        }
    }

    pub fn next_sample(&mut self, freq_hz: f32, sample_rate: f32) -> f32 {
        let threshold = f32::from(self.duty + 1) / 8.0;
        let out = if self.phase < threshold { 0.5 } else { -0.5 };
        self.phase = (self.phase + (freq_hz / sample_rate.max(1.0))) % 1.0;
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoiseLfsr {
    state: u16,
}

impl NoiseLfsr {
    pub fn new() -> Self {
        Self { state: 0x7FFF }
    }

    pub fn next_sample(&mut self) -> f32 {
        let carry = (self.state & 1) != 0;
        self.state >>= 1;
        if carry {
            self.state ^= 0x6000;
            0.5
        } else {
            -0.5
        }
    }
}

impl Default for NoiseLfsr {
    fn default() -> Self {
        Self::new()
    }
}
