use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::command::AudioCommand;
use crate::driver::STREAM_PLAYERS;
use crate::prepared::{PreparedSequence, PreparedStream};
use crate::report::PlayerReport;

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

    fn refuses(&self, sequence: &PreparedSequence) -> bool {
        let (held, asked) = (self.sequence.summary(), sequence.summary());
        asked.player == held.player && asked.player_priority < held.player_priority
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
    fn player(&self) -> u8 {
        self.stream.head().player
    }

    fn refuses(&self, stream: &PreparedStream) -> bool {
        stream.head().priority < self.stream.head().priority
    }

    fn ends(&self) -> bool {
        self.stream.head().loop_start.is_none()
    }

    fn commands(&self) -> impl Iterator<Item = AudioCommand> {
        let player = self.player();
        let fade = self.volume.map(|volume| AudioCommand::FadeStream {
            player,
            volume,
            frames: 0,
        });
        let play = AudioCommand::PlayStream(Arc::clone(&self.stream));
        [Some(play), fade].into_iter().flatten()
    }
}

const fn is_silent(players: u32, player: u8) -> bool {
    players >> (player & 31) & 1 == 0
}

#[derive(Debug, Default)]
pub struct CommandMemory {
    quality: Option<AudioCommand>,
    volume: Option<AudioCommand>,
    playing: [Option<Playing>; MUSIC_PLAYERS + 1],
    streaming: [Option<Streaming>; STREAM_PLAYERS as usize],
    sent: u32,
}

impl CommandMemory {
    pub fn remember(&mut self, command: &AudioCommand) {
        self.sent = self.sent.wrapping_add(1);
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
        let playing = &mut self.playing[player.min(MUSIC_PLAYERS)];
        if !playing.as_ref().is_some_and(|held| held.refuses(sequence)) {
            *playing = Some(Playing {
                sequence: Arc::clone(sequence),
                volume: None,
                paused: false,
            });
        }
    }

    fn remember_stream(&mut self, stream: &Arc<PreparedStream>) {
        let streaming = &mut self.streaming[usize::from(stream.head().player)];
        if !streaming.as_ref().is_some_and(|held| held.refuses(stream)) {
            *streaming = Some(Streaming {
                stream: Arc::clone(stream),
                volume: None,
            });
        }
    }

    fn on_player(&mut self, player: u8) -> Option<&mut Playing> {
        let mut playing = self.playing.iter_mut().flatten();
        playing.find(|playing| playing.player() == player)
    }

    pub fn forget_ended(&mut self, report: &PlayerReport) {
        let settled = report.applied_commands == self.sent;
        let Some(metrics) = report.metrics.filter(|_| settled) else {
            return;
        };
        for playing in &mut self.playing {
            playing.take_if(|held| is_silent(metrics.sequence_players, held.player()));
        }
        for streaming in &mut self.streaming {
            streaming.take_if(|held| is_silent(metrics.stream_players, held.player()));
        }
    }

    pub fn replay(&mut self) -> impl Iterator<Item = AudioCommand> + use<> {
        for streaming in &mut self.streaming {
            streaming.take_if(|held| held.ends());
        }
        let settings = [&self.quality, &self.volume].into_iter().flatten().cloned();
        let playing = self.playing.iter().flatten().flat_map(Playing::commands);
        let streaming = self.streaming.iter().flatten();
        let streaming = streaming.flat_map(Streaming::commands);
        let commands: Vec<_> = settings.chain(playing).chain(streaming).collect();
        self.sent = commands.len() as u32;
        commands.into_iter()
    }
}
