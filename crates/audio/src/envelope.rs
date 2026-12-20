#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvStage {
    Attack,
    Decay,
    Sustain,
    Release,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdsrEnvelope {
    pub stage: EnvStage,
    pub level: f32,
    pub attack_step: f32,
    pub decay_step: f32,
    pub sustain_level: f32,
    pub release_step: f32,
}

impl AdsrEnvelope {
    pub fn from_ds(attack: u8, decay: u8, sustain: u8, release: u8, sample_rate: f32) -> Self {
        let sr = sample_rate.max(1.0);
        let rate_to_step = |val: u8, base_ms: f32| -> f32 {
            let scaled = (128.0 - f32::from(val.min(127))).max(1.0);
            let seconds = (scaled * base_ms) / 1000.0;
            (seconds * sr).recip().clamp(1e-6, 1.0)
        };
        Self {
            stage: EnvStage::Attack,
            level: 0.0,
            attack_step: rate_to_step(attack, 1.5),
            decay_step: rate_to_step(decay, 4.0),
            sustain_level: (f32::from(sustain.min(127)) / 127.0).clamp(0.0, 1.0),
            release_step: rate_to_step(release, 3.0),
        }
    }

    pub fn note_off(&mut self) {
        if self.stage != EnvStage::Off {
            self.stage = EnvStage::Release;
        }
    }

    pub fn next_gain(&mut self) -> f32 {
        match self.stage {
            EnvStage::Attack => {
                self.level += self.attack_step;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = EnvStage::Decay;
                }
            }
            EnvStage::Decay => {
                self.level -= self.decay_step;
                if self.level <= self.sustain_level {
                    self.level = self.sustain_level;
                    self.stage = EnvStage::Sustain;
                }
            }
            EnvStage::Sustain => {}
            EnvStage::Release => {
                self.level -= self.release_step;
                if self.level <= 0.0 {
                    self.level = 0.0;
                    self.stage = EnvStage::Off;
                }
            }
            EnvStage::Off => self.level = 0.0,
        }
        self.level
    }

    pub fn is_active(&self) -> bool {
        self.stage != EnvStage::Off
    }
}
