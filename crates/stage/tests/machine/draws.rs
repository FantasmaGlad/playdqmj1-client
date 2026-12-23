use playdqmj1_core::sim::{BattleWinner, LogEvent};

use crate::events::EVERY;

pub struct Draws(pub u32);

impl Draws {
    pub fn below(&mut self, sides: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 16) % sides
    }

    fn slot(&mut self) -> u8 {
        self.below(9) as u8
    }

    pub fn log(&mut self) -> Vec<LogEvent> {
        (0..self.below(12)).map(|_| self.event()).collect()
    }

    fn event(&mut self) -> LogEvent {
        let mut event = EVERY[self.below(19) as usize];
        match &mut event {
            LogEvent::ActionStarted { actor: slot, .. }
            | LogEvent::ActionLost { actor: slot, .. }
            | LogEvent::Missed { target: slot, .. }
            | LogEvent::Fainted { target: slot }
            | LogEvent::Revived { target: slot }
            | LogEvent::Left { target: slot } => *slot = self.slot(),
            LogEvent::Damaged { target, amount, .. } | LogEvent::Healed { target, amount, .. } => {
                *target = self.slot();
                *amount = self.below(40) as u16;
            }
            LogEvent::MpChanged { target, delta, .. } => {
                *target = self.slot();
                *delta = self.below(40) as i16 - 20;
            }
            LogEvent::TurnEnded { .. } if self.below(6) == 0 => {
                event = LogEvent::BattleEnded {
                    winner: BattleWinner::Draw,
                };
            }
            _ => {}
        }
        event
    }
}
