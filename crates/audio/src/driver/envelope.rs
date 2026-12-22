use super::tables::{FINE_ATTACK, SILENCE_DB, SQUARE_DB};

const FRACTION_BITS: u32 = 7;
const START: i32 = SILENCE_DB << FRACTION_BITS;
const LAST_COARSE_ATTACK: u8 = 108;
const HIGHEST: u8 = 127;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Envelope {
    stage: Stage,
    level: i32,
    attack: u8,
    decay: u16,
    sustain: u8,
    release: u16,
}

pub fn attack_factor(attack: u8) -> u8 {
    if attack <= LAST_COARSE_ATTACK {
        return u8::MAX - attack;
    }
    FINE_ATTACK[usize::from(HIGHEST - attack.min(HIGHEST))]
}

pub fn slope(rate: u8) -> u16 {
    match rate {
        0..50 => u16::from(rate) * 2 + 1,
        126 => 15_360,
        127 => u16::MAX,
        _ => (7_680 / (126 - i32::from(rate))) as u16,
    }
}

impl Envelope {
    pub const fn new() -> Self {
        Self {
            stage: Stage::Attack,
            level: START,
            attack: 0,
            decay: u16::MAX,
            sustain: HIGHEST,
            release: u16::MAX,
        }
    }

    pub const fn stage(&self) -> Stage {
        self.stage
    }

    pub fn set_attack(&mut self, attack: u8) {
        self.attack = attack_factor(attack);
    }

    pub fn set_decay(&mut self, decay: u8) {
        self.decay = slope(decay);
    }

    pub const fn set_sustain(&mut self, sustain: u8) {
        self.sustain = sustain & HIGHEST;
    }

    pub fn set_release(&mut self, release: u8) {
        self.release = slope(release);
    }

    pub const fn release(&mut self) {
        self.stage = Stage::Release;
    }

    pub fn advance(&mut self) -> i32 {
        match self.stage {
            Stage::Attack => {
                self.level = -((-self.level * i32::from(self.attack)) >> 8);
                if self.level == 0 {
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                let floor = i32::from(SQUARE_DB[usize::from(self.sustain)]) << FRACTION_BITS;
                self.level -= i32::from(self.decay);
                if self.level <= floor {
                    self.level = floor;
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => {}
            Stage::Release => self.level -= i32::from(self.release),
        }
        self.level >> FRACTION_BITS
    }
}
