use alloc::sync::Arc;
use alloc::vec::Vec;

use playdqmj1_core::formats::audio::sbnk::NotePatch;

use crate::channel::{AudioQuality, VoiceChannel, VoiceSource};
use crate::envelope::AdsrEnvelope;
use crate::prepared::{NOISE_KIND, PSG_KIND, PreparedSequence};
use crate::psg::{NoiseLfsr, PsgOsc};
use crate::report::{OUTPUT_BITS, OUTPUT_CHANNELS};
use crate::sequencer::{MAX_TICK_EVENTS, SeqEvent, SseqPlayer, TrackControl};

pub const DS_CHANNELS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioMetrics {
    pub active_sseq_id: Option<u16>,
    pub active_sbnk_id: Option<u16>,
    pub active_channels: usize,
    pub sample_rate: u32,
    pub quality: AudioQuality,
    pub rejected_waves: u32,
    pub rejected_instruments: u32,
    pub missed_notes: u32,
    pub missing_waves: u32,
    pub frames_rendered: u64,
    pub source_bits: u64,
    pub output_channels: u8,
    pub output_bits: u8,
}

#[derive(Debug, Clone)]
struct SharedBytecode(Arc<PreparedSequence>);

impl AsRef<[u8]> for SharedBytecode {
    fn as_ref(&self) -> &[u8] {
        self.0.bytecode()
    }
}

#[derive(Debug, Clone)]
pub struct DsSynth {
    sample_rate: u32,
    quality: AudioQuality,
    sequence: Option<Arc<PreparedSequence>>,
    missed_notes: u32,
    missing_waves: u32,
    frames_rendered: u64,
    source_bits: u64,
    player: Option<SseqPlayer<SharedBytecode>>,
    channels: [VoiceChannel; DS_CHANNELS],
    tick_accumulator: f64,
    events_scratch: Vec<SeqEvent>,
}

