use alloc::sync::Arc;

use crate::command::AudioCommand;
use crate::descent::Descent;
use crate::driver::Registers;
use crate::output::OutputReport;
use crate::prepared::PreparedSequence;
use crate::report::PlayerReport;
use crate::synth::{Retired, Synth};
use crate::volume::{MasterVolume, VolumeRamp};

#[derive(Debug)]
pub struct AudioPlayer {
    synth: Synth,
    volume: VolumeRamp,
    descent: Descent,
    started: bool,
    applied: u32,
    refused: u32,
}

impl AudioPlayer {
    pub fn new(sample_rate: u32) -> Self {
        let synth = Synth::new(sample_rate);
        Self {
            volume: VolumeRamp::new(synth.sample_rate()),
            descent: Descent::new(synth.sample_rate()),
            synth,
            started: false,
            applied: 0,
            refused: 0,
        }
    }

    pub const fn sample_rate(&self) -> u32 {
        self.synth.sample_rate()
    }

    pub const fn registers(&self) -> &Registers {
        self.synth.registers()
    }

    pub fn apply(&mut self, command: AudioCommand) -> Option<Arc<PreparedSequence>> {
        self.applied = self.applied.wrapping_add(1);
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
            AudioCommand::StopAll => {
                self.synth.stop_all();
                self.volume.jump_to(self.volume.volume());
                self.descent.start();
                self.started = false;
            }
            AudioCommand::Stop { player, frames } => self.synth.stop(player, frames),
            AudioCommand::Pause { player, paused } => self.synth.pause(player, paused),
            AudioCommand::Fade {
                player,
                volume,
                frames,
            } => self.synth.fade(player, volume, frames),
            AudioCommand::PlayStream(stream) => {
                self.started = true;
                if !self.synth.play_stream(&stream) {
                    self.refused = self.refused.saturating_add(1);
                }
            }
            AudioCommand::StopStream { player, frames } => self.synth.stop_stream(player, frames),
            AudioCommand::FadeStream {
                player,
                volume,
                frames,
            } => self.synth.fade_stream(player, volume, frames),
        }
        self.synth.take_retired_sequence()
    }

    pub fn take_retired(&mut self) -> Option<Retired> {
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
        self.descent.process(out.as_chunks_mut().0);
    }

    pub fn report(&self) -> PlayerReport {
        PlayerReport {
            metrics: Some(self.synth.metrics()),
            master_volume: Some(self.volume.volume()),
            applied_commands: self.applied,
            rejected_commands: self.refused.saturating_add(self.synth.halted_sequences()),
            output: OutputReport::default(),
        }
    }
}
