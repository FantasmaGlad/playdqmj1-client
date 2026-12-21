use core::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::envelope::AdsrEnvelope;
use crate::prepared::{Wave, WaveView};
use crate::psg::{NoiseLfsr, PsgOsc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioQuality {
    Classic,
    High,
    #[default]
    Ultra,
}

impl AudioQuality {
    pub const fn interpolation(self) -> &'static str {
        match self {
            Self::Classic => "none",
            Self::High => "linear",
            Self::Ultra => "cubic4",
        }
    }

    pub const fn pan_law(self) -> &'static str {
        match self {
            Self::Classic => "linear",
            Self::High | Self::Ultra => "equal_power",
        }
    }

    pub const fn modulation(self) -> bool {
        matches!(self, Self::Ultra)
    }
}

#[derive(Debug, Clone)]
pub enum VoiceSource {
    Wave {
        wave: Wave,
        pos: f64,
        base_step: f64,
    },
    Psg {
        osc: PsgOsc,
        base_freq_hz: f32,
    },
    Noise {
        lfsr: NoiseLfsr,
    },
}

#[derive(Debug, Clone)]
pub struct VoiceChannel {
    pub active: bool,
    pub track_id: u8,
    pub note: u8,
    pub velocity_gain: f32,
    pub track_volume: f32,
    pub expression: f32,
    pub pan: f32,
    pub pitch_bend_semitones: f32,
    pub mod_depth: f32,
    pub mod_speed_hz: f32,
    pub mod_phase: f32,
    pub remaining_samples: u32,
    pub envelope: AdsrEnvelope,
    pub source: VoiceSource,
}

impl VoiceChannel {
    pub fn inactive() -> Self {
        Self {
            active: false,
            track_id: 0,
            note: 0,
            velocity_gain: 0.0,
            track_volume: 1.0,
            expression: 1.0,
            pan: 0.5,
            pitch_bend_semitones: 0.0,
            mod_depth: 0.0,
            mod_speed_hz: 6.0,
            mod_phase: 0.0,
            remaining_samples: 0,
            envelope: AdsrEnvelope::from_ds(127, 127, 127, 127, 48_000.0),
            source: VoiceSource::Noise {
                lfsr: NoiseLfsr::new(),
            },
        }
    }

    pub fn render_sample(
        &mut self,
        samples: &[[u8; 2]],
        sample_rate: f32,
        quality: AudioQuality,
        source_bits: &mut u64,
    ) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        if self.remaining_samples > 0 {
            self.remaining_samples -= 1;
            if self.remaining_samples == 0 {
                self.envelope.note_off();
            }
        }
        let env = self.envelope.next_gain();
        if !self.envelope.is_active() {
            self.active = false;
            return (0.0, 0.0);
        }
        let pitch_mult = self.compute_pitch_multiplier(sample_rate, quality);
        let Some(sample) =
            self.source_sample(samples, pitch_mult, sample_rate, quality, source_bits)
        else {
            self.active = false;
            return (0.0, 0.0);
        };
        let gain = sample * self.velocity_gain * self.track_volume * self.expression * env;
        let pan = self.pan.clamp(0.0, 1.0);
        if quality == AudioQuality::Classic {
            (gain * (1.0 - pan), gain * pan)
        } else {
            let angle = pan * FRAC_PI_2;
            (gain * cos_approx(angle), gain * sin_approx(angle))
        }
    }

    fn source_sample(
        &mut self,
        samples: &[[u8; 2]],
        pitch_mult: f64,
        sample_rate: f32,
        quality: AudioQuality,
        source_bits: &mut u64,
    ) -> Option<f32> {
        match &mut self.source {
            VoiceSource::Wave {
                wave,
                pos,
                base_step,
            } => {
                let view = wave.view(samples)?;
                let out = sample_wave(&view, *pos, quality);
                let start = *pos as usize;
                *pos += (*base_step) * pitch_mult;
                *source_bits += wave.bits_between(start, *pos as usize);
                if (*pos as usize) >= view.len() {
                    if view.loops {
                        let loop_len = (view.len() - view.loop_start).max(1) as f64;
                        *pos = (view.loop_start as f64) + ((*pos - view.len() as f64) % loop_len);
                    } else {
                        self.active = false;
                    }
                }
                Some(out)
            }
            VoiceSource::Psg { osc, base_freq_hz } => {
                Some(osc.next_sample((*base_freq_hz) * (pitch_mult as f32), sample_rate))
            }
            VoiceSource::Noise { lfsr } => Some(lfsr.next_sample()),
        }
    }

    fn compute_pitch_multiplier(&mut self, sample_rate: f32, quality: AudioQuality) -> f64 {
        let mut semis = f64::from(self.pitch_bend_semitones);
        if quality == AudioQuality::Ultra && self.mod_depth > 0.001 {
            self.mod_phase = (self.mod_phase + (TAU * self.mod_speed_hz) / sample_rate) % TAU;
            semis += f64::from(sin_approx(self.mod_phase) * self.mod_depth);
        }
        if semis.abs() < 1e-4 {
            1.0
        } else {
            pow2_approx(semis / 12.0)
        }
    }
}

