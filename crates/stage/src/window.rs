use playdqmj1_core::formats::MessageSections;
use playdqmj1_core::formats::text::{TextCommand, TextToken, TextTokens};

use crate::gap::Gap;
use crate::moment::{Caption, Line, Moment, Sound};
use crate::pace::{LONGEST_PAUSE, MessageSpeed};

pub const MAX_WAITS: u8 = 8;

const WRITING: u16 = 1;
const CLOSING: u16 = 1;

pub(crate) const LONGEST_EVENT_WINDOW: u16 = WRITING + LONGEST_PAUSE + CLOSING;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hold {
    Steps(u16),
    Key,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Wait(Hold),
    NextPage,
    Play(Sound),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Window {
    caption: Caption,
    hold: Hold,
    read: usize,
    waits: u8,
    closing: bool,
}

impl Window {
    pub const fn open(line: Line, now: u32) -> Self {
        Self {
            caption: Caption {
                line,
                since: now,
                awaits_key: false,
            },
            hold: Hold::Steps(WRITING),
            read: 0,
            waits: 0,
            closing: false,
        }
    }

    pub fn show(&self, moment: &mut Moment) {
        moment.caption = Some(Caption {
            awaits_key: self.hold == Hold::Key,
            ..self.caption
        });
    }

    pub fn step(&mut self, moment: &mut Moment, reader: Reader<'_, '_>) -> bool {
        let still_open = self.advance(moment, reader);
        if still_open {
            self.show(moment);
        } else {
            moment.caption = None;
        }
        still_open
    }

    fn advance(&mut self, moment: &mut Moment, reader: Reader<'_, '_>) -> bool {
        match self.hold {
            Hold::Steps(left @ 2..) => {
                self.hold = Hold::Steps(left - 1);
                true
            }
            Hold::Key if !reader.confirm => true,
            Hold::Key | Hold::Steps(_) => !self.closing && self.read_on(moment, reader),
        }
    }

    fn read_on(&mut self, moment: &mut Moment, reader: Reader<'_, '_>) -> bool {
        let pause = reader.speed.pause_steps().map_or(Hold::Key, Hold::Steps);
        let wait = match self.caption.line {
            Line::Event(_) => (self.waits == 0).then_some(pause),
            Line::Message { section, index, .. } => {
                if let Some(raw) = reader.messages.raw(section.into(), index.into()) {
                    self.read_message(raw, pause, moment)
                } else {
                    moment.note(Gap::MissingMessage { section, index });
                    None
                }
            }
        };
        if let Some(hold) = wait {
            self.waits += 1;
            self.hold = hold;
        } else {
            self.closing = true;
            self.hold = Hold::Steps(CLOSING);
        }
        wait.is_some() || self.waits > 0
    }

    fn read_message(&mut self, raw: &[u8], pause: Hold, moment: &mut Moment) -> Option<Hold> {
        for token in TextTokens::new(raw).skip(self.read) {
            self.read += 1;
            let Ok(token) = token else {
                self.report_broken(moment);
                return None;
            };
            match mark_of(token, pause) {
                Some(Mark::Wait(_)) if self.waits == MAX_WAITS => {
                    self.report_broken(moment);
                    return None;
                }
                Some(Mark::Wait(hold)) => return Some(hold),
                Some(Mark::NextPage) => self.turn_page(moment.step),
                Some(Mark::Play(sound)) => moment.hear(sound),
                None => {}
            }
        }
        None
    }

    const fn turn_page(&mut self, now: u32) {
        if let Line::Message { page, .. } = &mut self.caption.line {
            *page = page.saturating_add(1);
        }
        self.caption.since = now;
    }

    fn report_broken(&self, moment: &mut Moment) {
        if let Line::Message { section, index, .. } = self.caption.line {
            moment.note(Gap::BrokenMessage { section, index });
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Reader<'t, 'a> {
    pub messages: &'t MessageSections<'a>,
    pub speed: MessageSpeed,
    pub confirm: bool,
}

fn mark_of(token: TextToken, pause: Hold) -> Option<Mark> {
    let TextToken::Command(command) = token else {
        return None;
    };
    let number = command.arguments().first().copied().map(u16::from);
    match command.code() {
        TextCommand::PAUSE => Some(Mark::Wait(pause)),
        TextCommand::AWAIT_KEY | TextCommand::ASK => Some(Mark::Wait(Hold::Key)),
        TextCommand::CLEAR => Some(Mark::NextPage),
        TextCommand::PLAY_STREAM => number.map(Sound::Stream).map(Mark::Play),
        TextCommand::PLAY_MUSIC => number.map(Sound::Music).map(Mark::Play),
        TextCommand::PLAY_SOUND => number.map(Sound::Sequence).map(Mark::Play),
        _ => None,
    }
}
