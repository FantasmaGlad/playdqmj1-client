use alloc::vec;
use alloc::vec::Vec;
use core::num::TryFromIntError;

use playdqmj1_core::formats::audio::Sdat;

use crate::channel::AudioQuality;
use crate::mixer::{AudioMetrics, DsSynth};
use crate::volume::{MasterVolume, VolumeRamp};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioCommand {
    LoadSdat(Vec<u8>),
    Play(usize),
    SetQuality(AudioQuality),
    SetMasterVolume(MasterVolume),
}

pub const TAG_LOAD_SDAT: u8 = 1;
const TAG_PLAY: u8 = 2;
const TAG_SET_QUALITY: u8 = 3;
const TAG_SET_MASTER_VOLUME: u8 = 4;
const NO_ID: u32 = u32::MAX;
pub const REPORT_WORDS: usize = 10;

const fn quality_code(quality: AudioQuality) -> u8 {
    match quality {
        AudioQuality::Classic => 0,
        AudioQuality::High => 1,
        AudioQuality::Ultra => 2,
    }
}

const fn quality_of(code: u32) -> Option<AudioQuality> {
    match code {
        0 => Some(AudioQuality::Classic),
        1 => Some(AudioQuality::High),
        2 => Some(AudioQuality::Ultra),
        _ => None,
    }
}

impl AudioCommand {
    pub fn into_parts(self) -> (u8, Vec<u8>) {
        match self {
            Self::LoadSdat(bytes) => (TAG_LOAD_SDAT, bytes),
            Self::Play(index) => (
                TAG_PLAY,
                u32::try_from(index).unwrap_or(NO_ID).to_le_bytes().to_vec(),
            ),
            Self::SetQuality(quality) => (TAG_SET_QUALITY, vec![quality_code(quality)]),
            Self::SetMasterVolume(volume) => (TAG_SET_MASTER_VOLUME, vec![volume.step()]),
        }
    }

    pub fn from_parts(tag: u8, payload: Vec<u8>) -> Option<Self> {
        match (tag, payload.as_slice()) {
            (TAG_LOAD_SDAT, _) => Some(Self::LoadSdat(payload)),
            (TAG_PLAY, &[a, b, c, d]) => usize::try_from(u32::from_le_bytes([a, b, c, d]))
                .ok()
                .map(Self::Play),
            (TAG_SET_QUALITY, &[code]) => quality_of(u32::from(code)).map(Self::SetQuality),
            (TAG_SET_MASTER_VOLUME, &[step]) => {
                MasterVolume::from_step(step).map(Self::SetMasterVolume)
            }
            _ => None,
        }
    }
}

fn id_word(id: Option<u16>) -> u32 {
    id.map_or(NO_ID, u32::from)
}

fn word_id(word: u32) -> Result<Option<u16>, TryFromIntError> {
    if word == NO_ID {
        return Ok(None);
    }
    u16::try_from(word).map(Some)
}

fn count_word(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerReport {
    pub metrics: Option<AudioMetrics>,
    pub rejected_commands: u32,
}

impl PlayerReport {
    pub fn to_words(&self) -> [u32; REPORT_WORDS] {
        let Some(m) = self.metrics else {
            return [0, NO_ID, NO_ID, 0, 0, 0, 0, 0, 0, self.rejected_commands];
        };
        [
            1,
            id_word(m.active_sseq_id),
            id_word(m.active_sbnk_id),
            count_word(m.active_channels),
            m.sample_rate,
            u32::from(quality_code(m.quality)),
            m.rejected_waves,
            m.rejected_instruments,
            m.missed_notes,
            self.rejected_commands,
        ]
    }

    pub fn from_words(words: &[u32]) -> Option<Self> {
        let &[
            present,
            sseq,
            sbnk,
            channels,
            rate,
            quality,
            waves,
            instruments,
            missed,
            rejected,
        ] = words
        else {
            return None;
        };
        let metrics = match present {
            0 => None,
            1 => Some(AudioMetrics {
                active_sseq_id: word_id(sseq).ok()?,
                active_sbnk_id: word_id(sbnk).ok()?,
                active_channels: usize::try_from(channels).ok()?,
                sample_rate: rate,
                quality: quality_of(quality)?,
                rejected_waves: waves,
                rejected_instruments: instruments,
                missed_notes: missed,
            }),
            _ => return None,
        };
        Some(Self {
            metrics,
            rejected_commands: rejected,
        })
    }
}

#[derive(Debug)]
pub struct AudioPlayer {
    synth: DsSynth,
    sdat: Option<Vec<u8>>,
    volume: VolumeRamp,
    started: bool,
    rejected_commands: u32,
}

impl AudioPlayer {
    pub fn new(sample_rate: u32) -> Self {
        let synth = DsSynth::new(sample_rate);
        Self {
            volume: VolumeRamp::new(synth.sample_rate()),
            synth,
            sdat: None,
            started: false,
            rejected_commands: 0,
        }
    }

    pub fn apply(&mut self, command: AudioCommand) {
        let accepted = match command {
            AudioCommand::LoadSdat(bytes) => {
                let valid = Sdat::parse(&bytes).is_ok();
                self.sdat = valid.then_some(bytes);
                valid
            }
            AudioCommand::Play(index) => self.play(index),
            AudioCommand::SetQuality(quality) => {
                self.synth.set_quality(quality);
                true
            }
            AudioCommand::SetMasterVolume(volume) => {
                self.set_volume(volume);
                true
            }
        };
        if !accepted {
            self.rejected_commands = self.rejected_commands.saturating_add(1);
        }
    }

    fn play(&mut self, index: usize) -> bool {
        let Some(bytes) = self.sdat.as_deref() else {
            return false;
        };
        let loaded =
            Sdat::parse(bytes).is_ok_and(|sdat| self.synth.load_sdat_sequence(&sdat, index));
        self.started |= loaded;
        loaded
    }

    fn set_volume(&mut self, volume: MasterVolume) {
        if self.started {
            self.volume.ramp_to(volume);
        } else {
            self.volume.jump_to(volume);
        }
    }

    pub fn render(&mut self, out: &mut [f32]) {
        self.synth.render_interleaved(out);
        self.volume.process(out);
    }

    pub fn report(&self) -> PlayerReport {
        PlayerReport {
            metrics: Some(self.synth.metrics()),
            rejected_commands: self.rejected_commands,
        }
    }
}
