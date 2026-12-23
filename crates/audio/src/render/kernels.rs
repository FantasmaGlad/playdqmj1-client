use alloc::vec::Vec;
use core::f64::consts::LN_2;

use super::kernel::Kernel;
use super::playhead::ONE_SAMPLE;
use crate::prepared::TAIL;
use crate::series::exp;

pub const SHORTEST: usize = 16;
const LONGEST: usize = TAIL;
const SHARPNESS: f64 = 6.5;
const CLASSES: usize = 10;
const CLASSES_PER_OCTAVE: usize = 3;
const GENERATOR_CLASS: usize = 1;
const FIRST_OCTAVE: [i64; CLASSES_PER_OCTAVE] = [ONE_SAMPLE, 5_411_319_704, 6_817_835_605];

#[derive(Debug, Clone)]
pub struct Kernels {
    waves: Vec<Kernel>,
    generator: Kernel,
}

impl Kernels {
    pub fn new() -> Self {
        let cutoff = |class: usize| exp(-(class as f64) * LN_2 / CLASSES_PER_OCTAVE as f64);
        let waves = (0..CLASSES).map(|class| {
            let half = (SHORTEST as f64 / 2.0 / cutoff(class)) as usize;
            Kernel::low_pass((half * 2).min(LONGEST), cutoff(class), SHARPNESS)
        });
        Self {
            waves: waves.collect(),
            generator: Kernel::low_pass(SHORTEST, cutoff(GENERATOR_CLASS), SHARPNESS),
        }
    }

    pub const fn generator(&self) -> &Kernel {
        &self.generator
    }

    pub fn class(&self, class: usize) -> &Kernel {
        &self.waves[class.min(CLASSES - 1)]
    }
}

const fn fastest_step(class: usize) -> i64 {
    FIRST_OCTAVE[class % CLASSES_PER_OCTAVE] << (class / CLASSES_PER_OCTAVE)
}

pub fn class_for(step: i64, current: usize) -> usize {
    let slowest = match current.checked_sub(1) {
        Some(below) => fastest_step(below) / 10 * 9,
        None => 0,
    };
    if (slowest..=fastest_step(current)).contains(&step) {
        return current;
    }
    (0..CLASSES)
        .find(|&class| step <= fastest_step(class))
        .unwrap_or(CLASSES - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_kernel_reads_past_the_samples_that_guard_a_wave() {
        let kernels = Kernels::new();
        for class in 0..CLASSES {
            let taps = kernels.class(class).taps();
            assert!((SHORTEST..=TAIL).contains(&taps), "{class}: {taps}");
        }
    }

    #[test]
    fn a_pitch_that_wavers_around_a_limit_keeps_its_kernel() {
        let limit = fastest_step(0);
        assert_eq!(class_for(limit, 0), 0);
        assert_eq!(class_for(limit + 1, 0), 1);
        assert_eq!(class_for(limit / 10 * 9, 1), 1);
        assert_eq!(class_for(limit / 10 * 9 - 1, 1), 0);
        assert_eq!(class_for(i64::MAX, 0), CLASSES - 1);
    }
}
