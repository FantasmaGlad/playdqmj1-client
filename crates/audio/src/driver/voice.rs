use playdqmj1_core::formats::audio::sbnk::NotePatch;

use super::envelope::{Envelope, Stage};
use super::modulation::{Modulation, Oscillator};
use super::pitch::{Sweep, period};
use super::registers::{Register, RegisterWrite, Registers};
use super::tables::{DIVIDER_SHIFTS, SILENCE_DB, SQUARE_DB, level};
use crate::sounds::WaveRef;

const MIDDLE_KEY: u8 = 60;
const CENTRE: i32 = 64;
const PITCH_PER_KEY: i32 = 64;
const SQUARE_PERIOD_MASK: u16 = 0xFFFC;
const GENERATOR: u32 = 3 << 29;
const RELEASED_PRIORITY: u8 = 1;
pub const ENDLESS_RELEASE: u8 = u8::MAX;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Changes(u8);

impl Changes {
    const START: Self = Self(1);
    const STOP: Self = Self(2);
    const TIMER: Self = Self(4);
    const LEVEL: Self = Self(8);
    const PAN: Self = Self(16);

    const fn has(self, change: Self) -> bool {
        self.0 & change.0 != 0
    }

    const fn add(&mut self, change: Self) {
        self.0 |= change.0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaveSource {
    pub wave: WaveRef,
    pub address: u32,
    pub loop_start: u16,
    pub length: u32,
    pub format: u8,
    pub loops: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Wave(WaveSource),
    Square { duty: u16 },
    Noise,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub decibels: i32,
    pub external: i16,
    pub pitch: i16,
    pub pan: i8,
    pub modulation: Modulation,
}

impl Settings {
    const fn neutral() -> Self {
        Self {
            decibels: 0,
            external: 0,
            pitch: 0,
            pan: 0,
            modulation: Modulation::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Launch {
    pub note: u8,
    pub velocity: u8,
    pub length: i32,
    pub clock: u16,
    pub source: Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Voice {
    pub owner: Option<u8>,
    pub note: u8,
    pub velocity: u8,
    pub envelope: Envelope,
    pub sweep: Sweep,
    priority: u8,
    active: bool,
    fresh: bool,
    changes: Changes,
    length: i32,
    base_note: u8,
    instrument_pan: i8,
    settings: Settings,
    oscillator: Oscillator,
    clock: u16,
    source: Source,
    level: u16,
    pan: u8,
    period: u16,
}

impl Voice {
    pub const fn new() -> Self {
        Self {
            owner: None,
            note: MIDDLE_KEY,
            velocity: 127,
            envelope: Envelope::new(),
            sweep: Sweep {
                pitch: 0,
                length: 0,
                elapsed: 0,
                by_step: false,
            },
            priority: 0,
            active: false,
            fresh: false,
            changes: Changes(0),
            length: 0,
            base_note: MIDDLE_KEY,
            instrument_pan: 0,
            settings: Settings::neutral(),
            oscillator: Oscillator::new(),
            clock: 0,
            source: Source::Noise,
            level: 0,
            pan: 0,
            period: 0,
        }
    }

    pub const fn priority(&self) -> u8 {
        self.priority
    }

    pub const fn is_active(&self) -> bool {
        self.active
    }

    pub fn is_held(&self) -> bool {
        self.active && self.envelope.stage() != Stage::Release
    }

    pub fn wave(&self) -> Option<WaveRef> {
        match self.source {
            Source::Wave(source) if self.active => Some(source.wave),
            _ => None,
        }
    }

    pub fn loudness(&self) -> u16 {
        let [volume, divider] = self.level.to_le_bytes();
        u16::from(volume) << 4 >> DIVIDER_SHIFTS[usize::from(divider & 3)]
    }

    pub fn reserve(&mut self, priority: u8, owner: u8) {
        *self = Self {
            owner: Some(owner),
            priority,
            changes: Changes::STOP,
            level: 0x7F,
            pan: self.pan,
            period: self.period,
            ..Self::new()
        };
    }

    pub const fn cancel(&mut self) {
        self.priority = 0;
        self.owner = None;
    }

    pub const fn cut(&mut self) {
        self.cancel();
        self.active = false;
        self.changes = Changes(0);
    }

    pub fn launch(&mut self, patch: &NotePatch, launch: &Launch) {
        self.note = launch.note;
        self.velocity = launch.velocity;
        self.length = launch.length;
        self.clock = launch.clock;
        self.source = launch.source;
        self.base_note = patch.base_key;
        self.instrument_pan = patch.pan.wrapping_sub(CENTRE as u8).cast_signed();
        self.envelope.set_attack(patch.attack);
        self.envelope.set_decay(patch.decay);
        self.envelope.set_sustain(patch.sustain);
        self.envelope.set_release(match patch.release {
            ENDLESS_RELEASE => 0,
            release => release,
        });
        self.fresh = true;
        self.active = true;
    }

    pub fn follow(&mut self, settings: &Settings, expires: bool) {
        self.settings.external = settings.external;
        if self.envelope.stage() == Stage::Release {
            return;
        }
        self.settings = *settings;
        if expires && self.length == 0 {
            self.release();
        }
    }

    pub const fn release(&mut self) {
        self.priority = RELEASED_PRIORITY;
        self.envelope.release();
    }

    pub const fn step(&mut self) {
        if self.length > 0 {
            self.length -= 1;
        }
        self.sweep.step();
    }

    pub fn update(&mut self, busy: bool) -> bool {
        if self.fresh {
            self.changes.add(Changes::START);
            self.fresh = false;
        } else if !busy {
            self.free();
            return false;
        }
        if self.compute() {
            return true;
        }
        self.changes = Changes::STOP;
        self.free();
        false
    }

    const fn free(&mut self) {
        self.priority = 0;
        self.level = 0;
        self.active = false;
        self.owner = None;
    }

    fn compute(&mut self) -> bool {
        let settings = self.settings;
        let envelope = self.envelope.advance();
        let sweep = self.sweep.advance();
        let offsets = self.oscillator.advance(settings.modulation);
        let velocity = i32::from(SQUARE_DB[usize::from(self.velocity & 0x7F)]);
        let mut decibels = velocity + envelope + settings.decibels + i32::from(settings.external);
        if decibels > i32::from(i16::MIN) {
            decibels += offsets.decibels;
        }
        if self.envelope.stage() == Stage::Release && decibels <= SILENCE_DB {
            return false;
        }
        let keys = i32::from(self.note) - i32::from(self.base_note);
        let pitch = keys * PITCH_PER_KEY + sweep + i32::from(settings.pitch) + offsets.pitch;
        let pan = i32::from(self.instrument_pan) + i32::from(settings.pan) + offsets.pan + CENTRE;
        self.publish(level(decibels), pitch, pan.clamp(0, 127) as u8);
        true
    }

    fn publish(&mut self, level: u16, pitch: i32, pan: u8) {
        let mut period = period(self.clock, pitch);
        if matches!(self.source, Source::Square { .. }) {
            period &= SQUARE_PERIOD_MASK;
        }
        if level != self.level {
            self.level = level;
            self.changes.add(Changes::LEVEL);
        }
        if period != self.period {
            self.period = period;
            self.changes.add(Changes::TIMER);
        }
        if pan != self.pan {
            self.pan = pan;
            self.changes.add(Changes::PAN);
        }
    }

    pub fn write_changes(
        &self,
        index: usize,
        registers: &mut Registers,
        probe: &mut impl FnMut(RegisterWrite),
    ) {
        if self.changes.has(Changes::STOP) {
            registers.stop(index, probe);
        }
        if self.changes.has(Changes::START) {
            self.install(index, registers, probe);
            return;
        }
        if self.changes.has(Changes::TIMER) {
            registers.write(index, Register::Timer, self.reload(), probe);
        }
        if self.changes.has(Changes::LEVEL) {
            registers.write(index, Register::Level, u32::from(self.level), probe);
        }
        if self.changes.has(Changes::PAN) {
            registers.write(index, Register::Pan, u32::from(self.pan), probe);
        }
    }

    pub fn write_start(
        &mut self,
        index: usize,
        registers: &mut Registers,
        probe: &mut impl FnMut(RegisterWrite),
    ) {
        if self.changes.has(Changes::START) {
            registers.start(index, probe);
        }
        self.changes = Changes(0);
    }

    fn reload(&self) -> u32 {
        u32::from(self.period.wrapping_neg())
    }

    fn install(
        &self,
        index: usize,
        registers: &mut Registers,
        probe: &mut impl FnMut(RegisterWrite),
    ) {
        let word = u32::from(self.level) | u32::from(self.pan) << 16;
        let mode = match self.source {
            Source::Wave(source) => {
                let repeat = if source.loops { 1 } else { 2 };
                repeat << 27 | u32::from(source.format) << 29
            }
            Source::Square { duty } => u32::from(duty) << 24 | GENERATOR,
            Source::Noise => GENERATOR,
        };
        registers.write(index, Register::Control, word | mode, probe);
        registers.write(index, Register::Timer, self.reload(), probe);
        let Source::Wave(source) = self.source else {
            registers.point_to(index, None);
            return;
        };
        let loop_start = u32::from(source.loop_start);
        registers.write(index, Register::LoopStart, loop_start, probe);
        registers.write(index, Register::Length, source.length, probe);
        registers.write(index, Register::Source, source.address, probe);
        registers.point_to(index, Some(source.wave));
    }
}