fn sample_wave(wave: &WaveView<'_>, pos: f64, quality: AudioQuality) -> f32 {
    let len = wave.len();
    let base = (pos as usize).min(len - 1);
    match quality {
        AudioQuality::Classic => wave.at(base),
        AudioQuality::High => {
            let frac = (pos - (base as f64)).clamp(0.0, 1.0) as f32;
            let s0 = wave.at(base);
            let s1 = wave.at(next_index(wave, base, 1));
            s0 + (s1 - s0) * frac
        }
        AudioQuality::Ultra => {
            let frac = (pos - (base as f64)).clamp(0.0, 1.0) as f32;
            let xm1 = wave.at(prev_index(wave, base));
            let x0 = wave.at(base);
            let x1 = wave.at(next_index(wave, base, 1));
            let x2 = wave.at(next_index(wave, base, 2));
            let c0 = x0;
            let c1 = 0.5 * (x1 - xm1);
            let c2 = xm1 - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
            let c3 = 0.5 * (x2 - xm1) + 1.5 * (x0 - x1);
            ((c3 * frac + c2) * frac + c1) * frac + c0
        }
    }
}

fn prev_index(wave: &WaveView<'_>, idx: usize) -> usize {
    if idx > 0 {
        idx - 1
    } else if wave.loops {
        wave.len() - 1
    } else {
        0
    }
}

fn next_index(wave: &WaveView<'_>, idx: usize, offset: usize) -> usize {
    let target = idx + offset;
    if target < wave.len() {
        target
    } else if wave.loops {
        let loop_len = (wave.len() - wave.loop_start).max(1);
        wave.loop_start + ((target - wave.len()) % loop_len)
    } else {
        wave.len() - 1
    }
}

fn sin_approx(rad: f32) -> f32 {
    let mut x = rad % TAU;
    if x > PI {
        x -= TAU;
    } else if x < -PI {
        x += TAU;
    }
    if x > FRAC_PI_2 {
        x = PI - x;
    } else if x < -FRAC_PI_2 {
        x = -PI - x;
    }
    let x2 = x * x;
    x * (1.0 - x2 * (1.0 / 6.0 - x2 * (1.0 / 120.0 - x2 / 5040.0)))
}

fn cos_approx(rad: f32) -> f32 {
    sin_approx(rad + FRAC_PI_2)
}

fn pow2_approx(x: f64) -> f64 {
    let clamped = x.clamp(-24.0, 24.0);
    let mut n = clamped as i32;
    if f64::from(n) > clamped {
        n -= 1;
    }
    let u = (clamped - f64::from(n)) * core::f64::consts::LN_2;
    let mut term = 1.0;
    let mut sum = 1.0;
    for k in 1..=10 {
        term *= u / f64::from(k);
        sum += term;
    }
    let exp_bits = ((i64::from(n) + 1023) as u64) << 52;
    f64::from_bits(exp_bits) * sum
}
