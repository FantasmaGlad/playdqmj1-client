use super::kernel::Kernel;
use super::kernels::{Kernels, SHORTEST, class_for};
use super::playhead::{ONE_SAMPLE, Playhead, Shape, WaveSpan};
use crate::prepared::LEAD;

pub const RINGING_DELAY: usize = SHORTEST / 2;
const HALF_SAMPLE: i64 = ONE_SAMPLE / 2;
const EARLIEST: i64 = -(LEAD as u64).cast_signed();
const PCM_ONE: f32 = 32_768.0;
const FRACTION: f32 = 1.0 / 16_777_216.0;
const CUBIC_TAPS: usize = 4;

fn level(sample: [u8; 2]) -> f32 {
    f32::from(i16::from_le_bytes(sample))
}

fn cubic(taps: &[[u8; 2]], offset: f32) -> f32 {
    let [before, now, next, after] = *taps else {
        return 0.0;
    };
    let [before, now, next, after] = [before, now, next, after].map(level);
    let slope = 0.5 * (next - before);
    let curve = before - 2.5 * now + 2.0 * next - 0.5 * after;
    let bend = 0.5 * (after - before) + 1.5 * (now - next);
    (((bend * offset + curve) * offset + slope) * offset + now) / PCM_ONE
}

fn band_limited(kernel: &Kernel, taps: &[[u8; 2]], offset: f32) -> f32 {
    let (low, high, blend) = kernel.around(offset);
    let mut sum = 0.0;
    for ((sample, low), high) in taps.iter().zip(low).zip(high) {
        sum += level(*sample) * (low + (high - low) * blend);
    }
    sum / PCM_ONE
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Ringing {
    pending: [f32; SHORTEST],
    at: usize,
    level: f32,
}

impl Ringing {
    const fn at_level(level: f32) -> Self {
        Self {
            pending: [0.0; SHORTEST],
            at: 0,
            level,
        }
    }

    fn strike(&mut self, kernel: &Kernel, late: f32, height: f32) {
        let (low, high, blend) = kernel.around(1.0 - late);
        for (tap, (low, high)) in low.iter().zip(high).enumerate() {
            self.pending[(self.at + tap) % SHORTEST] += height * (low + (high - low) * blend);
        }
    }

    fn next(&mut self) -> f32 {
        self.level += core::mem::take(&mut self.pending[self.at]);
        self.at = (self.at + 1) % SHORTEST;
        self.level
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strand {
    pub head: Playhead,
    pub bits: u64,
    step: i64,
    class: usize,
    frames_per_sample: f32,
    ringing: Ringing,
}

impl Strand {
    pub const fn silent() -> Self {
        Self::at(Playhead::silent())
    }

    pub const fn at(head: Playhead) -> Self {
        Self {
            head,
            bits: 0,
            step: 0,
            class: 0,
            frames_per_sample: 0.0,
            ringing: Ringing::at_level(head.level as f32 / PCM_ONE),
        }
    }

    pub fn set_step(&mut self, step: i64) {
        if step != self.step {
            self.step = step;
            self.class = class_for(step, self.class);
            self.frames_per_sample = ONE_SAMPLE as f32 / step as f32;
        }
    }

    fn part_of_step(&self, part: f64) -> i64 {
        (self.step as f64 * part) as i64
    }

    pub fn read_cubic(&mut self, span: &WaveSpan, samples: &[[u8; 2]], lead: f64, out: &mut [f32]) {
        self.read(span, samples, lead, CUBIC_TAPS, cubic, out);
    }

    pub fn read_band_limited(
        &mut self,
        kernels: &Kernels,
        span: &WaveSpan,
        samples: &[[u8; 2]],
        lead: f64,
        out: &mut [f32],
    ) {
        let kernel = kernels.class(self.class);
        let weigh = |taps: &[[u8; 2]], offset| band_limited(kernel, taps, offset);
        self.read(span, samples, lead, kernel.taps(), weigh, out);
    }

    fn read(
        &mut self,
        span: &WaveSpan,
        samples: &[[u8; 2]],
        lead: f64,
        taps: usize,
        weigh: impl Fn(&[[u8; 2]], f32) -> f32,
        out: &mut [f32],
    ) {
        out.fill(0.0);
        let from = self.head.step();
        let mut step = self.part_of_step(lead);
        let mut turned = 0;
        for value in out {
            if !self.head.is_sounding() {
                break;
            }
            self.head.position += step;
            step = self.step;
            let before = self.head.position;
            self.head.wrap(span);
            turned += before - self.head.position;
            *value = taps_around(samples, span, self.head.position, taps)
                .map_or(0.0, |(taps, offset)| weigh(taps, offset));
        }
        let to = (self.head.position + turned) >> 32;
        self.bits += span.bits_entered(from, to);
    }

    pub fn ring(&mut self, kernel: &Kernel, lead: f64, out: &mut [f32]) {
        let mut step = self.part_of_step(lead);
        for value in out {
            self.enter_steps(kernel, step, 0.0);
            step = self.step;
            *value = self.ringing.next();
        }
    }

    fn enter_steps(&mut self, kernel: &Kernel, step: i64, until_frame: f32) {
        let first = self.head.step() + 1;
        self.head.position += step;
        for index in first..=self.head.step() {
            let level = self.head.shape.enter(index);
            let height = i32::from(level) - i32::from(self.head.level);
            if height != 0 {
                let since = (self.head.position - index * ONE_SAMPLE) as f32 / ONE_SAMPLE as f32;
                let late = (since * self.frames_per_sample + until_frame).min(1.0);
                self.ringing.strike(kernel, late, height as f32 / PCM_ONE);
                self.head.level = level;
            }
        }
    }

    pub fn skip(&mut self, kernel: &Kernel, part: f64, until_frame: f64) {
        let step = self.part_of_step(part);
        match self.head.shape {
            Shape::Silent => {}
            Shape::Wave(span) => {
                let from = self.head.step();
                self.head.position += step;
                self.bits += span.bits_entered(from, self.head.step());
                self.head.wrap(&span);
            }
            Shape::Square { .. } | Shape::Noise { .. } => {
                self.enter_steps(kernel, step, until_frame as f32);
            }
        }
    }
}

fn taps_around<'a>(
    samples: &'a [[u8; 2]],
    span: &WaveSpan,
    position: i64,
    taps: usize,
) -> Option<(&'a [[u8; 2]], f32)> {
    let at = position - HALF_SAMPLE;
    let from = (at >> 32) + 1 - (taps as u64 / 2).cast_signed();
    if from < EARLIEST {
        return None;
    }
    let from = span.start.checked_add_signed(isize::try_from(from).ok()?)?;
    let around = samples.get(from..from.checked_add(taps)?)?;
    Some((around, ((at as u32) >> 8) as f32 * FRACTION))
}
