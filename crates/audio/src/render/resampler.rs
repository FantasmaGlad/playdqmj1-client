use alloc::vec::Vec;

use super::clock::Clock;
use super::kernel::Kernel;

const HALF_TAPS: usize = 16;
const CUTOFF: f64 = 0.96;
const SHARPNESS: f64 = 8.0;
const FULL_SCALE: f32 = 512.0;

#[derive(Debug, Clone)]
pub struct Resampler {
    kernel: Kernel,
    half_taps: usize,
    stream: Vec<[f32; 2]>,
    kept: usize,
    sample: u64,
    frame: u64,
    delay: u64,
}

impl Resampler {
    pub fn latency(clock: &Clock) -> usize {
        (half_taps(clock) as u64 * clock.console_sample).div_ceil(clock.output_frame) as usize
    }

    pub fn new(clock: &Clock, latency: usize, longest: usize) -> Self {
        let half_taps = half_taps(clock);
        let delay = latency as u64 * clock.output_frame;
        let kept = (delay / clock.console_sample) as usize + half_taps + 2;
        let fresh = longest as u64 * clock.output_frame / clock.console_sample;
        let mut stream = Vec::with_capacity(kept + fresh as usize + 2);
        stream.resize(kept, [0.0; 2]);
        Self {
            kernel: Kernel::low_pass(half_taps * 2, CUTOFF / samples_per_frame(clock), SHARPNESS),
            half_taps,
            stream,
            kept,
            sample: clock.console_sample,
            frame: clock.output_frame,
            delay,
        }
    }

    #[cfg(test)]
    pub const fn room(&self) -> usize {
        self.stream.capacity()
    }

    pub fn reset(&mut self) {
        self.stream.fill([0.0; 2]);
    }

    pub fn push(&mut self, samples: &[[i16; 2]]) {
        let full = samples.iter().map(|s| s.map(|v| f32::from(v) / FULL_SCALE));
        self.stream.extend(full);
    }

    pub fn emit(&mut self, since_sample: u64, out: &mut [[f32; 2]]) {
        let last = self.stream.len();
        let frames = out.len() as u64;
        for (index, frame) in (1..).zip(out) {
            let behind = (frames - index) * self.frame + self.delay - since_sample;
            let after = last - 1 - (behind / self.sample) as usize;
            let distance = (behind % self.sample) as f32 / self.sample as f32;
            let taps = &self.stream[after - self.half_taps..after + self.half_taps];
            let heard = self.weigh(1.0 - distance, taps);
            *frame = heard.map(|value| value.clamp(-1.0, 1.0));
        }
        self.stream.copy_within(last - self.kept.., 0);
        self.stream.truncate(self.kept);
    }

    fn weigh(&self, offset: f32, taps: &[[f32; 2]]) -> [f32; 2] {
        let (low, high, blend) = self.kernel.around(offset);
        let mut sum = [0.0; 2];
        for ((sample, low), high) in taps.iter().zip(low).zip(high) {
            let weight = low + (high - low) * blend;
            sum[0] += sample[0] * weight;
            sum[1] += sample[1] * weight;
        }
        sum
    }
}

fn samples_per_frame(clock: &Clock) -> f64 {
    (clock.output_frame as f64 / clock.console_sample as f64).max(1.0)
}

fn half_taps(clock: &Clock) -> usize {
    let taps = HALF_TAPS as f64 * samples_per_frame(clock);
    taps as usize + usize::from(taps > HALF_TAPS as f64)
}
