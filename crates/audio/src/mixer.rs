use alloc::vec::Vec;

use playdqmj1_core::formats::audio::Sdat;
use playdqmj1_core::formats::audio::sbnk::{InstrumentRecord, Sbnk};
use playdqmj1_core::formats::audio::sseq::Sseq;
use playdqmj1_core::formats::audio::swar::Swar;

use crate::adpcm::{DecodedWave, decode_swav};
use crate::channel::{AudioQuality, VoiceChannel, VoiceSource};
use crate::envelope::AdsrEnvelope;
use crate::psg::{NoiseLfsr, PsgOsc};
use crate::sequencer::{SeqEvent, SseqPlayer, TrackControl};

pub const DS_CHANNELS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioMetrics {
    pub active_sseq_id: Option<u16>,
    pub active_sbnk_id: Option<u16>,
    pub active_channels: usize,
    pub sample_rate: u32,
    pub underruns: u32,
    pub quality: AudioQuality,
}

#[derive(Debug, Clone, Copy)]
struct NotePatch {
    record_type: u8,
    wave_index: usize,
    base_key: u8,
    attack: u8,
    decay: u8,
    sustain: u8,
    release: u8,
    pan: u8,
}

#[derive(Debug, Clone)]
enum LoadedInstrument {
    Single(NotePatch),
    DrumSet {
        low_note: u8,
        high_note: u8,
        entries: Vec<NotePatch>,
    },
    KeySplit {
        regions: [u8; 8],
        entries: Vec<NotePatch>,
    },
}

