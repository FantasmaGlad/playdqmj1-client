use super::sequencer::Sequencer;
use super::track::{Flags, Track};

const RANDOM_PREFIX: u8 = 0xA0;
const VARIABLE_PREFIX: u8 = 0xA1;
const CONDITION_PREFIX: u8 = 0xA2;
const LARGEST_PROGRAM: i32 = 0xFFFF;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Argument {
    Byte,
    Word,
    Length,
    Random,
    Variable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Command {
    code: u8,
    applies: bool,
    forced: Option<Argument>,
}

impl Command {
    fn argument(self, default: Argument) -> Argument {
        self.forced.unwrap_or(default)
    }
}

impl Sequencer<'_> {
    fn fetch_command(&mut self, index: usize) -> Option<Command> {
        let mut applies = true;
        let mut forced = None;
        let mut code = self.fetch(index)?;
        if code == CONDITION_PREFIX {
            code = self.fetch(index)?;
            applies = self.tracks[index].flags.has(Flags::CONDITION);
        }
        if code == RANDOM_PREFIX {
            code = self.fetch(index)?;
            forced = Some(Argument::Random);
        }
        if code == VARIABLE_PREFIX {
            code = self.fetch(index)?;
            forced = Some(Argument::Variable);
        }
        Some(Command {
            code,
            applies,
            forced,
        })
    }

    pub(super) fn command(&mut self, index: usize) -> Option<()> {
        let command = self.fetch_command(index)?;
        let Command { code, applies, .. } = command;
        match code >> 4 {
            0x0..=0x7 => {
                let velocity = self.fetch(index)?;
                let length = self.argument(index, command.argument(Argument::Length))?;
                if applies {
                    self.play_note(index, code, velocity, length);
                }
            }
            0x8 => {
                let value = self.argument(index, command.argument(Argument::Length))?;
                if applies {
                    self.wait_or_program(index, code, value);
                }
            }
            0x9 => self.jump(index, code, applies)?,
            0xB => {
                let variable = self.fetch(index)?;
                let value = self.argument(index, command.argument(Argument::Word))? as i16;
                if applies {
                    self.compute(index, code, variable, value);
                }
            }
            0xC | 0xD => {
                let value = self.argument(index, command.argument(Argument::Byte))? as u8;
                if applies {
                    self.control(index, code, value);
                }
            }
            0xE => {
                let value = self.argument(index, command.argument(Argument::Word))? as u16;
                if applies {
                    self.adjust(index, code, value);
                }
            }
            0xF if applies => return self.leave(index, code),
            _ => {}
        }
        Some(())
    }

    fn argument(&mut self, index: usize, argument: Argument) -> Option<i32> {
        match argument {
            Argument::Byte => self.fetch(index).map(i32::from),
            Argument::Word => self.fetch_word(index).map(i32::from),
            Argument::Length => self.fetch_length(index),
            Argument::Random => {
                let lowest = i32::from(self.fetch_word(index)?.cast_signed());
                let highest = i32::from(self.fetch_word(index)?.cast_signed());
                Some(self.shared.random.below(highest - lowest + 1) + lowest)
            }
            Argument::Variable => {
                let variable = self.fetch(index)?;
                Some(self.variable(variable).map_or(0, |value| i32::from(*value)))
            }
        }
    }

    fn fetch_word(&mut self, index: usize) -> Option<u16> {
        Some(u16::from_le_bytes([self.fetch(index)?, self.fetch(index)?]))
    }

    fn fetch_address(&mut self, index: usize) -> Option<usize> {
        let low = usize::from(self.fetch_word(index)?);
        Some(low | usize::from(self.fetch(index)?) << 16)
    }

    fn fetch_length(&mut self, index: usize) -> Option<i32> {
        let mut value = 0u32;
        loop {
            let byte = self.fetch(index)?;
            value = value << 7 | u32::from(byte & 0x7F);
            if byte & 0x80 == 0 {
                return Some(value.cast_signed());
            }
        }
    }

    fn variable(&mut self, variable: u8) -> Option<&mut i16> {
        let index = usize::from(variable);
        match index.checked_sub(self.player.variables.len()) {
            None => self.player.variables.get_mut(index),
            Some(common) => self.shared.variables.get_mut(common),
        }
    }

    fn wait_or_program(&mut self, index: usize, code: u8, value: i32) {
        let track = &mut self.tracks[index];
        match code {
            0x80 => track.wait = value,
            0x81 if value <= LARGEST_PROGRAM => track.program = value as u16,
            _ => {}
        }
    }

    fn jump(&mut self, index: usize, code: u8, applies: bool) -> Option<()> {
        match code {
            0x93 => {
                let rank = usize::from(self.fetch(index)?);
                let target = self.fetch_address(index)?;
                let other = self.player.tracks.get(rank).copied().flatten();
                if let Some(other) = other.map(usize::from).filter(|&o| applies && o != index) {
                    self.silence(other, None);
                    self.tracks[other].cursor = Some(target);
                }
            }
            0x94 => {
                let target = self.fetch_address(index)?;
                if applies {
                    self.tracks[index].cursor = Some(target);
                }
            }
            0x95 => {
                let target = self.fetch_address(index)?;
                let track = &mut self.tracks[index];
                if applies && track.stack.push(track.cursor?, 0) {
                    track.cursor = Some(target);
                }
            }
            _ => {}
        }
        Some(())
    }

    fn silence(&mut self, index: usize, rate: Option<u8>) {
        let track = &mut self.tracks[index];
        let settings = self.player.settings(track);
        self.voices.release(track, &settings, rate);
        self.voices.let_go(track);
    }

    fn compute(&mut self, index: usize, code: u8, variable: u8, value: i16) {
        let drawn = if code == 0xB6 {
            let span = i32::from(value.wrapping_abs()) + 1;
            self.shared.random.below(span) * i32::from(value).signum()
        } else {
            0
        };
        let Some(variable) = self.variable(variable) else {
            return;
        };
        let current = *variable;
        let result = match code {
            0xB0 => value,
            0xB1 => current.wrapping_add(value),
            0xB2 => current.wrapping_sub(value),
            0xB3 => current.wrapping_mul(value),
            0xB4 if value != 0 => current.wrapping_div(value),
            0xB5 => shifted(current, value),
            0xB6 => drawn as i16,
            _ => current,
        };
        *variable = result;
        if let Some(condition) = compared(code, current, value) {
            self.tracks[index].flags.set(Flags::CONDITION, condition);
        }
    }

    fn control(&mut self, index: usize, code: u8, value: u8) {
        let on = value & 1 != 0;
        match code {
            0xC2 => self.player.volume = value,
            0xC8 => {
                self.tracks[index].flags.set(Flags::TIED, on);
                self.silence(index, None);
            }
            0xD7 => self.mute(index, value),
            _ => set_controller(&mut self.tracks[index], code, value),
        }
    }

    fn mute(&mut self, index: usize, mode: u8) {
        const KEEP: u8 = 2;
        const CUT: u8 = 3;
        const FASTEST: u8 = 127;
        if mode > CUT {
            return;
        }
        let track = &mut self.tracks[index];
        track.flags.set(Flags::MUTED, mode != 0);
        match mode {
            KEEP => {
                let settings = self.player.settings(track);
                self.voices.release(track, &settings, None);
            }
            CUT => self.silence(index, Some(FASTEST)),
            _ => {}
        }
    }

    fn adjust(&mut self, index: usize, code: u8, value: u16) {
        match code {
            0xE0 => self.tracks[index].modulation.delay = value,
            0xE1 => self.player.tempo = value,
            0xE3 => self.tracks[index].sweep = value.cast_signed(),
            _ => {}
        }
    }

    fn leave(&mut self, index: usize, code: u8) -> Option<()> {
        let track = &mut self.tracks[index];
        let target = match code {
            0xFC => track.stack.repeat(),
            0xFD => track.stack.pop(),
            0xFF => return None,
            _ => None,
        };
        if target.is_some() {
            track.cursor = target;
        }
        Some(())
    }
}

