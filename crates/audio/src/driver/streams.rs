use super::clock::{CHANNEL_CLOCK_CYCLES, FRAME_CYCLES};
use super::fade::{Fade, LOUDEST};
use super::registers::{CHANNELS, Register, RegisterWrite};
use super::tables::{LINEAR_DB, level};
use super::{Driver, Registers};
use crate::prepared::{PreparedStream, StreamHead, WaveFormat};
use crate::sounds::WaveRef;

pub const STREAM_PLAYERS: u8 = 4;
const PLAYERS: usize = STREAM_PLAYERS as usize;
const BUFFER_BYTES: u32 = 2_048;
const BUFFER_PARTS: u32 = 4;
const NO_ADDRESS: u32 = 0;
const REPEATS: u32 = 1 << 27;
const CENTRE: u32 = 64;
const SIDES: [u32; 2] = [0, 127];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Waiting,
    Sounding,
    Stopping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Handle {
    slot: u8,
    voices: u16,
    volume: u8,
    priority: u8,
    phase: Phase,
    frames_left: Option<u32>,
    fade: Fade,
    sent: i32,
}

impl Handle {
    fn new(slot: u8, head: &StreamHead) -> Self {
        Self {
            slot,
            voices: head.voices.iter().flatten().fold(0, |m, v| m | 1 << v),
            volume: head.volume,
            priority: head.priority,
            phase: Phase::Waiting,
            frames_left: head.loop_start.is_none().then(|| game_frames(head)),
            fade: Fade::opening(),
            sent: 0,
        }
    }

    fn attenuation(&self) -> i32 {
        i32::from(LINEAR_DB[usize::from(self.volume & 0x7F)]) + self.fade.decibels()
    }

    fn ends_with_this_frame(&mut self) -> bool {
        let Some(left) = self.frames_left.as_mut() else {
            return false;
        };
        if self.phase != Phase::Waiting {
            *left -= 1;
        }
        *left == 0
    }
}

const fn part_samples(format: WaveFormat) -> u32 {
    match format {
        WaveFormat::Pcm8 => BUFFER_BYTES / BUFFER_PARTS,
        WaveFormat::Pcm16 | WaveFormat::Adpcm => BUFFER_BYTES / BUFFER_PARTS / 2,
    }
}

fn game_frames(head: &StreamHead) -> u32 {
    let part = part_samples(head.format);
    let parts = head.len.div_ceil(part).max(BUFFER_PARTS);
    let sample_cycles = u64::from(head.period) * u64::from(CHANNEL_CLOCK_CYCLES);
    let cycles = u64::from(parts) * u64::from(part) * sample_cycles;
    cycles.div_ceil(u64::from(FRAME_CYCLES)) as u32
}

fn voices_of(mask: u16) -> impl Iterator<Item = usize> {
    (0..CHANNELS).filter(move |index| mask >> index & 1 != 0)
}

