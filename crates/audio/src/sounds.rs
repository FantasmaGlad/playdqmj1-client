use alloc::sync::Arc;

use crate::prepared::{PreparedSequence, Wave};

pub const SEQUENCE_SLOTS: usize = 33;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaveRef {
    pub slot: u8,
    pub index: u16,
}

#[derive(Debug)]
pub struct Sounds {
    sequences: [Option<Arc<PreparedSequence>>; SEQUENCE_SLOTS],
}

impl Default for Sounds {
    fn default() -> Self {
        Self::new()
    }
}

impl Sounds {
    pub const fn new() -> Self {
        Self {
            sequences: [const { None }; SEQUENCE_SLOTS],
        }
    }

    pub fn sequence(&self, slot: u8) -> Option<&PreparedSequence> {
        self.sequences.get(usize::from(slot))?.as_deref()
    }

    pub fn wave(&self, at: WaveRef) -> Option<Wave> {
        self.sequence(at.slot)?.wave(at.index)
    }

    pub fn samples(&self, slot: u8) -> &[[u8; 2]] {
        self.sequence(slot).map_or(&[], PreparedSequence::samples)
    }

    pub fn insert(&mut self, sequence: Arc<PreparedSequence>) -> Option<u8> {
        let slot = self.sequences.iter().position(Option::is_none)?;
        self.sequences[slot] = Some(sequence);
        u8::try_from(slot).ok()
    }

    pub fn remove(&mut self, slot: u8) -> Option<Arc<PreparedSequence>> {
        self.sequences.get_mut(usize::from(slot))?.take()
    }
}
