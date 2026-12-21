use alloc::vec;
use alloc::vec::Vec;

use playdqmj1_core::formats::audio::Sdat;

use crate::channel::AudioQuality;
use crate::mixer::DsSynth;
use crate::output::OutputReport;
use crate::report::{PlayerReport, quality_code, quality_of};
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

    pub const fn sample_rate(&self) -> u32 {
        self.synth.sample_rate()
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
            master_volume: Some(self.volume.volume()),
            rejected_commands: self.rejected_commands,
            output: OutputReport::default(),
        }
    }
}
