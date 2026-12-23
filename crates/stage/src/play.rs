use playdqmj1_core::proto::ShownEvent;
use playdqmj1_core::sim::{LogEvent, MAX_LOG_EVENTS, Outline};

use crate::actors::{Change, settle, subject};
use crate::gap::Gap;
use crate::moment::{Line, Moment, Phase};
use crate::script::Script;
use crate::window::{LONGEST_EVENT_WINDOW, Reader, Window};

const BEFORE_ACTION: u16 = 30;
const APPLYING: u16 = 1;

pub const LONGEST_SCRIPT: usize =
    1 + MAX_LOG_EVENTS * (LONGEST_EVENT_WINDOW + APPLYING + BEFORE_ACTION) as usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Beat {
    Due,
    Rest(u16),
    Said(Window),
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Play {
    script: Script,
    rank: usize,
    beat: Beat,
}

impl Play {
    pub const fn new(script: Script) -> Self {
        Self {
            script,
            rank: 0,
            beat: Beat::Due,
        }
    }

    pub fn is_before_an_action(&self) -> bool {
        self.beat == Beat::Rest(1)
    }

    pub fn step(&mut self, moment: &mut Moment, reader: Reader<'_, '_>) -> bool {
        match &mut self.beat {
            Beat::Rest(left @ 2..) => {
                *left -= 1;
                return true;
            }
            Beat::Said(window) => {
                if !window.step(moment, reader) {
                    self.beat = Beat::Closed;
                    moment.clear_numbers();
                }
                return true;
            }
            Beat::Closed => {
                self.apply(moment);
                self.rank += 1;
                if self.next().is_some_and(opens_an_action) {
                    self.beat = Beat::Rest(BEFORE_ACTION);
                    return true;
                }
            }
            Beat::Due | Beat::Rest(_) => {}
        }
        self.say(moment)
    }

    fn next(&self) -> Option<ShownEvent> {
        self.script.events().get(self.rank).copied()
    }

    fn say(&mut self, moment: &mut Moment) -> bool {
        let Some(event) = self.next() else {
            settle(moment, self.script.after());
            moment.phase = if moment.phase == Phase::Closing {
                Phase::Over
            } else {
                Phase::Orders
            };
            return false;
        };
        if moment.phase != Phase::Closing {
            moment.phase = match event {
                ShownEvent::Told(LogEvent::BattleEnded { .. }) => Phase::Closing,
                _ => Phase::Action,
            };
        }
        let window = Window::open(Line::Event(event), moment.step);
        window.show(moment);
        self.beat = Beat::Said(window);
        self.report(event, moment);
        true
    }

    fn report(&self, event: ShownEvent, moment: &mut Moment) {
        let rank = self.rank.try_into().unwrap_or(u16::MAX);
        moment.note(Gap::UnstagedEvent { rank });
        let Some(slot) = subject(event) else {
            return;
        };
        let number = Change::of(event).number(moment.step);
        match moment.actor_mut(slot) {
            Some(actor) => actor.number = number,
            None => moment.note(Gap::UnknownFighter { slot }),
        }
    }

    fn apply(&self, moment: &mut Moment) {
        let Some(event) = self.next() else {
            return;
        };
        if let Some(actor) = subject(event).and_then(|slot| moment.actor_mut(slot)) {
            Change::of(event).apply(actor);
        }
    }
}

const fn opens_an_action(event: ShownEvent) -> bool {
    matches!(
        event,
        ShownEvent::Told(
            LogEvent::ActionStarted { .. }
                | LogEvent::ActionLost { .. }
                | LogEvent::ItemUsed { .. }
        ) | ShownEvent::Outlined(Outline::ItemUsed { .. })
    )
}
