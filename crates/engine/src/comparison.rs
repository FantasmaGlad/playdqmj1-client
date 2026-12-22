use crate::diagnostics::{Reading, cause, in_mean, measured_ms};

pub const SAMPLES_PER_VALUE: usize = 31;

#[derive(Debug, Default)]
struct Samples {
    ms: Vec<f32>,
    gap: Option<&'static str>,
}

impl Samples {
    fn add(&mut self, reading: Reading) {
        match in_mean(reading) {
            Ok(ms) => self.ms.push(ms),
            Err(cause) => self.gap = Some(cause),
        }
    }

    fn median(mut self) -> Reading {
        if self.ms.len() <= SAMPLES_PER_VALUE / 2 {
            return Err(self.gap.unwrap_or(cause::PENDING));
        }
        self.ms.sort_by(f32::total_cmp);
        measured_ms(self.ms[self.ms.len() / 2])
    }
}

#[derive(Debug, Default)]
struct Value {
    drawn: usize,
    timed: usize,
    cpu: Samples,
    gpu: Samples,
}

#[derive(Debug)]
pub struct Comparison {
    values: Vec<Value>,
}

impl Comparison {
    pub fn new(count: usize) -> Self {
        Self {
            values: (0..count).map(|_| Value::default()).collect(),
        }
    }

    pub fn next(&self) -> Option<usize> {
        let values = self.values.iter().enumerate();
        let (index, value) = values.min_by_key(|(_, value)| value.drawn)?;
        (value.drawn < SAMPLES_PER_VALUE).then_some(index)
    }

    pub fn drawn(&mut self, index: usize, cpu_ms: Reading) {
        if let Some(value) = self.values.get_mut(index) {
            value.drawn += 1;
            value.cpu.add(cpu_ms);
        }
    }

    pub fn timed(&mut self, index: usize, gpu_ms: Reading) {
        if let Some(value) = self.values.get_mut(index) {
            value.timed += 1;
            value.gpu.add(gpu_ms);
        }
    }

    pub fn is_done(&self) -> bool {
        self.values
            .iter()
            .all(|value| value.drawn.min(value.timed) >= SAMPLES_PER_VALUE)
    }

    pub fn finish(self) -> Vec<(Reading, Reading)> {
        let values = self.values.into_iter();
        values
            .map(|value| (value.cpu.median(), value.gpu.median()))
            .collect()
    }
}
