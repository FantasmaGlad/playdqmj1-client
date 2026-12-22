use super::tables::SINE;

const PHASE_STEP_SHIFT: u16 = 6;
const PHASE_MASK: u16 = 0x7FFF;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modulation {
    pub target: u8,
    pub speed: u8,
    pub depth: u8,
    pub range: u8,
    pub delay: u16,
}

impl Modulation {
    pub const fn new() -> Self {
        Self {
            target: 0,
            speed: 16,
            depth: 0,
            range: 1,
            delay: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Offsets {
    pub pitch: i32,
    pub decibels: i32,
    pub pan: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Oscillator {
    waited: u16,
    phase: u16,
}

impl Oscillator {
    pub const fn new() -> Self {
        Self {
            waited: 0,
            phase: 0,
        }
    }

    pub fn advance(&mut self, modulation: Modulation) -> Offsets {
        if self.waited < modulation.delay {
            self.waited += 1;
            return Offsets::default();
        }
        let sine = i32::from(SINE[usize::from(self.phase >> 8)]);
        let step = u16::from(modulation.speed) << PHASE_STEP_SHIFT;
        self.phase = (self.phase + step) & PHASE_MASK;
        let wave = sine * i32::from(modulation.depth) * i32::from(modulation.range);
        match modulation.target {
            0 => Offsets {
                pitch: (wave * 64) >> 14,
                ..Offsets::default()
            },
            1 => Offsets {
                decibels: (wave * 60) >> 14,
                ..Offsets::default()
            },
            2 => Offsets {
                pan: (wave * 64) >> 14,
                ..Offsets::default()
            },
            _ => Offsets::default(),
        }
    }
}
