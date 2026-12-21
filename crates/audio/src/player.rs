use alloc::vec::Vec;

use playdqmj1_core::formats::audio::Sdat;

use crate::channel::AudioQuality;
use crate::mixer::{AudioMetrics, DsSynth};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioCommand {
    LoadSdat(Vec<u8>),
    Play(usize),
    SetQuality(AudioQuality),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerReport {
    pub metrics: Option<AudioMetrics>,
    pub rejected_commands: u32,
}

#[derive(Debug)]
pub struct AudioPlayer {
    synth: DsSynth,
    sdat: Option<Vec<u8>>,
    rejected_commands: u32,
}

impl AudioPlayer {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            synth: DsSynth::new(sample_rate),
            sdat: None,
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
        };
        if !accepted {
            self.rejected_commands = self.rejected_commands.saturating_add(1);
        }
    }

    fn play(&mut self, index: usize) -> bool {
        let Some(bytes) = self.sdat.as_deref() else {
            return false;
        };
        Sdat::parse(bytes).is_ok_and(|sdat| self.synth.load_sdat_sequence(&sdat, index))
    }

    pub fn render(&mut self, out: &mut [f32]) {
        self.synth.render_interleaved(out);
    }

    pub fn report(&self) -> PlayerReport {
        PlayerReport {
            metrics: Some(self.synth.metrics()),
            rejected_commands: self.rejected_commands,
        }
    }
}
