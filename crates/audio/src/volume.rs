const IDS: [&str; 21] = [
    "0", "5", "10", "15", "20", "25", "30", "35", "40", "45", "50", "55", "60", "65", "70", "75",
    "80", "85", "90", "95", "100",
];
const RAMPS_PER_SECOND: u32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MasterVolume(u8);

impl MasterVolume {
    pub const MAX_STEP: u8 = 20;
    pub const MUTE: Self = Self(0);
    pub const FULL: Self = Self(Self::MAX_STEP);

    pub const fn from_step(step: u8) -> Option<Self> {
        if step > Self::MAX_STEP {
            return None;
        }
        Some(Self(step))
    }

    pub const fn step(self) -> u8 {
        self.0
    }

    pub const fn percent(self) -> u8 {
        self.0 * (100 / Self::MAX_STEP)
    }

    pub const fn id(self) -> &'static str {
        IDS[self.0 as usize]
    }

    pub fn from_id(id: &str) -> Option<Self> {
        (0..=Self::MAX_STEP)
            .map(Self)
            .find(|volume| volume.id() == id)
    }

    pub fn gain(self) -> f32 {
        let ratio = f32::from(self.0) / f32::from(Self::MAX_STEP);
        ratio * ratio * ratio
    }
}

impl Default for MasterVolume {
    fn default() -> Self {
        Self::FULL
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolumeRamp {
    volume: MasterVolume,
    gain: f32,
    slope: f32,
    ramp_frames: u32,
    remaining: u32,
}

impl VolumeRamp {
    pub fn new(sample_rate: u32) -> Self {
        let volume = MasterVolume::default();
        Self {
            volume,
            gain: volume.gain(),
            slope: 0.0,
            ramp_frames: (sample_rate / RAMPS_PER_SECOND).max(1),
            remaining: 0,
        }
    }

    pub const fn volume(&self) -> MasterVolume {
        self.volume
    }

    pub fn jump_to(&mut self, volume: MasterVolume) {
        self.volume = volume;
        self.gain = volume.gain();
        self.remaining = 0;
    }

    pub fn ramp_to(&mut self, volume: MasterVolume) {
        self.volume = volume;
        self.slope = (volume.gain() - self.gain) / self.ramp_frames as f32;
        self.remaining = self.ramp_frames;
    }

    pub fn process(&mut self, stereo: &mut [f32]) {
        let ramp = usize::try_from(self.remaining).unwrap_or(usize::MAX);
        let (ramped, settled) = stereo.split_at_mut(ramp.saturating_mul(2).min(stereo.len()));
        for frame in ramped.as_chunks_mut::<2>().0 {
            self.remaining -= 1;
            self.gain = self.volume.gain() - self.slope * self.remaining as f32;
            frame[0] *= self.gain;
            frame[1] *= self.gain;
        }
        if self.volume == MasterVolume::MUTE {
            settled.fill(0.0);
        } else if self.volume != MasterVolume::FULL {
            for sample in settled {
                *sample *= self.gain;
            }
        }
    }
}