fn set_controller(track: &mut Track, code: u8, value: u8) {
    let on = value & 1 != 0;
    match code {
        0xC0 => track.pan = value.wrapping_sub(64).cast_signed(),
        0xC1 => track.volume = value,
        0xC3 => track.transpose = value.cast_signed(),
        0xC4 => track.bend = value.cast_signed(),
        0xC5 => track.bend_range = value,
        0xC6 => track.priority = value,
        0xC7 => track.flags.set(Flags::WAITS_NOTES, on),
        0xC9 => {
            track.portamento_key = value.wrapping_add_signed(track.transpose);
            track.flags.set(Flags::PORTAMENTO, true);
        }
        0xCA => track.modulation.depth = value,
        0xCB => track.modulation.speed = value,
        0xCC => track.modulation.target = value,
        0xCD => track.modulation.range = value,
        0xCE => track.flags.set(Flags::PORTAMENTO, on),
        0xCF => track.portamento_time = value,
        0xD0 => track.imposed.attack = value,
        0xD1 => track.imposed.decay = value,
        0xD2 => track.imposed.sustain = value,
        0xD3 => track.imposed.release = value,
        0xD4 => {
            if let Some(cursor) = track.cursor {
                track.stack.push(cursor, value);
            }
        }
        0xD5 => track.expression = value,
        _ => {}
    }
}

fn shifted(value: i16, by: i16) -> i16 {
    let amount = u32::from(by.unsigned_abs() & 0xFF);
    let value = i32::from(value);
    if by < 0 {
        (value >> amount.min(31)) as i16
    } else {
        value.checked_shl(amount).unwrap_or(0) as i16
    }
}

const fn compared(code: u8, current: i16, value: i16) -> Option<bool> {
    match code {
        0xB8 => Some(current == value),
        0xB9 => Some(current >= value),
        0xBA => Some(current > value),
        0xBB => Some(current <= value),
        0xBC => Some(current < value),
        0xBD => Some(current != value),
        _ => None,
    }
}
