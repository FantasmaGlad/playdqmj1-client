use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::command::AudioCommand;
use crate::prepared::PreparedSequence;

const MUSIC_PLAYERS: usize = 3;

#[derive(Debug, Clone)]
struct Playing {
    sequence: Arc<PreparedSequence>,
    volume: Option<u8>,
    paused: bool,
}

impl Playing {
    fn player(&self) -> u8 {
        self.sequence.summary().player
    }

    fn commands(&self) -> impl Iterator<Item = AudioCommand> {
        let player = self.player();
        let fade = self.volume.map(|volume| AudioCommand::Fade {
            player,
            volume,
            frames: 0,
        });
        let paused = true;
        let pause = self
            .paused
            .then_some(AudioCommand::Pause { player, paused });
        let play = AudioCommand::Play(Arc::clone(&self.sequence));
        [Some(play), fade, pause].into_iter().flatten()
    }
}

#[derive(Debug, Default)]
pub struct CommandMemory {
    quality: Option<AudioCommand>,
    volume: Option<AudioCommand>,
    playing: [Option<Playing>; MUSIC_PLAYERS + 1],
}

impl CommandMemory {
    pub fn remember(&mut self, command: &AudioCommand) {
        match command {
            AudioCommand::SetQuality(_) => self.quality = Some(command.clone()),
            AudioCommand::SetMasterVolume(_) => self.volume = Some(command.clone()),
            AudioCommand::Play(sequence) => {
                let player = usize::from(sequence.summary().player);
                self.playing[player.min(MUSIC_PLAYERS)] = Some(Playing {
                    sequence: Arc::clone(sequence),
                    volume: None,
                    paused: false,
                });
            }
            AudioCommand::StopAll => self.playing = Default::default(),
            AudioCommand::Stop { player, .. } => {
                let stopped = |playing: &mut Playing| playing.player() == *player;
                for playing in &mut self.playing {
                    playing.take_if(stopped);
                }
            }
            AudioCommand::Pause { player, paused } => {
                if let Some(playing) = self.on_player(*player) {
                    playing.paused = *paused;
                }
            }
            AudioCommand::Fade { player, volume, .. } => {
                if let Some(playing) = self.on_player(*player) {
                    playing.volume = Some(*volume);
                }
            }
        }
    }

    fn on_player(&mut self, player: u8) -> Option<&mut Playing> {
        let mut playing = self.playing.iter_mut().flatten();
        playing.find(|playing| playing.player() == player)
    }

    pub fn replay(&self) -> impl Iterator<Item = AudioCommand> {
        let settings = [&self.quality, &self.volume].into_iter().flatten().cloned();
        let playing = self.playing.iter().flatten().flat_map(Playing::commands);
        settings.chain(playing).collect::<Vec<_>>().into_iter()
    }
}
