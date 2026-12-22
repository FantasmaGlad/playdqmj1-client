use super::tables::SQUARE_DB;
use super::track::{TRACKS, Track};
use super::voice::Settings;
use super::voices::Voices;

pub const PLAYERS: usize = 16;
pub const TRACKS_PER_PLAYER: usize = 16;
pub const COUNTS_PER_STEP: u16 = 240;
const DEFAULT_TEMPO: u16 = 120;
const ALLOCATE_TRACKS: u8 = 0xFE;
const UNSET: i16 = -1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setup {
    pub slot: u8,
    pub voices: u16,
    pub priority: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Player {
    pub slot: u8,
    pub active: bool,
    pub started: bool,
    pub paused: bool,
    pub priority: u8,
    pub volume: u8,
    pub attenuation: i16,
    pub tempo: u16,
    pub counter: u16,
    pub variables: [i16; 16],
    pub tracks: [Option<u8>; TRACKS_PER_PLAYER],
}

impl Player {
    pub const fn new() -> Self {
        Self {
            slot: 0,
            active: false,
            started: false,
            paused: false,
            priority: 64,
            volume: 127,
            attenuation: 0,
            tempo: DEFAULT_TEMPO,
            counter: COUNTS_PER_STEP,
            variables: [UNSET; 16],
            tracks: [None; TRACKS_PER_PLAYER],
        }
    }

    pub fn prepare(&mut self, setup: Setup, bytecode: &[u8], tracks: &mut [Track; TRACKS]) {
        *self = Self {
            slot: setup.slot,
            priority: setup.priority,
            ..Self::new()
        };
        let voices = if setup.voices == 0 {
            u16::MAX
        } else {
            setup.voices
        };
        let mut open = |cursor| {
            let index = tracks.iter().position(|track| !track.in_use)?;
            tracks[index] = Track {
                in_use: true,
                cursor,
                voice_mask: voices,
                ..Track::new()
            };
            u8::try_from(index).ok()
        };
        let (first, others) = match *bytecode {
            [ALLOCATE_TRACKS, low, high, ..] => (3, u16::from_le_bytes([low, high]) & !1),
            _ => (0, 0),
        };
        self.tracks[0] = open(Some(first));
        self.active = self.tracks[0].is_some();
        for (rank, track) in self.tracks.iter_mut().enumerate().skip(1) {
            if self.active && others >> rank & 1 != 0 {
                *track = open(None);
            }
        }
    }

    pub fn settings(&self, track: &Track) -> Settings {
        let square = |value: u8| i32::from(SQUARE_DB[usize::from(value & 0x7F)]);
        let decibels = square(self.volume) + square(track.volume) + square(track.expression);
        let bend = i32::from(track.bend) * i32::from(track.bend_range) * 64;
        Settings {
            decibels: decibels.max(i32::from(i16::MIN)),
            external: self.attenuation,
            pitch: (bend >> 7) as i16,
            pan: track.pan,
            modulation: track.modulation,
        }
    }

    pub fn close(&mut self, rank: usize, tracks: &mut [Track; TRACKS], voices: &mut Voices) {
        if let Some(index) = self.tracks[rank].take() {
            let track = &mut tracks[usize::from(index)];
            voices.release(track, &self.settings(track), None);
            voices.let_go(track);
            track.in_use = false;
        }
    }

    pub fn finish(&mut self, tracks: &mut [Track; TRACKS], voices: &mut Voices) {
        for rank in 0..TRACKS_PER_PLAYER {
            self.close(rank, tracks, voices);
        }
        self.active = false;
    }

    pub fn pause(&mut self, paused: bool, tracks: &mut [Track; TRACKS], voices: &mut Voices) {
        const FASTEST: u8 = 127;
        self.paused = paused;
        if !paused {
            return;
        }
        for index in self.tracks.iter().flatten() {
            let track = &mut tracks[usize::from(*index)];
            voices.release(track, &self.settings(track), Some(FASTEST));
            voices.let_go(track);
        }
    }
}
