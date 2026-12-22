const CEILING: f32 = 0.98;
const RELEASES_PER_SECOND: f32 = 5.0;
const KNEE: f32 = 0.9;

pub fn soften(sample: f32) -> f32 {
    let over = sample.abs() - KNEE;
    if over <= 0.0 {
        return sample;
    }
    let room = 1.0 - KNEE;
    (KNEE + room * over / (over + room)).copysign(sample)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limiter {
    gain: f32,
    floor: f32,
    slope: f32,
    held: u32,
    ahead: u32,
    release: f32,
}

impl Limiter {
    pub fn new(ahead: usize, sample_rate: u64) -> Self {
        Self {
            gain: 1.0,
            floor: 1.0,
            slope: 0.0,
            held: 0,
            ahead: ahead.max(1) as u32,
            release: RELEASES_PER_SECOND / sample_rate as f32,
        }
    }

    pub fn gain_before(&mut self, peak: f32) -> f32 {
        let needed = if peak > CEILING { CEILING / peak } else { 1.0 };
        if needed < self.gain {
            self.floor = self.floor.min(needed);
            self.slope = self.slope.max((self.gain - needed) / self.ahead as f32);
            self.held = self.ahead;
        }
        if self.gain > self.floor {
            self.gain = (self.gain - self.slope).max(self.floor);
        } else if self.held > 0 {
            self.held -= 1;
        } else if self.gain < 1.0 {
            self.gain = (self.gain + self.release).min(1.0);
            self.floor = self.gain;
            self.slope = 0.0;
        }
        self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_close_peaks_both_leave_under_the_ceiling() {
        const AHEAD: usize = 64;
        const PEAK: f32 = 2.0;
        let peaks = [0, AHEAD / 2];
        let mut limiter = Limiter::new(AHEAD, 48_000);
        for at in 0..=peaks[1] + AHEAD {
            let gain = limiter.gain_before(if peaks.contains(&at) { PEAK } else { 0.0 });
            if at >= AHEAD && peaks.contains(&(at - AHEAD)) {
                assert!(gain * PEAK <= CEILING + 1e-5, "{at}: {gain}");
            }
        }
    }
}
