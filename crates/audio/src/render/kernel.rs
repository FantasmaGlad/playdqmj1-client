use alloc::vec::Vec;
use core::f64::consts::PI;

use crate::series::sin;

const PHASES: usize = 64;

#[derive(Debug, Clone)]
pub struct Kernel {
    taps: usize,
    rows: Vec<f32>,
}

impl Kernel {
    pub fn low_pass(taps: usize, cutoff: f64, sharpness: f64) -> Self {
        let mut rows = Vec::with_capacity((PHASES + 1) * taps);
        for phase in 0..=PHASES {
            let offset = phase as f64 / PHASES as f64;
            let half = (taps / 2) as f64;
            let weights = (0..taps).map(|tap| {
                let distance = tap as f64 + 1.0 - half - offset;
                sinc(distance, cutoff) * window(distance / half, sharpness)
            });
            let sum: f64 = weights.clone().sum();
            rows.extend(weights.map(|weight| (weight / sum) as f32));
        }
        Self { taps, rows }
    }

    pub const fn taps(&self) -> usize {
        self.taps
    }

    pub fn around(&self, offset: f32) -> (&[f32], &[f32], f32) {
        let phase = offset * PHASES as f32;
        let row = (phase as usize).min(PHASES - 1);
        let rows = &self.rows[row * self.taps..(row + 2) * self.taps];
        let (low, high) = rows.split_at(self.taps);
        (low, high, phase - row as f32)
    }
}

fn sinc(distance: f64, cutoff: f64) -> f64 {
    if distance.abs() < 1e-9 {
        return cutoff;
    }
    sin(PI * cutoff * distance) / (PI * distance)
}

fn window(ratio: f64, sharpness: f64) -> f64 {
    let inside = (1.0 - ratio * ratio).max(0.0);
    bessel(sharpness * sharpness * inside / 4.0)
}

fn bessel(quarter_square: f64) -> f64 {
    let mut term = 1.0;
    let mut sum = 1.0;
    let mut rank = 1.0;
    while term > sum * 1e-12 {
        term *= quarter_square / (rank * rank);
        sum += term;
        rank += 1.0;
    }
    sum
}
