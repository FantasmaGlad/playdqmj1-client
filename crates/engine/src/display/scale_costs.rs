use crate::resolution::Scale;

const SETTLE_READINGS: u32 = 8;
const SMOOTHING_READINGS: u32 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Mean {
    count: u32,
    ms: f32,
}

impl Mean {
    fn add(&mut self, ms: f32) {
        self.count = (self.count + 1).min(SMOOTHING_READINGS);
        self.ms += (ms - self.ms) / self.count as f32;
    }

    fn known(self) -> Option<f32> {
        (self.count > 0).then_some(self.ms)
    }
}

#[derive(Debug, Default)]
pub(super) struct ScaleCosts {
    triangles: [Option<u32>; 2],
    scale: Option<Scale>,
    settled: u32,
    means: [Mean; Scale::ALL.len()],
    console: Mean,
}

impl ScaleCosts {
    pub(super) fn record(&mut self, scale: Option<Scale>, triangles: [Option<u32>; 2], ms: f32) {
        if self.triangles != triangles {
            *self = Self {
                triangles,
                ..Self::default()
            };
        }
        if self.scale != scale {
            self.scale = scale;
            self.settled = 0;
        }
        if self.settled < SETTLE_READINGS {
            self.settled += 1;
            return;
        }
        let mean = match scale {
            Some(scale) => &mut self.means[scale.index()],
            None => &mut self.console,
        };
        mean.add(ms);
    }

    pub(super) fn ms(&self) -> [Option<f32>; Scale::ALL.len()] {
        self.means.map(Mean::known)
    }
    pub(super) fn console_ms(&self) -> Option<f32> {
        self.console.known()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_of_a_scale_is_forgotten_with_its_scene() {
        let mut costs = ScaleCosts::default();
        for _ in 0..20 {
            costs.record(Some(Scale::Whole), [Some(900), None], 4.0);
        }
        assert_eq!(costs.ms()[Scale::Whole.index()], Some(4.0));
        for _ in 0..20 {
            costs.record(Some(Scale::Whole), [Some(12), None], 1.0);
        }
        assert_eq!(costs.ms()[Scale::Whole.index()], Some(1.0));
    }
}
