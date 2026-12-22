use playdqmj1_core::formats::audio::sbnk::NotePatch;

use super::clock::TICK_CYCLES;
use super::player::{COUNTS_PER_STEP, Player, TRACKS_PER_PLAYER};
use super::random::Random;
use super::track::{Flags, NOT_IMPOSED, TRACKS, Track};
use super::voice::{ENDLESS_RELEASE, Launch, Source, WaveSource};
use super::voices::Voices;
use crate::prepared::PreparedSequence;
use crate::sounds::WaveRef;

const SHORTEST_FETCH_CYCLES: u32 = 20;
pub const FETCHES_PER_TICK: u32 = TICK_CYCLES / SHORTEST_FETCH_CYCLES;
const GENERATOR_CLOCK: u16 = 8_006;
const ANY_VOICE: u16 = u16::MAX;
const SQUARE_VOICES: u16 = 0x3F00;
const NOISE_VOICES: u16 = 0xC000;
const WAVE_KIND: u8 = 1;
const SQUARE_KIND: u8 = 2;
const NOISE_KIND: u8 = 3;
const DIRECT_KIND: u8 = 4;
const ENDLESS: i32 = -1;
const WAVE_MEMORY: u32 = 0x0280_0000;
const WAVE_MEMORY_PER_PLAYER: u32 = 0x10_0000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    pub missed_notes: u32,
    pub missing_waves: u32,
    pub lost_notes: u32,
    pub stolen_voices: u32,
    pub halted_sequences: u32,
}

#[derive(Debug, Clone)]
pub struct Shared {
    pub random: Random,
    pub variables: [i16; 16],
    pub fetches: u32,
    pub tally: Tally,
}

impl Shared {
    pub const fn new() -> Self {
        Self {
            random: Random::new(),
            variables: [-1; 16],
            fetches: 0,
            tally: Tally {
                missed_notes: 0,
                missing_waves: 0,
                lost_notes: 0,
                stolen_voices: 0,
                halted_sequences: 0,
            },
        }
    }
}

const fn count(counter: &mut u32) {
    *counter = counter.saturating_add(1);
}

#[derive(Debug)]
pub struct Sequencer<'a> {
    pub player: &'a mut Player,
    pub tracks: &'a mut [Track; TRACKS],
    pub voices: &'a mut Voices,
    pub shared: &'a mut Shared,
    pub sequence: &'a PreparedSequence,
    pub rank: usize,
    pub starved: bool,
}

