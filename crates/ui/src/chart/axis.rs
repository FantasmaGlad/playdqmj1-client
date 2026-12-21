use playdqmj1_engine::diagnostics::BUCKETS_PER_SECOND;

const MAX_DIVISIONS: f32 = 5.0;
const SHRINK_AFTER_BUCKETS: u64 = 2 * BUCKETS_PER_SECOND;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis {
    pub step: f32,
    pub top: f32,
}

impl Axis {
    pub fn covering(value: f32) -> Self {
        let step = round_step(value / MAX_DIVISIONS);
        Self {
            step,
            top: (value / step - 0.001).ceil().max(1.0) * step,
        }
    }

    pub fn ticks(self) -> impl Iterator<Item = f32> {
        let count = (self.top / self.step).round() as u16;
        (0..=count).map(move |tick| f32::from(tick) * self.step)
    }

    pub fn decimals(self) -> usize {
        (-self.step.log10().floor()).max(0.0) as usize
    }
}

fn round_step(value: f32) -> f32 {
    let decade = 10f32.powi(value.log10().floor() as i32);
    [1.0, 2.0, 5.0]
        .into_iter()
        .map(|factor| factor * decade)
        .find(|step| *step >= value * 0.999)
        .unwrap_or(10.0 * decade)
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AxisScale {
    axis: Option<Axis>,
    lower_since: Option<u64>,
}

impl AxisScale {
    pub fn follow(&mut self, peak: f32, head: u64) -> Axis {
        let wanted = Axis::covering(peak);
        let current = self.axis.unwrap_or(wanted);
        if wanted.top >= current.top {
            self.lower_since = None;
        } else {
            let since = *self.lower_since.get_or_insert(head);
            if head - since < SHRINK_AFTER_BUCKETS {
                return current;
            }
            self.lower_since = None;
        }
        self.axis = Some(wanted);
        wanted
    }
}