impl DsSynth {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.clamp(8_000, 192_000),
            quality: AudioQuality::Ultra,
            sequence: None,
            missed_notes: 0,
            missing_waves: 0,
            frames_rendered: 0,
            source_bits: 0,
            player: None,
            channels: core::array::from_fn(|_| VoiceChannel::inactive()),
            tick_accumulator: 0.0,
            events_scratch: Vec::with_capacity(MAX_TICK_EVENTS),
        }
    }

    pub fn set_quality(&mut self, quality: AudioQuality) {
        self.quality = quality;
    }

    pub const fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn quality(&self) -> AudioQuality {
        self.quality
    }

    pub fn play(&mut self, sequence: Arc<PreparedSequence>) -> Option<Arc<PreparedSequence>> {
        for ch in &mut self.channels {
            ch.active = false;
        }
        self.missed_notes = 0;
        self.missing_waves = 0;
        self.player = Some(SseqPlayer::new(SharedBytecode(Arc::clone(&sequence))));
        self.tick_accumulator = 0.0;
        self.sequence.replace(sequence)
    }

    pub fn render_interleaved(&mut self, output: &mut [f32]) {
        let sr_f64 = f64::from(self.sample_rate);
        let sequence = self.sequence.clone();
        let samples = sequence
            .as_deref()
            .map_or(&[][..], PreparedSequence::samples);
        for frame in output.as_chunks_mut::<2>().0 {
            let bpm = f64::from(self.player.as_ref().map_or(120, SseqPlayer::tempo_bpm));
            let ticks_per_sec = (bpm * 48.0) / 60.0;
            let samples_per_tick = (sr_f64 / ticks_per_sec).max(1.0);
            self.tick_accumulator += 1.0;
            if self.tick_accumulator >= samples_per_tick {
                self.tick_accumulator -= samples_per_tick;
                self.tick_sequencer(samples_per_tick);
            }
            let (left, right) = self.mix_frame(samples);
            frame[0] = left;
            frame[1] = right;
            self.frames_rendered += 1;
        }
    }

    fn tick_sequencer(&mut self, samples_per_tick: f64) {
        if let Some(player) = self.player.as_mut() {
            player.tick(&mut self.events_scratch);
        }
        let events = core::mem::take(&mut self.events_scratch);
        for ev in &events {
            match *ev {
                SeqEvent::NoteOn {
                    track,
                    note,
                    velocity,
                    duration_ticks,
                    program,
                    control,
                } => {
                    let dur = ((f64::from(duration_ticks) * samples_per_tick) as u32).max(1);
                    self.trigger_note(track, note, velocity, dur, program, control);
                }
                SeqEvent::ControlUpdate(ctrl) => self.apply_track_control(ctrl),
                SeqEvent::Tempo(_) => {}
            }
        }
        self.events_scratch = events;
    }

    fn mix_frame(&mut self, samples: &[[u8; 2]]) -> (f32, f32) {
        let sample_rate = self.sample_rate as f32;
        let mut left = 0.0f32;
        let mut right = 0.0f32;
        for ch in self.channels.iter_mut().filter(|ch| ch.active) {
            let (l, r) =
                ch.render_sample(samples, sample_rate, self.quality, &mut self.source_bits);
            left += l;
            right += r;
        }
        let (left, right) = (left * 0.32, right * 0.32);
        if self.quality == AudioQuality::Classic {
            (left.clamp(-1.0, 1.0), right.clamp(-1.0, 1.0))
        } else {
            (soft_limit(left), soft_limit(right))
        }
    }

    pub fn metrics(&self) -> AudioMetrics {
        let sequence = self.sequence.as_deref();
        AudioMetrics {
            active_sseq_id: sequence.map(PreparedSequence::sequence_id),
            active_sbnk_id: sequence.map(PreparedSequence::bank_id),
            active_channels: self.channels.iter().filter(|c| c.active).count(),
            sample_rate: self.sample_rate,
            quality: self.quality,
            rejected_waves: sequence.map_or(0, PreparedSequence::rejected_waves),
            rejected_instruments: sequence.map_or(0, PreparedSequence::rejected_instruments),
            missed_notes: self.missed_notes,
            missing_waves: self.missing_waves,
            frames_rendered: self.frames_rendered,
            source_bits: self.source_bits,
            output_channels: OUTPUT_CHANNELS,
            output_bits: OUTPUT_BITS,
        }
    }

    fn apply_track_control(&mut self, ctrl: TrackControl) {
        for ch in &mut self.channels {
            if ch.active && ch.track_id == ctrl.track {
                ch.track_volume = f32::from(ctrl.volume) / 127.0;
                ch.expression = f32::from(ctrl.expression) / 127.0;
                ch.pan = f32::from(ctrl.pan) / 127.0;
                ch.pitch_bend_semitones = ctrl.pitch_bend_semitones;
                ch.mod_depth = ctrl.mod_depth_semitones;
                ch.mod_speed_hz = ctrl.mod_speed_hz;
            }
        }
    }

    fn voice_source(&self, patch: &NotePatch, note: u8) -> Option<VoiceSource> {
        match patch.kind {
            PSG_KIND => Some(VoiceSource::Psg {
                osc: PsgOsc::new((patch.wave & 7) as u8),
                base_freq_hz: midi_note_to_hz(note),
            }),
            NOISE_KIND => Some(VoiceSource::Noise {
                lfsr: NoiseLfsr::new(),
            }),
            _ => {
                let wave = self.sequence.as_deref()?.wave(patch.wave)?;
                let wave_rate = f64::from(wave.sample_rate);
                let semitones = f64::from(note) - f64::from(patch.base_key);
                let freq_ratio = pow2_f64(semitones / 12.0);
                Some(VoiceSource::Wave {
                    wave,
                    pos: 0.0,
                    base_step: (wave_rate * freq_ratio) / f64::from(self.sample_rate),
                })
            }
        }
    }

    fn trigger_note(
        &mut self,
        track: u8,
        note: u8,
        velocity: u8,
        dur_samples: u32,
        program: u16,
        control: TrackControl,
    ) {
        let slot = self
            .channels
            .iter()
            .position(|c| !c.active)
            .unwrap_or(usize::from(track) % DS_CHANNELS);
        let patch = self
            .sequence
            .as_deref()
            .and_then(|sequence| sequence.resolve(program, note));
        let Some(patch) = patch else {
            self.missed_notes = self.missed_notes.saturating_add(1);
            return;
        };
        let Some(source) = self.voice_source(&patch, note) else {
            self.missing_waves = self.missing_waves.saturating_add(1);
            return;
        };
        let env = AdsrEnvelope::from_ds(
            patch.attack,
            patch.decay,
            patch.sustain,
            patch.release,
            self.sample_rate as f32,
        );
        let inst_pan = patch.pan;
        let combined_pan = (f32::from(control.pan) + f32::from(inst_pan)) / 254.0;
        self.channels[slot] = VoiceChannel {
            active: true,
            track_id: track,
            note,
            velocity_gain: f32::from(velocity) / 127.0,
            track_volume: f32::from(control.volume) / 127.0,
            expression: f32::from(control.expression) / 127.0,
            pan: combined_pan,
            pitch_bend_semitones: control.pitch_bend_semitones,
            mod_depth: control.mod_depth_semitones,
            mod_speed_hz: control.mod_speed_hz,
            mod_phase: 0.0,
            remaining_samples: dur_samples,
            envelope: env,
            source,
        };
    }
}

fn soft_limit(x: f32) -> f32 {
    if x >= 3.0 {
        return 1.0;
    }
    if x <= -3.0 {
        return -1.0;
    }
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}

fn midi_note_to_hz(note: u8) -> f32 {
    (440.0 * pow2_f64((f64::from(note) - 69.0) / 12.0)) as f32
}

fn pow2_f64(x: f64) -> f64 {
    let clamped = x.clamp(-100.0, 100.0);
    let mut n = clamped as i32;
    if f64::from(n) > clamped {
        n -= 1;
    }
    let frac = clamped - f64::from(n);
    let u = frac * core::f64::consts::LN_2;
    let mut term = 1.0;
    let mut sum = 1.0;
    for k in 1..=12 {
        term *= u / f64::from(k);
        sum += term;
    }
    let exp_bits = ((i64::from(n) + 1023) as u64) << 52;
    f64::from_bits(exp_bits) * sum
}