fn connect(
    registers: &mut Registers,
    slot: u8,
    head: &StreamHead,
    probe: &mut impl FnMut(RegisterWrite),
) {
    let format = match head.format {
        WaveFormat::Pcm8 => 0,
        WaveFormat::Pcm16 | WaveFormat::Adpcm => 1 << 29,
    };
    let control = u32::from(LOUDEST) | CENTRE << 16 | REPEATS | format;
    let reload = u32::from(head.period.wrapping_neg());
    for (index, voice) in (0u16..).zip(head.voices.into_iter().flatten()) {
        let voice = usize::from(voice);
        registers.write(voice, Register::Control, control, probe);
        registers.write(voice, Register::Timer, reload, probe);
        registers.write(voice, Register::LoopStart, 0, probe);
        registers.write(voice, Register::Length, BUFFER_BYTES / 4, probe);
        registers.write(voice, Register::Source, NO_ADDRESS, probe);
        registers.point_to(voice, Some(WaveRef { slot, index }));
    }
    if let [Some(left), Some(right)] = head.voices {
        for (voice, pan) in [left, right].into_iter().zip(SIDES) {
            registers.write(usize::from(voice), Register::Pan, pan, probe);
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Streams {
    players: [Option<Handle>; PLAYERS],
}

impl Streams {
    pub fn playing(&self) -> u32 {
        let players = self.players.iter().enumerate();
        players.fold(0, |mask, (rank, handle)| {
            mask | u32::from(handle.is_some()) << rank
        })
    }

    pub fn priorities(&self) -> [u8; STREAM_PLAYERS as usize] {
        let priority = |rank: usize| self.players[rank].as_ref().map_or(0, |h| h.priority);
        core::array::from_fn(priority)
    }

    pub fn uses(&self, slot: u8) -> bool {
        let mut handles = self.players.iter().flatten();
        handles.any(|handle| handle.slot == slot)
    }

    fn handle(&mut self, player: u8) -> Option<&mut Handle> {
        self.players.get_mut(usize::from(player))?.as_mut()
    }

    pub fn play(
        &mut self,
        driver: &mut Driver,
        slot: u8,
        stream: &PreparedStream,
        probe: &mut impl FnMut(RegisterWrite),
    ) -> bool {
        let head = stream.head();
        if let Some(active) = self.handle(head.player) {
            if head.priority < active.priority {
                return false;
            }
            self.halt(driver, head.player, probe);
        }
        let handle = Handle::new(slot, head);
        if !driver.lock(handle.voices, probe) {
            return false;
        }
        connect(&mut driver.registers, slot, head, probe);
        self.players[usize::from(head.player)] = Some(handle);
        true
    }

    fn halt(&mut self, driver: &mut Driver, player: u8, probe: &mut impl FnMut(RegisterWrite)) {
        let handle = self.players.get_mut(usize::from(player));
        if let Some(handle) = handle.and_then(Option::take) {
            if handle.phase != Phase::Waiting {
                for voice in voices_of(handle.voices) {
                    driver.registers.stop(voice, probe);
                }
            }
            driver.unlock(handle.voices);
        }
    }

    pub fn stop(
        &mut self,
        driver: &mut Driver,
        player: u8,
        frames: u16,
        probe: &mut impl FnMut(RegisterWrite),
    ) {
        let Some(handle) = self.handle(player) else {
            return;
        };
        if handle.phase == Phase::Waiting || frames == 0 {
            self.halt(driver, player, probe);
            return;
        }
        handle.fade.turn_to(0, frames);
        handle.phase = Phase::Stopping;
        handle.priority = 0;
    }

    pub fn stop_all(&mut self, driver: &mut Driver, probe: &mut impl FnMut(RegisterWrite)) {
        for player in 0..STREAM_PLAYERS {
            self.halt(driver, player, probe);
        }
    }

    pub fn fade(&mut self, player: u8, volume: u8, frames: u16) {
        let handle = self.handle(player);
        if let Some(handle) = handle.filter(|handle| handle.phase != Phase::Stopping) {
            handle.fade.turn_to(volume, frames);
        }
    }

    pub fn frame(&mut self, driver: &mut Driver, probe: &mut impl FnMut(RegisterWrite)) {
        for player in 0..STREAM_PLAYERS {
            let Some(handle) = self.handle(player) else {
                continue;
            };
            if handle.ends_with_this_frame() {
                self.halt(driver, player, probe);
                continue;
            }
            if handle.phase == Phase::Waiting {
                handle.phase = Phase::Sounding;
                for voice in voices_of(handle.voices) {
                    driver.registers.start(voice, probe);
                }
            }
            handle.fade.advance();
            let attenuation = handle.attenuation();
            if attenuation != handle.sent {
                handle.sent = attenuation;
                let level = u32::from(level(attenuation));
                for voice in voices_of(handle.voices) {
                    driver.registers.write(voice, Register::Level, level, probe);
                }
            }
            if handle.phase == Phase::Stopping && handle.fade.is_over() {
                self.halt(driver, player, probe);
            }
        }
    }
}
