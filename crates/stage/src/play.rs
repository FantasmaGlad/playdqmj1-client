use playdqmj1_core::proto::ShownEvent;
use playdqmj1_core::sim::{LogEvent, MAX_LOG_EVENTS};

use crate::action::follows_another;
use crate::actors::{Absences, Change, settle, subject};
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

    pub fn step(
        &mut self,
        moment: &mut Moment,
        absences: &mut Absences,
        reader: Reader<'_, '_>,
    ) -> bool {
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
                self.apply(moment, absences);
                self.rank += 1;
                if follows_another(self.script.events(), self.rank) {
                    self.beat = Beat::Rest(BEFORE_ACTION);
                    return true;
                }
            }
            Beat::Due | Beat::Rest(_) => {}
        }
        self.say(moment, *absences)
    }

    fn next(&self) -> Option<ShownEvent> {
        self.script.events().get(self.rank).copied()
    }

    fn say(&mut self, moment: &mut Moment, absences: Absences) -> bool {
        let Some(event) = self.next() else {
            settle(moment, absences, self.script.after());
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
        moment.unstaged = 1;
        report(event, moment);
        true
    }

    fn apply(&self, moment: &mut Moment, absences: &mut Absences) {
        let Some(event) = self.next() else {
            return;
        };
        let Some(slot) = subject(event) else {
            return;
        };
        if let Some(actor) = moment.actor_mut(slot) {
            let change = Change::of(event);
            change.apply(actor);
            absences.follow(slot, change);
        }
    }
}

fn report(event: ShownEvent, moment: &mut Moment) {
    let Some(slot) = subject(event) else {
        return;
    };
    let number = Change::of(event).number(moment.step);
    match moment.actor_mut(slot) {
        Some(actor) => actor.number = number,
        None => moment.note(Gap::UnknownFighter { slot }),
    }
}
