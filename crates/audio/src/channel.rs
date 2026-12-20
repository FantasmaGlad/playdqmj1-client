use crate::adpcm::DecodedWave;
use crate::envelope::AdsrEnvelope;
use crate::psg::{NoiseLfsr, PsgOsc};

#[derive(Debug, Clone)]
pub enum VoiceSource {
    Wave {
        wave_index: usize,
        pos: f64,
        step: f64,
    },
    Psg {
        osc: PsgOsc,
        freq_hz: f32,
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
    pub volume: f32,
    pub pan: f32,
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
            volume: 0.0,
            pan: 0.5,
            remaining_samples: 0,
            envelope: AdsrEnvelope::from_ds(127, 127, 127, 127, 48_000.0),
            source: VoiceSource::Noise {
                lfsr: NoiseLfsr::new(),
            },
        }
    }

    pub fn render_sample(&mut self, waves: &[DecodedWave], sample_rate: f32) -> (f32, f32) {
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
        let sample = match &mut self.source {
            VoiceSource::Wave {
                wave_index,
                pos,
                step,
            } => {
                let Some(wave) = waves.get(*wave_index) else {
                    self.active = false;
                    return (0.0, 0.0);
                };
                if wave.samples.is_empty() {
                    self.active = false;
                    return (0.0, 0.0);
                }
                let idx = (*pos as usize).min(wave.samples.len() - 1);
                let out = wave.samples[idx];
                *pos += *step;
                if (*pos as usize) >= wave.samples.len() {
                    if wave.loops {
                        let loop_len = (wave.samples.len() - wave.loop_start_sample).max(1) as f64;
                        *pos = (wave.loop_start_sample as f64)
                            + ((*pos - wave.samples.len() as f64) % loop_len);
                    } else {
                        self.active = false;
                    }
                }
                out
            }
            VoiceSource::Psg { osc, freq_hz } => osc.next_sample(*freq_hz, sample_rate),
            VoiceSource::Noise { lfsr } => lfsr.next_sample(),
        };
        let gain = sample * self.volume * env;
        let pan = self.pan.clamp(0.0, 1.0);
        (gain * (1.0 - pan), gain * pan)
    }
}
