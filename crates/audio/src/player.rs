use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use crate::channel::AudioQuality;
use crate::mixer::DsSynth;
use crate::output::OutputReport;
use crate::prepared::PreparedSequence;
use crate::report::{PlayerReport, quality_code, quality_of};
use crate::volume::{MasterVolume, VolumeRamp};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioCommand {
    Play(Arc<PreparedSequence>),
    SetQuality(AudioQuality),
    SetMasterVolume(MasterVolume),
}

const TAG_PLAY: u8 = 2;
const TAG_SET_QUALITY: u8 = 3;
const TAG_SET_MASTER_VOLUME: u8 = 4;

impl AudioCommand {
    pub fn into_parts(self) -> (u8, Vec<u8>) {
        match self {
            Self::Play(sequence) => (TAG_PLAY, Arc::unwrap_or_clone(sequence).into_bytes()),
            Self::SetQuality(quality) => (TAG_SET_QUALITY, vec![quality_code(quality)]),
            Self::SetMasterVolume(volume) => (TAG_SET_MASTER_VOLUME, vec![volume.step()]),
        }
    }

    pub fn from_parts(tag: u8, payload: Vec<u8>) -> Option<Self> {
        match (tag, payload.as_slice()) {
            (TAG_PLAY, _) => PreparedSequence::from_bytes(payload)
                .map(Arc::new)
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
    volume: VolumeRamp,
    started: bool,
}

impl AudioPlayer {
    pub fn new(sample_rate: u32) -> Self {
        let synth = DsSynth::new(sample_rate);
        Self {
            volume: VolumeRamp::new(synth.sample_rate()),
            synth,
            started: false,
        }
    }

    pub const fn sample_rate(&self) -> u32 {
        self.synth.sample_rate()
    }

    pub fn apply(&mut self, command: AudioCommand) -> Option<Arc<PreparedSequence>> {
        match command {
            AudioCommand::Play(sequence) => {
                self.started = true;
                return self.synth.play(sequence);
            }
            AudioCommand::SetQuality(quality) => self.synth.set_quality(quality),
            AudioCommand::SetMasterVolume(volume) => self.set_volume(volume),
        }
        None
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
            rejected_commands: 0,
            output: OutputReport::default(),
        }
    }
}
