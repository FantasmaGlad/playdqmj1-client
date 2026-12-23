use alloc::boxed::Box;
use core::fmt;

use playdqmj1_core::formats::staging::look::LOOK_POSTURES;
use playdqmj1_core::sim::MAX_SLOTS;

use crate::moment::Posture;

pub const EFFECT_FILES: usize = 512;
pub const MAX_FRAMES: u16 = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LengthError {
    UnknownSlot { slot: u8 },
    UnknownFile { file: u16 },
    OutOfRange { frames: u16 },
}

impl fmt::Display for LengthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownSlot { slot } => write!(f, "a battle has no slot {slot}"),
            Self::UnknownFile { file } => {
                write!(f, "effect file {file} is not below {EFFECT_FILES}")
            }
            Self::OutOfRange { frames } => {
                write!(f, "{frames} frames are not between 1 and {MAX_FRAMES}")
            }
        }
    }
}

impl core::error::Error for LengthError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lengths {
    postures: [[u16; LOOK_POSTURES]; MAX_SLOTS],
    effects: Box<[u16]>,
}

impl Default for Lengths {
    fn default() -> Self {
        Self {
            postures: [[0; LOOK_POSTURES]; MAX_SLOTS],
            effects: Box::new([0; EFFECT_FILES]),
        }
    }
}

impl Lengths {
    pub fn set_posture(
        &mut self,
        slot: u8,
        posture: Posture,
        frames: u16,
    ) -> Result<(), LengthError> {
        let frames = checked(frames)?;
        let postures = self.postures.get_mut(usize::from(slot));
        let postures = postures.ok_or(LengthError::UnknownSlot { slot })?;
        postures[posture.index()] = frames;
        Ok(())
    }

    pub fn set_effect(&mut self, file: u16, frames: u16) -> Result<(), LengthError> {
        let frames = checked(frames)?;
        let length = self.effects.get_mut(usize::from(file));
        *length.ok_or(LengthError::UnknownFile { file })? = frames;
        Ok(())
    }

    pub fn posture(&self, slot: u8, posture: Posture) -> Option<u16> {
        let frames = self.postures.get(usize::from(slot))?[posture.index()];
        Some(frames).filter(|&frames| frames != 0)
    }

    pub fn effect(&self, file: u16) -> Option<u16> {
        let frames = *self.effects.get(usize::from(file))?;
        Some(frames).filter(|&frames| frames != 0)
    }
}

fn checked(frames: u16) -> Result<u16, LengthError> {
    if (1..=MAX_FRAMES).contains(&frames) {
        Ok(frames)
    } else {
        Err(LengthError::OutOfRange { frames })
    }
}
