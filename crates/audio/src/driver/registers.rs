use super::clock::{CHANNEL_CLOCK_CYCLES, TICK_CYCLES};
use super::tables::DIVIDER_SHIFTS;
use crate::sounds::WaveRef;

pub const CHANNELS: usize = 16;
const BUSY: u32 = 1 << 31;
const WRITABLE: u32 = 0xFF7F_837F;
const MIX: u32 = 0x007F_037F;
const LENGTH_WORDS: u32 = 0x003F_FFFF;
const ONE_SHOT: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisterWrite {
    pub offset: u16,
    pub size: u8,
    pub value: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Pcm8,
    Pcm16,
    Adpcm,
    Generator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Register {
    Control,
    Level,
    Pan,
    Gate,
    Source,
    Timer,
    LoopStart,
    Length,
}

impl Register {
    const fn place(self) -> (u16, u8) {
        match self {
            Self::Control => (0, 4),
            Self::Level => (0, 2),
            Self::Pan => (2, 1),
            Self::Gate => (3, 1),
            Self::Source => (4, 4),
            Self::Timer => (8, 2),
            Self::LoopStart => (10, 2),
            Self::Length => (12, 4),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Occupancy {
    periods_left: u64,
}

impl Occupancy {
    const FRACTION_BITS: u32 = 32;

    fn begin(format: Format, words: u32) -> Self {
        let words = u64::from(words);
        let periods = match format {
            Format::Pcm8 => 2 + words * 4,
            Format::Pcm16 => 2 + words * 2,
            Format::Adpcm => 10 + words.saturating_sub(1) * 8,
            Format::Generator => 0,
        };
        Self {
            periods_left: periods << Self::FRACTION_BITS,
        }
    }

    fn ends_within_tick(&mut self, period: u32) -> bool {
        let tick = u64::from(TICK_CYCLES / CHANNEL_CLOCK_CYCLES) << Self::FRACTION_BITS;
        let before = self.periods_left;
        self.periods_left = before.saturating_sub(tick.div_ceil(u64::from(period)));
        before > 0 && self.periods_left == 0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Channel {
    control: u32,
    source: u32,
    timer: u16,
    loop_start: u16,
    length: u32,
    wave: Option<WaveRef>,
    open: bool,
    starts: u32,
    occupancy: Occupancy,
}

impl Channel {
    pub const fn is_busy(&self) -> bool {
        self.control & BUSY != 0
    }

    pub const fn is_open(&self) -> bool {
        self.open
    }

    pub const fn starts(&self) -> u32 {
        self.starts
    }

    pub const fn volume(&self) -> u8 {
        (self.control & 0x7F) as u8
    }

    pub const fn divider_shift(&self) -> u32 {
        DIVIDER_SHIFTS[(self.control >> 8 & 3) as usize]
    }

    pub const fn pan(&self) -> u8 {
        (self.control >> 16 & 0x7F) as u8
    }

    pub const fn mix(&self) -> u32 {
        self.control & MIX
    }

    pub const fn duty(&self) -> u8 {
        (self.control >> 24 & 7) as u8
    }

    pub const fn format(&self) -> Format {
        match self.control >> 29 & 3 {
            0 => Format::Pcm8,
            1 => Format::Pcm16,
            2 => Format::Adpcm,
            _ => Format::Generator,
        }
    }

    pub fn period(&self) -> u32 {
        0x1_0000 - u32::from(self.timer)
    }

    pub const fn wave(&self) -> Option<WaveRef> {
        self.wave
    }

    fn begin(&mut self) {
        let one_shot = self.control >> 27 & 3 == ONE_SHOT;
        let words = u32::from(self.loop_start) + (self.length & LENGTH_WORDS);
        self.occupancy = if one_shot {
            Occupancy::begin(self.format(), words)
        } else {
            Occupancy::default()
        };
        self.starts = self.starts.wrapping_add(1);
        self.open = true;
    }

    fn write_control(&mut self, write: RegisterWrite) {
        let shift = u32::from(write.offset) * 8;
        let mask = (u32::MAX >> (32 - u32::from(write.size) * 8)) << shift;
        let before = self.control;
        self.control = (before & !mask | write.value << shift) & WRITABLE;
        if !self.is_busy() {
            self.open = false;
        } else if before & BUSY == 0 {
            self.begin();
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Registers {
    channels: [Channel; CHANNELS],
    revision: u32,
}

impl Registers {
    pub const fn channels(&self) -> &[Channel; CHANNELS] {
        &self.channels
    }

    pub const fn revision(&self) -> u32 {
        self.revision
    }

    pub(super) fn restarted(&self) -> Self {
        Self {
            channels: self.channels.map(|channel| Channel {
                starts: channel.starts,
                ..Channel::default()
            }),
            revision: self.revision,
        }
    }

    pub(super) fn elapse_tick(&mut self) {
        for channel in &mut self.channels {
            if channel.is_busy() && channel.occupancy.ends_within_tick(channel.period()) {
                channel.control &= !BUSY;
            }
        }
    }

    pub(super) fn write(
        &mut self,
        index: usize,
        register: Register,
        value: u32,
        probe: &mut impl FnMut(RegisterWrite),
    ) {
        let (offset, size) = register.place();
        let write = RegisterWrite {
            offset,
            size,
            value,
        };
        let channel = &mut self.channels[index];
        match register {
            Register::Source => channel.source = value,
            Register::Timer => channel.timer = value as u16,
            Register::LoopStart => channel.loop_start = value as u16,
            Register::Length => channel.length = value,
            Register::Control | Register::Level | Register::Pan | Register::Gate => {
                channel.write_control(write);
            }
        }
        self.revision = self.revision.wrapping_add(1);
        probe(RegisterWrite {
            offset: offset + index as u16 * 16,
            ..write
        });
    }

    pub(super) fn point_to(&mut self, index: usize, wave: Option<WaveRef>) {
        self.channels[index].wave = wave;
    }

    pub(super) fn stop(&mut self, index: usize, probe: &mut impl FnMut(RegisterWrite)) {
        let control = self.channels[index].control & !BUSY;
        self.write(index, Register::Control, control, probe);
    }

    pub(super) fn start(&mut self, index: usize, probe: &mut impl FnMut(RegisterWrite)) {
        let gate = (self.channels[index].control | BUSY) >> 24;
        self.write(index, Register::Gate, gate, probe);
    }
}
