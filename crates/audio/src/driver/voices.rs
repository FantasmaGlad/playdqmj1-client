use super::registers::{CHANNELS, RegisterWrite, Registers};
use super::track::{TRACKS, Track};
use super::voice::{Settings, Voice};

const SEARCH_ORDER: [u8; CHANNELS] = [4, 5, 6, 7, 2, 0, 3, 1, 8, 9, 10, 11, 14, 12, 15, 13];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reservation {
    pub voice: usize,
    pub was_held: bool,
}

#[derive(Debug, Clone)]
pub struct Voices {
    voices: [Voice; CHANNELS],
    locked: u16,
}

impl Voices {
    pub const fn new() -> Self {
        Self {
            voices: [Voice::new(); CHANNELS],
            locked: 0,
        }
    }

    pub const fn voice(&mut self, index: usize) -> &mut Voice {
        &mut self.voices[index]
    }

    pub fn uses(&self, slot: u8) -> bool {
        let mut voices = self.voices.iter();
        voices.any(|voice| voice.wave().is_some_and(|wave| wave.slot == slot))
    }

    pub fn reserve(
        &mut self,
        allowed: u16,
        priority: u16,
        owner: u8,
        tracks: &mut [Track; TRACKS],
    ) -> Option<Reservation> {
        let free = allowed & !self.locked;
        let index = SEARCH_ORDER
            .into_iter()
            .filter(|&index| free >> index & 1 != 0)
            .min_by_key(|&index| {
                let voice = &self.voices[usize::from(index)];
                (voice.priority(), voice.loudness())
            })?;
        let voice = &mut self.voices[usize::from(index)];
        if priority < u16::from(voice.priority()) {
            return None;
        }
        let was_held = voice.is_held();
        detach(voice, index, tracks);
        voice.reserve(priority as u8, owner);
        Some(Reservation {
            voice: usize::from(index),
            was_held,
        })
    }

    pub fn lock(
        &mut self,
        mask: u16,
        registers: &mut Registers,
        tracks: &mut [Track; TRACKS],
        probe: &mut impl FnMut(RegisterWrite),
    ) -> bool {
        if self.locked & mask != 0 {
            return false;
        }
        self.locked |= mask;
        for (index, voice) in (0u8..).zip(&mut self.voices) {
            if mask >> index & 1 != 0 {
                detach(voice, index, tracks);
                registers.stop(usize::from(index), probe);
                voice.cut();
            }
        }
        true
    }

    pub const fn unlock(&mut self, mask: u16) {
        self.locked &= !mask;
    }

    pub fn follow(&mut self, track: &Track, settings: &Settings, expires: bool) {
        for &index in track.voices.as_slice() {
            self.voices[usize::from(index)].follow(settings, expires);
        }
    }

    pub fn release(&mut self, track: &Track, settings: &Settings, rate: Option<u8>) {
        self.follow(track, settings, false);
        for &index in track.voices.as_slice() {
            let voice = &mut self.voices[usize::from(index)];
            if let Some(rate) = rate {
                voice.envelope.set_release(rate);
            }
            voice.release();
        }
    }

    pub fn let_go(&mut self, track: &mut Track) {
        for &index in track.voices.as_slice() {
            self.voices[usize::from(index)].owner = None;
        }
        track.voices.clear();
    }

    pub fn step(&mut self, track: &Track) {
        for &index in track.voices.as_slice() {
            self.voices[usize::from(index)].step();
        }
    }

    pub fn update(&mut self, registers: &Registers, tracks: &mut [Track; TRACKS]) {
        let channels = registers.channels();
        for (index, (voice, channel)) in (0u8..).zip(self.voices.iter_mut().zip(channels)) {
            let owner = voice.owner;
            if voice.is_active() && !voice.update(channel.is_busy()) {
                forget(owner, index, tracks);
            }
        }
    }

    pub fn write_registers(
        &mut self,
        registers: &mut Registers,
        probe: &mut impl FnMut(RegisterWrite),
    ) {
        for (index, voice) in self.voices.iter().enumerate() {
            voice.write_changes(index, registers, probe);
        }
        for (index, voice) in self.voices.iter_mut().enumerate() {
            voice.write_start(index, registers, probe);
        }
    }
}

fn detach(voice: &mut Voice, index: u8, tracks: &mut [Track; TRACKS]) {
    forget(voice.owner.take(), index, tracks);
}

fn forget(owner: Option<u8>, index: u8, tracks: &mut [Track; TRACKS]) {
    if let Some(track) = owner {
        tracks[usize::from(track)].voices.remove(index);
    }
}
