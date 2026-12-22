use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::command::AudioCommand;
use crate::driver::STREAM_PLAYERS;
use crate::prepared::{PreparedSequence, PreparedStream};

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

#[derive(Debug, Clone)]
struct Streaming {
    stream: Arc<PreparedStream>,
    volume: Option<u8>,
}

impl Streaming {
    fn gives_way_to(&self, stream: &PreparedStream) -> bool {
        self.stream.head().priority <= stream.head().priority
    }

    fn commands(&self) -> impl Iterator<Item = AudioCommand> {
        let player = self.stream.head().player;
        let fade = self.volume.map(|volume| AudioCommand::FadeStream {
            player,
            volume,
            frames: 0,
        });
        let play = AudioCommand::PlayStream(Arc::clone(&self.stream));
        [Some(play), fade].into_iter().flatten()
    }
}

#[derive(Debug, Default)]
pub struct CommandMemory {
    quality: Option<AudioCommand>,
    volume: Option<AudioCommand>,
    playing: [Option<Playing>; MUSIC_PLAYERS + 1],
    streaming: [Option<Streaming>; STREAM_PLAYERS as usize],
}

impl CommandMemory {
    pub fn remember(&mut self, command: &AudioCommand) {
        match command {
            AudioCommand::SetQuality(_) => self.quality = Some(command.clone()),
            AudioCommand::SetMasterVolume(_) => self.volume = Some(command.clone()),
            AudioCommand::Play(sequence) => self.remember_sequence(sequence),
            AudioCommand::StopAll => {
                self.playing = Default::default();
                self.streaming = Default::default();
            }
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
            AudioCommand::PlayStream(stream) => self.remember_stream(stream),
            AudioCommand::StopStream { player, .. } => {
                if let Some(streaming) = self.streaming.get_mut(usize::from(*player)) {
                    *streaming = None;
                }
            }
            AudioCommand::FadeStream { player, volume, .. } => {
                let streaming = self.streaming.get_mut(usize::from(*player));
                if let Some(streaming) = streaming.and_then(Option::as_mut) {
                    streaming.volume = Some(*volume);
                }
            }
        }
    }

    fn remember_sequence(&mut self, sequence: &Arc<PreparedSequence>) {
        let player = usize::from(sequence.summary().player);
        self.playing[player.min(MUSIC_PLAYERS)] = Some(Playing {
            sequence: Arc::clone(sequence),
            volume: None,
            paused: false,
        });
    }

    fn remember_stream(&mut self, stream: &Arc<PreparedStream>) {
        let streaming = &mut self.streaming[usize::from(stream.head().player)];
        let free = streaming
            .as_ref()
            .is_none_or(|streaming| streaming.gives_way_to(stream));
        if free {
            let endless = stream.head().loop_start.is_some();
            *streaming = endless.then(|| Streaming {
                stream: Arc::clone(stream),
                volume: None,
            });
        }
    }

    fn on_player(&mut self, player: u8) -> Option<&mut Playing> {
        let mut playing = self.playing.iter_mut().flatten();
        playing.find(|playing| playing.player() == player)
    }

    pub fn replay(&self) -> impl Iterator<Item = AudioCommand> {
        let settings = [&self.quality, &self.volume].into_iter().flatten().cloned();
        let playing = self.playing.iter().flatten().flat_map(Playing::commands);
        let streaming = self.streaming.iter().flatten();
        let streaming = streaming.flat_map(Streaming::commands);
        let commands = settings.chain(playing).chain(streaming);
        commands.collect::<Vec<_>>().into_iter()
    }
}
