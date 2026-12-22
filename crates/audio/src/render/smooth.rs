use alloc::vec;
use alloc::vec::Vec;

use super::Playheads;
use super::clock::Clock;
use super::kernels::Kernels;
use super::limiter::{Limiter, soften};
use super::playhead::{Playhead, Shape};
use super::strand::{RINGING_DELAY, Strand};
use crate::driver::{CHANNELS, Channel, Registers};
use crate::sounds::Sounds;

const CUTS_PER_SECOND: u64 = 400;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Ramp {
    target: [f32; 2],
    slope: [f32; 2],
    left: u32,
}

impl Ramp {
    const fn at(target: [f32; 2]) -> Self {
        Self {
            target,
            slope: [0.0; 2],
            left: 0,
        }
    }

    fn now(&self) -> [f32; 2] {
        let left = self.left as f32;
        [0, 1].map(|side| self.target[side] - self.slope[side] * left)
    }

    fn aim(&mut self, target: [f32; 2], frames: u32) {
        let now = self.now();
        self.slope = [0, 1].map(|side| (target[side] - now[side]) / frames.max(1) as f32);
        self.target = target;
        self.left = frames;
    }

    fn add(&mut self, mono: &[f32], out: &mut [[f32; 2]]) {
        for (value, frame) in mono.iter().zip(out) {
            self.left = self.left.saturating_sub(1);
            let gain = self.now();
            frame[0] += value * gain[0];
            frame[1] += value * gain[1];
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Part {
    strand: Strand,
    gain: Ramp,
    mix: u32,
}

impl Part {
    const fn silent() -> Self {
        Self {
            strand: Strand::silent(),
            gain: Ramp::at([0.0; 2]),
            mix: 0,
        }
    }
}

fn gains_of(channel: &Channel) -> [f32; 2] {
    let factor = |value: u8| match value {
        127 => 1.0,
        _ => f32::from(value) / 128.0,
    };
    let volume = factor(channel.volume()) / (1u32 << channel.divider_shift()) as f32;
    let right = factor(channel.pan());
    [volume * (1.0 - right), volume * right]
}

#[derive(Debug, Clone)]
struct Delay {
    frames: Vec<[f32; 2]>,
    delay: usize,
}

impl Delay {
    fn new(delay: usize, longest: usize) -> Self {
        Self {
            frames: vec![[0.0; 2]; delay + longest + RINGING_DELAY],
            delay,
        }
    }

    fn clear(&mut self) {
        self.frames.fill([0.0; 2]);
    }

    fn entry(&mut self) -> &mut [[f32; 2]] {
        &mut self.frames[self.delay..]
    }

    fn frame(&self, at: usize) -> [f32; 2] {
        self.frames[at]
    }

    fn drain(&mut self, count: usize) {
        self.frames.copy_within(count.., 0);
        let kept = self.frames.len() - count;
        self.frames[kept..].fill([0.0; 2]);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    Direct,
    Smoothed,
}

#[derive(Debug, Clone)]
pub struct Smooth {
    finish: Finish,
    clock: Clock,
    parts: [Part; CHANNELS],
    cuts: [Part; CHANNELS],
    mono: Vec<f32>,
    waves: Delay,
    generators: Delay,
    latency: usize,
    limiter: Limiter,
    tick_frames: u32,
    cut_frames: u32,
}

impl Smooth {
    pub fn new(finish: Finish, clock: Clock, latency: usize, longest: usize) -> Self {
        Self {
            finish,
            clock,
            parts: [Part::silent(); CHANNELS],
            cuts: [Part::silent(); CHANNELS],
            mono: vec![0.0; longest],
            waves: Delay::new(latency, longest),
            generators: Delay::new(latency - RINGING_DELAY, longest),
            latency,
            limiter: Limiter::new(latency - RINGING_DELAY, clock.units_per_cycle),
            tick_frames: (clock.tick / clock.output_frame) as u32,
            cut_frames: (clock.units_per_cycle / CUTS_PER_SECOND) as u32,
        }
    }

    fn step_of(&self, channel: &Channel) -> i64 {
        ((self.clock.output_frame << 32) / self.clock.period(channel)).cast_signed()
    }

    pub fn heads(&self) -> Playheads {
        self.parts.map(|part| part.strand.head)
    }

    pub fn adopt(&mut self, heads: &Playheads, registers: &Registers, sounds: &Sounds) {
        self.cuts = [Part::silent(); CHANNELS];
        self.waves.clear();
        self.generators.clear();
        self.limiter = Limiter::new(self.latency - RINGING_DELAY, self.clock.units_per_cycle);
        for ((part, head), channel) in self.parts.iter_mut().zip(heads).zip(registers.channels()) {
            *part = Part {
                strand: Strand::at(*head),
                gain: Ramp::at(gains_of(channel)),
                mix: channel.mix(),
            };
        }
        self.follow(registers, sounds);
    }

    pub fn follow(&mut self, registers: &Registers, sounds: &Sounds) {
        for (index, channel) in registers.channels().iter().enumerate() {
            let step = self.step_of(channel);
            let gains = gains_of(channel);
            let part = &mut self.parts[index];
            let restarted = channel.starts() != part.strand.head.starts;
            if (restarted || !channel.is_open()) && part.strand.head.is_sounding() {
                if self.finish == Finish::Smoothed {
                    self.cuts[index] = *part;
                    self.cuts[index].gain.aim([0.0; 2], self.cut_frames);
                }
                part.strand.head.shape = Shape::Silent;
            }
            if restarted {
                let head = Playhead::launch(index, channel, sounds);
                *part = Part {
                    strand: Strand::at(head),
                    gain: Ramp::at(gains),
                    mix: channel.mix(),
                };
            }
            part.strand.set_step(step);
            if channel.mix() != part.mix {
                part.mix = channel.mix();
                match self.finish {
                    Finish::Direct => part.gain = Ramp::at(gains),
                    Finish::Smoothed => part.gain.aim(gains, self.tick_frames),
                }
            }
        }
    }

    pub fn elapse(&mut self, kernels: &Kernels, time: u64, until_frame: u64) {
        let frame = self.clock.output_frame as f64;
        let (part_of_frame, left) = (time as f64 / frame, until_frame as f64 / frame);
        for part in self.parts.iter_mut().chain(&mut self.cuts) {
            part.strand.skip(kernels.generator(), part_of_frame, left);
        }
    }

    pub fn render(&mut self, kernels: &Kernels, sounds: &Sounds, lead: u64, out: &mut [[f32; 2]]) {
        let lead = lead as f64 / self.clock.output_frame as f64;
        let mono = &mut self.mono[..out.len()];
        for part in self.parts.iter_mut().chain(&mut self.cuts) {
            let strand = &mut part.strand;
            let delay = match strand.head.shape {
                Shape::Silent => continue,
                Shape::Wave(span) => {
                    let samples = sounds.samples(span.slot);
                    if self.finish == Finish::Direct {
                        strand.read_cubic(&span, samples, lead, mono);
                    } else {
                        strand.read_band_limited(kernels, &span, samples, lead, mono);
                    }
                    &mut self.waves
                }
                Shape::Square { .. } | Shape::Noise { .. } => {
                    strand.ring(kernels.generator(), lead, mono);
                    &mut self.generators
                }
            };
            part.gain.add(mono, delay.entry());
        }
        for cut in &mut self.cuts {
            if cut.gain.left == 0 {
                cut.strand.head.shape = Shape::Silent;
            }
        }
        self.finish(out);
    }

    fn finish(&mut self, out: &mut [[f32; 2]]) {
        let ahead = self.latency - RINGING_DELAY;
        let mixed = |at: usize| {
            let (waves, generators) = (self.waves.frame(at), self.generators.frame(at));
            [waves[0] + generators[0], waves[1] + generators[1]]
        };
        for (at, frame) in out.iter_mut().enumerate() {
            *frame = match self.finish {
                Finish::Direct => mixed(at).map(soften),
                Finish::Smoothed => {
                    let [left, right] = mixed(at + ahead);
                    let gain = self.limiter.gain_before(left.abs().max(right.abs()));
                    mixed(at).map(|value| (value * gain).clamp(-1.0, 1.0))
                }
            };
        }
        self.waves.drain(out.len());
        self.generators.drain(out.len());
    }

    pub fn take_bits(&mut self) -> u64 {
        let parts = self.parts.iter_mut();
        parts
            .map(|part| core::mem::take(&mut part.strand.bits))
            .sum()
    }

    pub fn uses(&self, slot: u8) -> bool {
        let mut parts = self.parts.iter().chain(&self.cuts);
        parts.any(|part| part.strand.head.slot() == Some(slot))
    }
}