impl LoadedInstrument {
    fn resolve(&self, note: u8) -> Option<NotePatch> {
        match self {
            Self::Single(patch) => Some(*patch),
            Self::DrumSet {
                low_note,
                high_note,
                entries,
            } => {
                if note < *low_note || note > *high_note {
                    return None;
                }
                entries.get(usize::from(note - *low_note)).copied()
            }
            Self::KeySplit { regions, entries } => {
                for (idx, &upper) in regions.iter().enumerate() {
                    if upper == 0 {
                        break;
                    }
                    if note <= upper {
                        return entries.get(idx).copied();
                    }
                }
                entries.last().copied()
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct DsSynth {
    sample_rate: u32,
    quality: AudioQuality,
    active_sseq_id: Option<u16>,
    active_sbnk_id: Option<u16>,
    waves: Vec<DecodedWave>,
    instruments: Vec<Option<LoadedInstrument>>,
    player: Option<SseqPlayer>,
    channels: [VoiceChannel; DS_CHANNELS],
    tick_accumulator: f64,
    events_scratch: Vec<SeqEvent>,
    underruns: u32,
}

impl DsSynth {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.clamp(8_000, 192_000),
            quality: AudioQuality::Ultra,
            active_sseq_id: None,
            active_sbnk_id: None,
            waves: Vec::new(),
            instruments: Vec::new(),
            player: None,
            channels: core::array::from_fn(|_| VoiceChannel::inactive()),
            tick_accumulator: 0.0,
            events_scratch: Vec::with_capacity(64),
            underruns: 0,
        }
    }

    pub fn set_quality(&mut self, quality: AudioQuality) {
        self.quality = quality;
    }

    pub fn quality(&self) -> AudioQuality {
        self.quality
    }

    pub fn load_sdat_sequence(&mut self, sdat: &Sdat<'_>, seq_index: usize) -> bool {
        let Some(Some(seq_info)) = sdat.sequences().get(seq_index) else {
            return false;
        };
        let Ok(seq_raw) = sdat.file_data(seq_info.file_id) else {
            return false;
        };
        let Ok(sseq) = Sseq::parse(seq_raw) else {
            return false;
        };
        self.waves.clear();
        self.instruments.clear();
        for ch in &mut self.channels {
            ch.active = false;
        }
        let mut archive_base = [0usize; 4];
        if let Some(Some(bank_info)) = sdat.banks().get(usize::from(seq_info.bank_id)) {
            for (slot, &wa_id) in bank_info.wave_archives.iter().enumerate() {
                archive_base[slot] = self.waves.len();
                if wa_id == 0xFFFF {
                    continue;
                }
                if let Some(Some(wa_info)) = sdat.wave_archives().get(usize::from(wa_id))
                    && let Ok(wa_raw) = sdat.file_data(wa_info.file_id)
                    && let Ok(swar) = Swar::parse(wa_raw)
                {
                    for swav in swar.waves() {
                        self.waves.push(decode_swav(swav));
                    }
                }
            }
            if let Ok(bank_raw) = sdat.file_data(bank_info.file_id)
                && let Ok(sbnk) = Sbnk::parse(bank_raw)
            {
                for inst in sbnk.instruments() {
                    self.instruments
                        .push(inst.and_then(|rec| parse_instrument(rec, archive_base)));
                }
            }
        }
        self.active_sseq_id = Some(seq_index as u16);
        self.active_sbnk_id = Some(seq_info.bank_id);
        self.player = Some(SseqPlayer::new(sseq.bytecode().to_vec()));
        self.tick_accumulator = 0.0;
        true
    }

    pub fn render_interleaved(&mut self, output: &mut [f32]) {
        let frames = output.len() / 2;
        let sr_f64 = f64::from(self.sample_rate);
        let sr_f32 = self.sample_rate as f32;
        for frame in 0..frames {
            let bpm = f64::from(self.player.as_ref().map_or(120, SseqPlayer::tempo_bpm));
            let ticks_per_sec = (bpm * 48.0) / 60.0;
            let samples_per_tick = (sr_f64 / ticks_per_sec).max(1.0);
            self.tick_accumulator += 1.0;
            if self.tick_accumulator >= samples_per_tick {
                self.tick_accumulator -= samples_per_tick;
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
                            let dur =
                                ((f64::from(duration_ticks) * samples_per_tick) as u32).max(1);
                            self.trigger_note(track, note, velocity, dur, program, control);
                        }
                        SeqEvent::ControlUpdate(ctrl) => self.apply_track_control(ctrl),
                        SeqEvent::Tempo(_) => {}
                    }
                }
                self.events_scratch = events;
            }
            let mut left = 0.0f32;
            let mut right = 0.0f32;
            for ch in &mut self.channels {
                let (l, r) = ch.render_sample(&self.waves, sr_f32, self.quality);
                left += l;
                right += r;
            }
            let scaled_l = left * 0.32;
            let scaled_r = right * 0.32;
            if self.quality == AudioQuality::Classic {
                output[frame * 2] = scaled_l.clamp(-1.0, 1.0);
                output[frame * 2 + 1] = scaled_r.clamp(-1.0, 1.0);
            } else {
                output[frame * 2] = soft_limit(scaled_l);
                output[frame * 2 + 1] = soft_limit(scaled_r);
            }
        }
    }

    pub fn metrics(&self) -> AudioMetrics {
        AudioMetrics {
            active_sseq_id: self.active_sseq_id,
            active_sbnk_id: self.active_sbnk_id,
            active_channels: self.channels.iter().filter(|c| c.active).count(),
            sample_rate: self.sample_rate,
            underruns: self.underruns,
            quality: self.quality,
        }
    }

    pub fn record_underrun(&mut self) {
        self.underruns = self.underruns.saturating_add(1);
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
            .instruments
            .get(usize::from(program))
            .and_then(Option::as_ref)
            .and_then(|inst| inst.resolve(note));
        let sr = self.sample_rate as f32;
        let (source, env, inst_pan) = match patch {
            Some(i) if i.record_type == 2 => (
                VoiceSource::Psg {
                    osc: PsgOsc::new((i.wave_index & 7) as u8),
                    base_freq_hz: midi_note_to_hz(note),
                },
                AdsrEnvelope::from_ds(i.attack, i.decay, i.sustain, i.release, sr),
                i.pan,
            ),
            Some(i) if i.record_type == 3 => (
                VoiceSource::Noise {
                    lfsr: NoiseLfsr::new(),
                },
                AdsrEnvelope::from_ds(i.attack, i.decay, i.sustain, i.release, sr),
                i.pan,
            ),
            Some(i) if i.wave_index < self.waves.len() => {
                let wave_rate = f64::from(self.waves[i.wave_index].sample_rate);
                let semitones = f64::from(note) - f64::from(i.base_key);
                let freq_ratio = pow2_f64(semitones / 12.0);
                (
                    VoiceSource::Wave {
                        wave_index: i.wave_index,
                        pos: 0.0,
                        base_step: (wave_rate * freq_ratio) / f64::from(self.sample_rate),
                    },
                    AdsrEnvelope::from_ds(i.attack, i.decay, i.sustain, i.release, sr),
                    i.pan,
                )
            }
            _ => (
                VoiceSource::Psg {
                    osc: PsgOsc::new(3),
                    base_freq_hz: midi_note_to_hz(note),
                },
                AdsrEnvelope::from_ds(120, 110, 96, 100, sr),
                64,
            ),
        };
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

fn parse_note_patch(record_type: u8, data: &[u8], archive_base: [usize; 4]) -> Option<NotePatch> {
    if data.len() < 10 {
        return None;
    }
    let swav_id = read_u16(data, 0);
    let swar_slot = usize::from(read_u16(data, 2)) & 3;
    Some(NotePatch {
        record_type,
        wave_index: archive_base[swar_slot] + usize::from(swav_id),
        base_key: data[4],
        attack: data[5],
        decay: data[6],
        sustain: data[7],
        release: data[8],
        pan: data[9],
    })
}

fn parse_instrument(
    rec: InstrumentRecord<'_>,
    archive_base: [usize; 4],
) -> Option<LoadedInstrument> {
    match rec.record_type {
        1..=4 => {
            parse_note_patch(rec.record_type, rec.data, archive_base).map(LoadedInstrument::Single)
        }
        16 => {
            let low = *rec.data.first()?;
            let high = *rec.data.get(1)?;
            if high < low {
                return None;
            }
            let count = usize::from(high - low) + 1;
            let mut entries = Vec::with_capacity(count);
            for i in 0..count {
                let off = 2 + i * 12;
                let sub_type = *rec.data.get(off)?;
                let payload = rec.data.get(off + 2..off + 12)?;
                if let Some(patch) = parse_note_patch(sub_type, payload, archive_base) {
                    entries.push(patch);
                }
            }
            Some(LoadedInstrument::DrumSet {
                low_note: low,
                high_note: high,
                entries,
            })
        }
        17 => {
            if rec.data.len() < 8 {
                return None;
            }
            let mut regions = [0u8; 8];
            regions.copy_from_slice(&rec.data[..8]);
            let count = regions.iter().take_while(|&&r| r != 0).count();
            let mut entries = Vec::with_capacity(count);
            for i in 0..count {
                let off = 8 + i * 12;
                let sub_type = *rec.data.get(off)?;
                let payload = rec.data.get(off + 2..off + 12)?;
                if let Some(patch) = parse_note_patch(sub_type, payload, archive_base) {
                    entries.push(patch);
                }
            }
            Some(LoadedInstrument::KeySplit { regions, entries })
        }
        _ => None,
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

fn read_u16(slice: &[u8], offset: usize) -> u16 {
    slice
        .get(offset..offset + 2)
        .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}
