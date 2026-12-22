use core::ops::Range;

use crate::driver::{Channel, Format};
use crate::prepared::TAIL;
use crate::sounds::Sounds;

pub const ONE_SAMPLE: i64 = 1 << 32;
pub const GUARD: i64 = (TAIL as u64).cast_signed() / 2;
pub const FULL_SCALE: i16 = 0x7FFF;
const STEPS_PER_SQUARE: i64 = 8;
const GENERATOR_SPAN: i64 = (STEPS_PER_SQUARE << 17) * ONE_SAMPLE;
const FIRST_NOISE_CHANNEL: usize = 14;
const NOISE_START: u16 = 0x7FFF;
const NOISE_TAPS: u16 = 0x6000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaveSpan {
    pub slot: u8,
    pub start: usize,
    pub len: i64,
    pub repeat: i64,
    pub bits: u8,
}

impl WaveSpan {
    pub fn bits_entered(&self, from: i64, to: i64) -> u64 {
        let last = if self.repeat == 0 {
            self.len - 1
        } else {
            i64::MAX
        };
        let entered = to.clamp(-1, last) - from.clamp(-1, last);
        entered.unsigned_abs() * u64::from(self.bits)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Silent,
    Wave(WaveSpan),
    Square { low_steps: i64 },
    Noise { register: u16 },
}

impl Shape {
    fn of_wave(channel: &Channel, sounds: &Sounds) -> Self {
        let Some(at) = channel.wave() else {
            return Self::Silent;
        };
        let Some(wave) = sounds.wave(at) else {
            return Self::Silent;
        };
        let samples = |count: usize| (count as u64).cast_signed();
        let len = samples(wave.len());
        let repeat = if wave.loops {
            len - samples(wave.loop_start())
        } else {
            0
        };
        Self::Wave(WaveSpan {
            slot: at.slot,
            start: wave.start as usize,
            len,
            repeat,
            bits: wave.format.source_bits(),
        })
    }

    fn of_generator(index: usize, duty: u8) -> Self {
        if index >= FIRST_NOISE_CHANNEL {
            return Self::Noise {
                register: NOISE_START,
            };
        }
        let low_steps = match 7 - i64::from(duty) {
            0 => STEPS_PER_SQUARE,
            low_steps => low_steps,
        };
        Self::Square { low_steps }
    }

    pub const fn enter(&mut self, step: i64) -> i16 {
        if step < 0 {
            return 0;
        }
        let low = match self {
            Self::Square { low_steps } => step % STEPS_PER_SQUARE < *low_steps,
            Self::Noise { register } => {
                let low = *register & 1 != 0;
                *register >>= 1;
                if low {
                    *register ^= NOISE_TAPS;
                }
                low
            }
            Self::Silent | Self::Wave(_) => return 0,
        };
        if low { -FULL_SCALE } else { FULL_SCALE }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Playhead {
    pub starts: u32,
    pub shape: Shape,
    pub position: i64,
    pub level: i16,
}

impl Playhead {
    pub const fn silent() -> Self {
        Self {
            starts: 0,
            shape: Shape::Silent,
            position: 0,
            level: 0,
        }
    }

    pub fn launch(index: usize, channel: &Channel, sounds: &Sounds) -> Self {
        let (shape, delay) = match channel.format() {
            Format::Generator => (Shape::of_generator(index, channel.duty()), 1),
            Format::Adpcm => (Shape::of_wave(channel, sounds), 11),
            Format::Pcm8 | Format::Pcm16 => (Shape::of_wave(channel, sounds), 3),
        };
        Self {
            starts: channel.starts(),
            shape,
            position: -delay * ONE_SAMPLE,
            level: 0,
        }
    }

    pub const fn is_sounding(&self) -> bool {
        !matches!(self.shape, Shape::Silent)
    }

    pub const fn slot(&self) -> Option<u8> {
        match self.shape {
            Shape::Wave(span) => Some(span.slot),
            _ => None,
        }
    }

    pub const fn step(&self) -> i64 {
        self.position >> 32
    }

    pub const fn advance(&mut self, distance: i64) -> Range<i64> {
        let repeats = matches!(self.shape, Shape::Square { .. } | Shape::Noise { .. });
        if repeats && self.position >= GENERATOR_SPAN {
            self.position -= GENERATOR_SPAN;
        }
        let first = self.step() + 1;
        self.position += distance;
        first..self.step() + 1
    }

    pub fn wrap(&mut self, span: &WaveSpan) {
        let end = (span.len + GUARD) * ONE_SAMPLE;
        if self.position < end {
            return;
        }
        if span.repeat == 0 {
            self.shape = Shape::Silent;
            return;
        }
        let repeat = span.repeat * ONE_SAMPLE;
        self.position = end - repeat + (self.position - end) % repeat;
    }
}
