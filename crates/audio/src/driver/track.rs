use super::modulation::Modulation;
use super::slots::SlotList;

pub const TRACKS: usize = 32;
const STACK_DEPTH: usize = 3;
pub const NOT_IMPOSED: u8 = u8::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flags(u8);

impl Flags {
    pub const WAITS_NOTES: u8 = 1;
    pub const WAITS_END: u8 = 2;
    pub const MUTED: u8 = 4;
    pub const TIED: u8 = 8;
    pub const PORTAMENTO: u8 = 16;
    pub const CONDITION: u8 = 32;

    pub const fn has(self, flag: u8) -> bool {
        self.0 & flag != 0
    }

    pub const fn set(&mut self, flag: u8, on: bool) {
        if on {
            self.0 |= flag;
        } else {
            self.0 &= !flag;
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Frame {
    cursor: usize,
    count: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stack {
    frames: [Frame; STACK_DEPTH],
    depth: usize,
}

impl Stack {
    pub fn push(&mut self, cursor: usize, count: u8) -> bool {
        let Some(frame) = self.frames.get_mut(self.depth) else {
            return false;
        };
        *frame = Frame { cursor, count };
        self.depth += 1;
        true
    }

    pub fn pop(&mut self) -> Option<usize> {
        self.depth = self.depth.checked_sub(1)?;
        Some(self.frames[self.depth].cursor)
    }

    pub fn repeat(&mut self) -> Option<usize> {
        let top = self.depth.checked_sub(1)?;
        let frame = &mut self.frames[top];
        if frame.count == 1 {
            self.depth = top;
            return None;
        }
        frame.count = frame.count.saturating_sub(1);
        Some(frame.cursor)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Imposed {
    pub attack: u8,
    pub decay: u8,
    pub sustain: u8,
    pub release: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Track {
    pub in_use: bool,
    pub flags: Flags,
    pub cursor: Option<usize>,
    pub wait: i32,
    pub program: u16,
    pub stack: Stack,
    pub priority: u8,
    pub volume: u8,
    pub expression: u8,
    pub pan: i8,
    pub bend: i8,
    pub bend_range: u8,
    pub imposed: Imposed,
    pub portamento_key: u8,
    pub portamento_time: u8,
    pub sweep: i16,
    pub transpose: i8,
    pub voice_mask: u16,
    pub modulation: Modulation,
    pub voices: SlotList,
}

impl Track {
    pub const fn new() -> Self {
        Self {
            in_use: false,
            flags: Flags(Flags::WAITS_NOTES | Flags::CONDITION),
            cursor: None,
            wait: 0,
            program: 0,
            stack: Stack {
                frames: [Frame {
                    cursor: 0,
                    count: 0,
                }; STACK_DEPTH],
                depth: 0,
            },
            priority: 64,
            volume: 127,
            expression: 127,
            pan: 0,
            bend: 0,
            bend_range: 2,
            imposed: Imposed {
                attack: NOT_IMPOSED,
                decay: NOT_IMPOSED,
                sustain: NOT_IMPOSED,
                release: NOT_IMPOSED,
            },
            portamento_key: 60,
            portamento_time: 0,
            sweep: 0,
            transpose: 0,
            voice_mask: u16::MAX,
            modulation: Modulation::new(),
            voices: SlotList::new(),
        }
    }

    pub fn is_waiting(&self) -> bool {
        self.wait != 0 || self.flags.has(Flags::WAITS_END)
    }
}
