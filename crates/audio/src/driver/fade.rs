use super::tables::LINEAR_DB;

pub const LOUDEST: u8 = 127;
const FRACTION_BITS: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fade {
    start: i32,
    target: i32,
    elapsed: u16,
    frames: u16,
}

impl Fade {
    pub const fn opening() -> Self {
        Self {
            start: 0,
            target: (LOUDEST as i32) << FRACTION_BITS,
            elapsed: 0,
            frames: 1,
        }
    }

    pub fn turn_to(&mut self, volume: u8, frames: u16) {
        *self = Self {
            start: self.level(),
            target: i32::from(volume.min(LOUDEST)) << FRACTION_BITS,
            elapsed: 0,
            frames,
        };
    }

    pub const fn advance(&mut self) {
        if !self.is_over() {
            self.elapsed += 1;
        }
    }

    pub const fn is_over(&self) -> bool {
        self.elapsed >= self.frames
    }

    fn level(&self) -> i32 {
        if self.is_over() {
            return self.target;
        }
        let distance = self.target - self.start;
        self.start + distance * i32::from(self.elapsed) / i32::from(self.frames)
    }

    pub fn decibels(&self) -> i32 {
        i32::from(LINEAR_DB[(self.level() >> FRACTION_BITS) as usize])
    }
}