impl Sequencer<'_> {
    pub fn run_tick(&mut self) {
        let steps = self.player.counter / COUNTS_PER_STEP;
        self.player.counter %= COUNTS_PER_STEP;
        for _ in 0..steps {
            if !self.step() {
                self.player.finish(self.tracks, self.voices);
                break;
            }
        }
        self.player.counter = self.player.counter.wrapping_add(self.player.tempo);
        if self.starved {
            count(&mut self.shared.tally.halted_sequences);
        }
    }

    fn step(&mut self) -> bool {
        let mut alive = false;
        for rank in 0..TRACKS_PER_PLAYER {
            let Some(track) = self.player.tracks[rank].map(usize::from) else {
                continue;
            };
            if self.tracks[track].cursor.is_none() {
                continue;
            }
            if self.step_track(track).is_some() {
                alive = true;
            } else {
                self.player.close(rank, self.tracks, self.voices);
            }
        }
        alive
    }

    fn step_track(&mut self, index: usize) -> Option<()> {
        let track = &mut self.tracks[index];
        self.voices.step(track);
        if track.flags.has(Flags::WAITS_END) {
            if track.voices.first().is_some() {
                return Some(());
            }
            track.flags.set(Flags::WAITS_END, false);
        }
        if track.wait > 0 {
            track.wait -= 1;
        }
        while !self.tracks[index].is_waiting() {
            self.command(index)?;
        }
        Some(())
    }

    pub(super) fn fetch(&mut self, index: usize) -> Option<u8> {
        let Some(left) = self.shared.fetches.checked_sub(1) else {
            self.starved = true;
            return None;
        };
        self.shared.fetches = left;
        let track = &mut self.tracks[index];
        let cursor = track.cursor?;
        let byte = self.sequence.bytecode().get(cursor).copied()?;
        track.cursor = Some(cursor + 1);
        Some(byte)
    }

    pub(super) fn play_note(&mut self, index: usize, code: u8, velocity: u8, length: i32) {
        let track = &self.tracks[index];
        let note = code.saturating_add_signed(track.transpose).min(127);
        if !track.flags.has(Flags::MUTED) {
            self.sound(index, note, velocity, length);
        }
        let track = &mut self.tracks[index];
        track.portamento_key = note;
        if track.flags.has(Flags::WAITS_NOTES) {
            track.wait = length;
            track.flags.set(Flags::WAITS_END, length == 0);
        }
    }

    fn sound(&mut self, index: usize, note: u8, velocity: u8, length: i32) {
        let track = &self.tracks[index];
        let tied = track.voices.first();
        let voice = match tied.filter(|_| track.flags.has(Flags::TIED)) {
            Some(voice) => {
                let tied = self.voices.voice(voice);
                tied.note = note;
                tied.velocity = velocity;
                voice
            }
            None => match self.launch(index, note, velocity, length) {
                Some(voice) => voice,
                None => return,
            },
        };
        self.impose(index, voice, note, length);
    }

    fn impose(&mut self, index: usize, voice: usize, note: u8, length: i32) {
        let track = &self.tracks[index];
        let voice = self.voices.voice(voice);
        let imposed = |value: u8| Some(value).filter(|&value| value != NOT_IMPOSED);
        if let Some(attack) = imposed(track.imposed.attack) {
            voice.envelope.set_attack(attack);
        }
        if let Some(decay) = imposed(track.imposed.decay) {
            voice.envelope.set_decay(decay);
        }
        if let Some(sustain) = imposed(track.imposed.sustain) {
            voice.envelope.set_sustain(sustain);
        }
        if let Some(release) = imposed(track.imposed.release) {
            voice.envelope.set_release(release);
        }
        let sweep = &mut voice.sweep;
        sweep.pitch = track.sweep;
        if track.flags.has(Flags::PORTAMENTO) {
            let keys = i16::from(track.portamento_key) - i16::from(note);
            sweep.pitch = sweep.pitch.wrapping_add(keys * 64);
        }
        sweep.elapsed = 0;
        if track.portamento_time == 0 {
            sweep.length = if length > 0 { length } else { ENDLESS };
            sweep.by_step = true;
        } else {
            let time = u32::from(track.portamento_time);
            let ticks = (time * time * u32::from(sweep.pitch.unsigned_abs())) >> 11;
            sweep.length = ticks.cast_signed();
        }
    }

    fn launch(&mut self, index: usize, note: u8, velocity: u8, length: i32) -> Option<usize> {
        let track = &self.tracks[index];
        let Some((patch, allowed)) = self
            .sequence
            .resolve(track.program, note)
            .and_then(|patch| Some((patch, voices_of(&patch)?)))
        else {
            count(&mut self.shared.tally.missed_notes);
            return None;
        };
        let priority = u16::from(self.player.priority) + u16::from(track.priority);
        let allowed = allowed & track.voice_mask;
        let tied = track.flags.has(Flags::TIED);
        let owner = index as u8;
        let Some(reservation) = self.voices.reserve(allowed, priority, owner, self.tracks) else {
            count(&mut self.shared.tally.lost_notes);
            return None;
        };
        if reservation.was_held {
            count(&mut self.shared.tally.stolen_voices);
        }
        let Some((source, clock)) = self.source_of(&patch) else {
            self.voices.voice(reservation.voice).cancel();
            count(&mut self.shared.tally.missing_waves);
            return None;
        };
        let endless = length <= 0 || tied || patch.release == ENDLESS_RELEASE;
        let launch = Launch {
            note,
            velocity,
            length: if endless { ENDLESS } else { length },
            clock,
            source,
        };
        self.voices.voice(reservation.voice).launch(&patch, &launch);
        let voice = u8::try_from(reservation.voice).ok()?;
        self.tracks[index].voices.insert(0, voice);
        Some(reservation.voice)
    }

    fn source_of(&self, patch: &NotePatch) -> Option<(Source, u16)> {
        match patch.kind {
            SQUARE_KIND => Some((Source::Square { duty: patch.wave }, GENERATOR_CLOCK)),
            NOISE_KIND => Some((Source::Noise, GENERATOR_CLOCK)),
            _ => {
                let wave = self.sequence.wave(patch.wave)?;
                let memory = WAVE_MEMORY + self.rank as u32 * WAVE_MEMORY_PER_PLAYER;
                let source = WaveSource {
                    wave: WaveRef {
                        slot: self.player.slot,
                        index: patch.wave,
                    },
                    address: memory.wrapping_add(wave.address),
                    loop_start: wave.loop_words,
                    length: wave.length_words,
                    format: wave.format.code(),
                    loops: wave.loops,
                };
                Some((Source::Wave(source), wave.timer))
            }
        }
    }
}

const fn voices_of(patch: &NotePatch) -> Option<u16> {
    match patch.kind {
        WAVE_KIND | DIRECT_KIND => Some(ANY_VOICE),
        SQUARE_KIND => Some(SQUARE_VOICES),
        NOISE_KIND => Some(NOISE_VOICES),
        _ => None,
    }
}
