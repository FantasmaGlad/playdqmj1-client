use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use crate::driver::{LOUDEST, SEQUENCE_PLAYERS, STREAM_PLAYERS};
use crate::prepared::{PreparedSequence, PreparedStream};
use crate::quality::AudioQuality;
use crate::report::{quality_code, quality_of};
use crate::volume::MasterVolume;

const TAG_PLAY: u8 = 2;
const TAG_SET_QUALITY: u8 = 3;
const TAG_SET_MASTER_VOLUME: u8 = 4;
const TAG_STOP_ALL: u8 = 5;
const TAG_STOP: u8 = 6;
const TAG_PAUSE: u8 = 7;
const TAG_FADE: u8 = 8;
const TAG_PLAY_STREAM: u8 = 9;
const TAG_STOP_STREAM: u8 = 10;
const TAG_FADE_STREAM: u8 = 11;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioCommand {
    Play(Arc<PreparedSequence>),
    SetQuality(AudioQuality),
    SetMasterVolume(MasterVolume),
    StopAll,
    Stop { player: u8, frames: u16 },
    Pause { player: u8, paused: bool },
    Fade { player: u8, volume: u8, frames: u16 },
    PlayStream(Arc<PreparedStream>),
    StopStream { player: u8, frames: u16 },
    FadeStream { player: u8, volume: u8, frames: u16 },
}

fn timed(settings: &[u8], frames: u16) -> Vec<u8> {
    [settings, &frames.to_le_bytes()].concat()
}

impl AudioCommand {
    pub fn into_parts(self) -> (u8, Vec<u8>) {
        match self {
            Self::Play(sequence) => (TAG_PLAY, Arc::unwrap_or_clone(sequence).into_bytes()),
            Self::SetQuality(quality) => (TAG_SET_QUALITY, vec![quality_code(quality)]),
            Self::SetMasterVolume(volume) => (TAG_SET_MASTER_VOLUME, vec![volume.step()]),
            Self::StopAll => (TAG_STOP_ALL, Vec::new()),
            Self::Stop { player, frames } => (TAG_STOP, timed(&[player], frames)),
            Self::Pause { player, paused } => (TAG_PAUSE, vec![player, u8::from(paused)]),
            Self::Fade {
                player,
                volume,
                frames,
            } => (TAG_FADE, timed(&[player, volume], frames)),
            Self::PlayStream(stream) => {
                (TAG_PLAY_STREAM, Arc::unwrap_or_clone(stream).into_bytes())
            }
            Self::StopStream { player, frames } => (TAG_STOP_STREAM, timed(&[player], frames)),
            Self::FadeStream {
                player,
                volume,
                frames,
            } => (TAG_FADE_STREAM, timed(&[player, volume], frames)),
        }
    }

    pub fn from_parts(tag: u8, payload: Vec<u8>) -> Option<Self> {
        let command = match (tag, payload.as_slice()) {
            (TAG_PLAY, _) => Self::Play(Arc::new(PreparedSequence::from_bytes(payload)?)),
            (TAG_SET_QUALITY, &[code]) => Self::SetQuality(quality_of(u32::from(code))?),
            (TAG_SET_MASTER_VOLUME, &[step]) => {
                Self::SetMasterVolume(MasterVolume::from_step(step)?)
            }
            (TAG_STOP_ALL, &[]) => Self::StopAll,
            (TAG_STOP, &[player, low, high]) => Self::Stop {
                player,
                frames: u16::from_le_bytes([low, high]),
            },
            (TAG_PAUSE, &[player, paused @ 0..=1]) => Self::Pause {
                player,
                paused: paused != 0,
            },
            (TAG_FADE, &[player, volume, low, high]) => Self::Fade {
                player,
                volume,
                frames: u16::from_le_bytes([low, high]),
            },
            (TAG_PLAY_STREAM, _) => {
                Self::PlayStream(Arc::new(PreparedStream::from_bytes(payload)?))
            }
            (TAG_STOP_STREAM, &[player, low, high]) => Self::StopStream {
                player,
                frames: u16::from_le_bytes([low, high]),
            },
            (TAG_FADE_STREAM, &[player, volume, low, high]) => Self::FadeStream {
                player,
                volume,
                frames: u16::from_le_bytes([low, high]),
            },
            _ => return None,
        };
        command.is_in_range().then_some(command)
    }

    pub const fn is_in_range(&self) -> bool {
        match *self {
            Self::Play(_)
            | Self::SetQuality(_)
            | Self::SetMasterVolume(_)
            | Self::StopAll
            | Self::PlayStream(_) => true,
            Self::Stop { player, .. } | Self::Pause { player, .. } => player < SEQUENCE_PLAYERS,
            Self::Fade { player, volume, .. } => player < SEQUENCE_PLAYERS && volume <= LOUDEST,
            Self::StopStream { player, .. } => player < STREAM_PLAYERS,
            Self::FadeStream { player, volume, .. } => player < STREAM_PLAYERS && volume <= LOUDEST,
        }
    }
}
