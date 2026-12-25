pub mod clock;
mod commands;
mod control;
pub mod envelope;
mod fade;
mod modulation;
pub mod pitch;
mod player;
mod random;
mod registers;
mod sequencer;
mod slots;
mod streams;
pub mod tables;
mod track;
mod voice;
mod voices;

pub use control::{Control, SEQUENCE_PLAYERS};
pub use fade::LOUDEST;
pub use player::{PLAYERS, Setup};
pub use registers::{CHANNELS, Channel, Format, RegisterWrite, Registers};
pub use sequencer::{FETCHES_PER_TICK, Tally};
pub use streams::{STREAM_PLAYERS, Streams};

use player::Player;
use sequencer::{Sequencer, Shared};
use track::{TRACKS, Track};
use voices::Voices;

use crate::prepared::PreparedSequence;
use crate::sounds::Sounds;

#[derive(Debug, Clone)]
pub struct Driver {
    registers: Registers,
    voices: Voices,
    players: [Player; PLAYERS],
    tracks: [Track; TRACKS],
    shared: Shared,
}

impl Default for Driver {
    fn default() -> Self {
        Self::new()
    }
}

impl Driver {
    pub fn new() -> Self {
        Self {
            registers: Registers::default(),
            voices: Voices::new(),
            players: [Player::new(); PLAYERS],
            tracks: [Track::new(); TRACKS],
            shared: Shared::new(),
        }
    }

    pub fn restart(&mut self) {
        *self = Self {
            registers: self.registers.restarted(),
            shared: self.shared.clone(),
            ..Self::new()
        };
    }

    pub const fn registers(&self) -> &Registers {
        &self.registers
    }

    pub const fn tally(&self) -> Tally {
        self.shared.tally
    }

    pub fn uses(&self, slot: u8) -> bool {
        let mut players = self.players.iter();
        players.any(|player| player.active && player.slot == slot) || self.voices.uses(slot)
    }

    pub fn is_active(&self, player: usize) -> bool {
        self.slot(player).is_some()
    }

    pub fn slot(&self, player: usize) -> Option<u8> {
        let player = self.players.get(player)?;
        player.active.then_some(player.slot)
    }

    pub fn prepare(&mut self, player: usize, setup: Setup, sequence: &PreparedSequence) {
        self.stop(player);
        if let Some(player) = self.players.get_mut(player) {
            player.prepare(setup, sequence.bytecode(), &mut self.tracks);
        }
    }

    pub fn start(&mut self, player: usize) {
        if let Some(player) = self.players.get_mut(player) {
            player.started = true;
        }
    }

    pub fn stop(&mut self, player: usize) {
        if let Some(player) = self.players.get_mut(player).filter(|player| player.active) {
            player.finish(&mut self.tracks, &mut self.voices);
        }
    }

    pub fn pause(&mut self, player: usize, paused: bool) {
        if let Some(player) = self.players.get_mut(player) {
            player.pause(paused, &mut self.tracks, &mut self.voices);
        }
    }

    pub fn attenuate(&mut self, player: usize, decibels: i16) {
        if let Some(player) = self.players.get_mut(player) {
            player.attenuation = decibels;
        }
    }

    fn lock(&mut self, mask: u16, probe: &mut impl FnMut(RegisterWrite)) -> bool {
        self.voices
            .lock(mask, &mut self.registers, &mut self.tracks, probe)
    }

    const fn unlock(&mut self, mask: u16) {
        self.voices.unlock(mask);
    }

    pub fn tick(&mut self, sounds: &Sounds, probe: &mut impl FnMut(RegisterWrite)) {
        self.registers.elapse_tick();
        self.voices.write_registers(&mut self.registers, probe);
        self.shared.fetches = FETCHES_PER_TICK;
        for rank in 0..PLAYERS {
            self.run_player(rank, sounds);
        }
        self.voices.update(&self.registers, &mut self.tracks);
        self.shared.random.draw();
    }

    fn run_player(&mut self, rank: usize, sounds: &Sounds) {
        let player = &mut self.players[rank];
        if !player.active || !player.started {
            return;
        }
        let Some(sequence) = sounds.sequence(player.slot) else {
            player.finish(&mut self.tracks, &mut self.voices);
            return;
        };
        if !player.paused {
            let mut sequencer = Sequencer {
                player,
                tracks: &mut self.tracks,
                voices: &mut self.voices,
                shared: &mut self.shared,
                sequence,
                rank,
                starved: false,
            };
            sequencer.run_tick();
        }
        let player = &self.players[rank];
        for index in player.tracks.iter().flatten() {
            let track = &self.tracks[usize::from(*index)];
            self.voices.follow(track, &player.settings(track), true);
        }
    }
}
