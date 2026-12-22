use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use crate::driver::{LOUDEST, SEQUENCE_PLAYERS};
use crate::prepared::PreparedSequence;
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioCommand {
    Play(Arc<PreparedSequence>),
    SetQuality(AudioQuality),
    SetMasterVolume(MasterVolume),
    StopAll,
    Stop { player: u8, frames: u16 },
    Pause { player: u8, paused: bool },
    Fade { player: u8, volume: u8, frames: u16 },
}

impl AudioCommand {
    pub fn into_parts(self) -> (u8, Vec<u8>) {
        match self {
            Self::Play(sequence) => (TAG_PLAY, Arc::unwrap_or_clone(sequence).into_bytes()),
            Self::SetQuality(quality) => (TAG_SET_QUALITY, vec![quality_code(quality)]),
            Self::SetMasterVolume(volume) => (TAG_SET_MASTER_VOLUME, vec![volume.step()]),
            Self::StopAll => (TAG_STOP_ALL, Vec::new()),
            Self::Stop { player, frames } => {
                let [low, high] = frames.to_le_bytes();
                (TAG_STOP, vec![player, low, high])
            }
            Self::Pause { player, paused } => (TAG_PAUSE, vec![player, u8::from(paused)]),
            Self::Fade {
                player,
                volume,
                frames,
            } => {
                let [low, high] = frames.to_le_bytes();
                (TAG_FADE, vec![player, volume, low, high])
            }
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
            _ => return None,
        };
        command.is_in_range().then_some(command)
    }

    pub const fn is_in_range(&self) -> bool {
        match *self {
            Self::Play(_) | Self::SetQuality(_) | Self::SetMasterVolume(_) | Self::StopAll => true,
            Self::Stop { player, .. } | Self::Pause { player, .. } => player < SEQUENCE_PLAYERS,
            Self::Fade { player, volume, .. } => player < SEQUENCE_PLAYERS && volume <= LOUDEST,
        }
    }
}
