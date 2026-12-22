use alloc::sync::Arc;

use crate::prepared::{PreparedSequence, PreparedStream, Span};

const SEQUENCE_SLOTS: usize = 33;
const STREAM_SLOTS: usize = 17;
const FIRST_STREAM_SLOT: u8 = SEQUENCE_SLOTS as u8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaveRef {
    pub slot: u8,
    pub index: u16,
}

#[derive(Debug)]
struct Shelf<T, const SLOTS: usize> {
    first: u8,
    sounds: [Option<Arc<T>>; SLOTS],
}

impl<T, const SLOTS: usize> Shelf<T, SLOTS> {
    const fn starting_at(first: u8) -> Self {
        Self {
            first,
            sounds: [const { None }; SLOTS],
        }
    }

    fn get(&self, slot: u8) -> Option<&T> {
        let rank = slot.checked_sub(self.first)?;
        self.sounds.get(usize::from(rank))?.as_deref()
    }

    fn insert(&mut self, sound: Arc<T>) -> Option<u8> {
        let mut places = (self.first..).zip(&mut self.sounds);
        let (slot, place) = places.find(|(_, place)| place.is_none())?;
        *place = Some(sound);
        Some(slot)
    }

    fn remove_unless(&mut self, in_use: impl Fn(u8) -> bool) -> Option<Arc<T>> {
        let mut held = (self.first..).zip(&mut self.sounds);
        let (_, sound) = held.find(|(slot, sound)| sound.is_some() && !in_use(*slot))?;
        sound.take()
    }
}

#[derive(Debug)]
pub struct Sounds {
    sequences: Shelf<PreparedSequence, SEQUENCE_SLOTS>,
    streams: Shelf<PreparedStream, STREAM_SLOTS>,
}

impl Default for Sounds {
    fn default() -> Self {
        Self::new()
    }
}

impl Sounds {
    pub const fn new() -> Self {
        Self {
            sequences: Shelf::starting_at(0),
            streams: Shelf::starting_at(FIRST_STREAM_SLOT),
        }
    }

    pub fn sequence(&self, slot: u8) -> Option<&PreparedSequence> {
        self.sequences.get(slot)
    }

    pub fn span(&self, at: WaveRef) -> Option<Span> {
        match self.streams.get(at.slot) {
            Some(stream) => stream.span(at.index),
            None => Some(self.sequence(at.slot)?.wave(at.index)?.span()),
        }
    }

    pub fn samples(&self, slot: u8) -> &[[u8; 2]] {
        match self.streams.get(slot) {
            Some(stream) => stream.samples(),
            None => self.sequence(slot).map_or(&[], PreparedSequence::samples),
        }
    }

    pub fn insert(&mut self, sequence: Arc<PreparedSequence>) -> Option<u8> {
        self.sequences.insert(sequence)
    }

    pub fn insert_stream(&mut self, stream: Arc<PreparedStream>) -> Option<u8> {
        self.streams.insert(stream)
    }

    pub fn take_sequence_unless(
        &mut self,
        in_use: impl Fn(u8) -> bool,
    ) -> Option<Arc<PreparedSequence>> {
        self.sequences.remove_unless(in_use)
    }

    pub fn take_stream_unless(
        &mut self,
        in_use: impl Fn(u8) -> bool,
    ) -> Option<Arc<PreparedStream>> {
        self.streams.remove_unless(in_use)
    }
}
