use super::tables::{PITCH, PITCH_PER_OCTAVE};

const SHORTEST_PERIOD: u64 = 16;
const LONGEST_PERIOD: u64 = 65_535;
const LARGEST_SHIFT: u32 = 30;

pub fn period(base: u16, pitch: i32) -> u16 {
    let octave = (-pitch).div_euclid(PITCH_PER_OCTAVE);
    let step = (-pitch).rem_euclid(PITCH_PER_OCTAVE);
    let ratio = 0x1_0000 + u64::from(PITCH[step as usize]);
    let product = u64::from(base) * ratio;
    let shift = (octave - 16).unsigned_abs();
    let period = if octave > 16 {
        product << shift.min(LARGEST_SHIFT)
    } else {
        product.checked_shr(shift).unwrap_or(0)
    };
    period.clamp(SHORTEST_PERIOD, LONGEST_PERIOD) as u16
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sweep {
    pub pitch: i16,
    pub length: i32,
    pub elapsed: i32,
    pub by_step: bool,
}

impl Sweep {
    pub const fn step(&mut self) {
        if self.by_step && self.elapsed < self.length {
            self.elapsed += 1;
        }
    }

    pub fn advance(&mut self) -> i32 {
        if self.pitch == 0 || self.elapsed >= self.length {
            return 0;
        }
        let left = i64::from(self.length - self.elapsed);
        if !self.by_step {
            self.elapsed += 1;
        }
        (i64::from(self.pitch) * left / i64::from(self.length)) as i32
    }
}
