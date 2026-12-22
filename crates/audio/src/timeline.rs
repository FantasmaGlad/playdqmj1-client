use crate::render::{Clock, LONGEST_RUN};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Output {
        frames: usize,
        until_first: u64,
    },
    Event {
        after: u64,
        until_frame: u64,
        game_frame: bool,
        tick: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeline {
    clock: Clock,
    until_frame: u64,
    until_tick: u64,
    until_game_frame: u64,
}

impl Timeline {
    pub const fn new(clock: Clock) -> Self {
        Self {
            clock,
            until_frame: 0,
            until_tick: 0,
            until_game_frame: 0,
        }
    }

    pub fn next(&mut self, wanted: usize) -> Moment {
        let event = self.until_tick.min(self.until_game_frame);
        if event <= self.until_frame {
            return self.reach(event);
        }
        let step = self.clock.output_frame;
        let before_event = (event - self.until_frame - 1) / step + 1;
        let frames = wanted.min(LONGEST_RUN).min(before_event as usize);
        let until_first = self.until_frame;
        self.pass(until_first + (frames.max(1) as u64 - 1) * step);
        self.until_frame = step;
        Moment::Output {
            frames,
            until_first,
        }
    }

    const fn pass(&mut self, time: u64) {
        self.until_tick -= time;
        self.until_game_frame -= time;
    }

    fn reach(&mut self, event: u64) -> Moment {
        self.pass(event);
        self.until_frame -= event;
        let (game_frame, tick) = (self.until_game_frame == 0, self.until_tick == 0);
        if game_frame {
            self.until_game_frame = self.clock.game_frame;
        }
        if tick {
            self.until_tick = self.clock.tick;
        }
        Moment::Event {
            after: event,
            until_frame: self.until_frame,
            game_frame,
            tick,
        }
    }
}
