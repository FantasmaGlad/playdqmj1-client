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

trait Ranked {
    fn player(&self) -> u8;
    fn priority(&self) -> u8;
}

impl Ranked for Playing {
    fn player(&self) -> u8 {
        self.sequence.summary().player
    }

    fn priority(&self) -> u8 {
        self.sequence.summary().player_priority
    }
}

impl Ranked for Streaming {
    fn player(&self) -> u8 {
        self.stream.head().player
    }

    fn priority(&self) -> u8 {
        self.stream.head().priority
    }
}

#[derive(Debug)]
struct Claims<T>(Vec<T>);

impl<T> Default for Claims<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T: Ranked> Claims<T> {
    fn add(&mut self, sound: T) {
        let outranks =
            |held: &T| held.player() == sound.player() && held.priority() > sound.priority();
        self.0.retain(outranks);
        self.0.push(sound);
    }

    fn settle(&mut self, players: u32, priorities: &[u8]) {
        self.0.retain(|claim| {
            let player = claim.player();
            let held = priorities.get(usize::from(player)).copied();
            !is_silent(players, player) && held == Some(claim.priority())
        });
    }

    fn first(&self) -> Option<&T> {
        self.0.first()
    }
}

const fn is_silent(players: u32, player: u8) -> bool {
    players >> (player & 31) & 1 == 0
}

#[derive(Debug, Default)]
pub struct CommandMemory {
    quality: Option<AudioCommand>,
    volume: Option<AudioCommand>,
    playing: [Claims<Playing>; MUSIC_PLAYERS + 1],
    streaming: [Claims<Streaming>; STREAM_PLAYERS as usize],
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
                for claims in &mut self.playing {
                    claims.0.retain(|playing| playing.player() != *player);
                }
            }
            AudioCommand::Pause { player, paused } => {
                for playing in self.on_player(*player) {
                    playing.paused = *paused;
                }
            }
            AudioCommand::Fade { player, volume, .. } => {
                for playing in self.on_player(*player) {
                    playing.volume = Some(*volume);
                }
            }
            AudioCommand::PlayStream(stream) => self.remember_stream(stream),
            AudioCommand::StopStream { player, .. } => {
                if let Some(claims) = self.streaming.get_mut(usize::from(*player)) {
                    *claims = Claims::default();
                }
            }
            AudioCommand::FadeStream { player, volume, .. } => {
                let claims = self.streaming.get_mut(usize::from(*player));
                for streaming in claims.into_iter().flat_map(|claims| &mut claims.0) {
                    streaming.volume = Some(*volume);
                }
            }
        }
    }

    fn remember_sequence(&mut self, sequence: &Arc<PreparedSequence>) {
        let player = usize::from(sequence.summary().player);
        self.playing[player.min(MUSIC_PLAYERS)].add(Playing {
            sequence: Arc::clone(sequence),
            volume: None,
            paused: false,
        });
    }

    fn remember_stream(&mut self, stream: &Arc<PreparedStream>) {
        self.streaming[usize::from(stream.head().player)].add(Streaming {
            stream: Arc::clone(stream),
            volume: None,
        });
    }

    fn on_player(&mut self, player: u8) -> impl Iterator<Item = &mut Playing> {
        let playing = self.playing.iter_mut().flat_map(|claims| &mut claims.0);
        playing.filter(move |playing| playing.player() == player)
    }

    pub fn forget_ended(&mut self, report: &PlayerReport) {
        let settled = report.applied_commands == self.sent;
        let Some(metrics) = report.metrics.filter(|_| settled) else {
            return;
        };
        for claims in &mut self.playing {
            claims.settle(metrics.sequence_players, &metrics.sequence_priorities);
        }
        for claims in &mut self.streaming {
            claims.settle(metrics.stream_players, &metrics.stream_priorities);
        }
    }

    pub fn replay(&mut self) -> impl Iterator<Item = AudioCommand> + use<> {
        for claims in &mut self.playing {
            claims.0.truncate(1);
        }
        for claims in &mut self.streaming {
            claims.0.truncate(1);
            claims.0.retain(|streaming| !streaming.ends());
        }
        let settings = [&self.quality, &self.volume].into_iter().flatten().cloned();
        let playing = self.playing.iter().filter_map(Claims::first);
        let playing = playing.flat_map(Playing::commands);
        let streaming = self.streaming.iter().filter_map(Claims::first);
        let streaming = streaming.flat_map(Streaming::commands);
        let commands: Vec<_> = settings.chain(playing).chain(streaming).collect();
        self.sent = commands.len() as u32;
        commands.into_iter()
    }
}
