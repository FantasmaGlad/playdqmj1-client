use alloc::sync::Arc;

use crate::command::AudioCommand;
use crate::output::OutputReport;
use crate::prepared::PreparedSequence;
use crate::report::PlayerReport;
use crate::synth::Synth;
use crate::volume::{MasterVolume, VolumeRamp};

#[derive(Debug)]
pub struct AudioPlayer {
    synth: Synth,
    volume: VolumeRamp,
    started: bool,
    refused: u32,
}

impl AudioPlayer {
    pub fn new(sample_rate: u32) -> Self {
        let synth = Synth::new(sample_rate);
        Self {
            volume: VolumeRamp::new(synth.sample_rate()),
            synth,
            started: false,
            refused: 0,
        }
    }

    pub const fn sample_rate(&self) -> u32 {
        self.synth.sample_rate()
    }

    pub fn apply(&mut self, command: AudioCommand) -> Option<Arc<PreparedSequence>> {
        if !command.is_in_range() {
            self.refused = self.refused.saturating_add(1);
            return None;
        }
        match command {
            AudioCommand::Play(sequence) => {
                self.started = true;
                if let Err(refused) = self.synth.play(sequence) {
                    self.refused = self.refused.saturating_add(1);
                    return Some(refused);
                }
            }
            AudioCommand::SetQuality(quality) => self.synth.set_quality(quality),
            AudioCommand::SetMasterVolume(volume) => self.set_volume(volume),
            AudioCommand::StopAll => self.synth.stop_all(),
            AudioCommand::Stop { player, frames } => self.synth.stop(player, frames),
            AudioCommand::Pause { player, paused } => self.synth.pause(player, paused),
            AudioCommand::Fade {
                player,
                volume,
                frames,
            } => self.synth.fade(player, volume, frames),
        }
        self.take_retired()
    }

    pub fn take_retired(&mut self) -> Option<Arc<PreparedSequence>> {
        self.synth.take_retired()
    }

    fn set_volume(&mut self, volume: MasterVolume) {
        if self.started {
            self.volume.ramp_to(volume);
        } else {
            self.volume.jump_to(volume);
        }
    }

    pub fn render(&mut self, out: &mut [f32]) {
        self.synth.render(out.as_chunks_mut().0);
        self.volume.process(out);
    }

    pub fn report(&self) -> PlayerReport {
        PlayerReport {
            metrics: Some(self.synth.metrics()),
            master_volume: Some(self.volume.volume()),
            rejected_commands: self.refused.saturating_add(self.synth.halted_sequences()),
            output: OutputReport::default(),
        }
    }
}
