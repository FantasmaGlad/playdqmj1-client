use core::fmt;

use playdqmj1_core::sim::item_slot;

use crate::actors::{Absences, enter};
use crate::few::Few;
use crate::fx::{Fx, Point};
use crate::gap::Gap;
use crate::moment::{Camera, Fill, Line, Moment, Phase, Sound};
use crate::opening::{Figure, Master, Opening};
use crate::play::Play;
use crate::script::Script;
use crate::tables::StageTables;
use crate::window::{Reader, Window};

const ENTRANCE_SECTION: u8 = 1;
const MASTER_APPEARS: u16 = 15;
const MENU_CAMERA: Camera = Camera {
    eye: Point {
        x: Fx::from_raw(-16_764),
        y: Fx::from_raw(10_281),
        z: Fx::from_raw(37_677),
    },
    target: Point {
        x: Fx::ZERO,
        y: Fx::from_raw(9_912),
        z: Fx::from_raw(-40_960),
    },
    since: 0,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageError {
    NotAwaitingOrders,
    OtherBattle,
}

impl fmt::Display for StageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAwaitingOrders => "a script plays only while orders are awaited",
            Self::OtherBattle => "the script tells of other fighters or to another viewer",
        })
    }
}

impl core::error::Error for StageError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    opening: Opening,
    entrance: Option<Window>,
    play: Option<Play>,
    absences: Absences,
    key_down: bool,
    moment: Moment,
}

impl Stage {
    pub fn open(opening: Opening, tables: &StageTables<'_>) -> Self {
        let mut stage = Self::set(opening, tables);
        stage.entrance = entrance(&stage.opening, tables, &mut stage.moment);
        if let Some(window) = stage.entrance {
            stage.moment.phase = Phase::Entrance;
            window.show(&mut stage.moment);
        }
        stage
    }

    pub fn resume(opening: Opening, tables: &StageTables<'_>) -> Self {
        let mut stage = Self::set(opening, tables);
        for view in stage.opening.board().allies() {
            if view.hp > 0 {
                stage.moment.note(Gap::MaybeLeft { slot: view.slot });
            }
        }
        stage
    }

    fn set(opening: Opening, tables: &StageTables<'_>) -> Self {
        let mut moment = Moment {
            step: 0,
            phase: Phase::Orders,
            actors: enter(&opening),
            camera: MENU_CAMERA,
            effects: Few::EMPTY,
            caption: None,
            sounds: Few::EMPTY,
            gaps: Few::EMPTY,
            unstaged: 0,
        };
        if let Some(music) = opening.music {
            moment.hear(Sound::Music(music));
        }
        report_missing_models(&opening, tables, &mut moment);
        Self {
            opening,
            entrance: None,
            play: None,
            absences: Absences::default(),
            key_down: false,
            moment,
        }
    }

    pub const fn moment(&self) -> &Moment {
        &self.moment
    }

    pub fn play(&mut self, script: Script) -> Result<(), StageError> {
        if self.moment.phase != Phase::Orders || self.play.is_some() {
            return Err(StageError::NotAwaitingOrders);
        }
        if !self.opening.is_the_battle_of(script.after()) {
            return Err(StageError::OtherBattle);
        }
        self.play = Some(Play::new(script));
        Ok(())
    }

    pub fn step(&mut self, tables: &StageTables<'_>, key_down: bool) -> &Moment {
        let confirm = key_down && !self.key_down;
        self.key_down = key_down;
        self.advance(tables, confirm);
        &self.moment
    }

    fn advance(&mut self, tables: &StageTables<'_>, confirm: bool) {
        let moment = &mut self.moment;
        moment.step = moment.step.wrapping_add(1);
        moment.sounds = Few::EMPTY;
        moment.gaps = Few::EMPTY;
        moment.unstaged = 0;
        let reader = Reader {
            messages: &tables.messages,
            speed: self.opening.message_speed,
            confirm,
        };
        if let Some(window) = &mut self.entrance {
            if !window.step(moment, reader) {
                self.entrance = None;
                moment.phase = Phase::Orders;
            }
        } else if let Some(play) = &mut self.play
            && !play.step(moment, &mut self.absences, reader)
        {
            self.play = None;
        }
    }

    pub fn skip(&mut self, tables: &StageTables<'_>) -> &Moment {
        let (mut music, mut gaps, mut unstaged) = (Few::EMPTY, Few::EMPTY, 0u16);
        while self.entrance.is_some() || self.play.is_some() {
            self.advance(tables, true);
            unstaged = unstaged.saturating_add(self.moment.unstaged);
            for sound in self.moment.sounds.iter() {
                if let Sound::Music(_) = sound {
                    music = Few::one(sound);
                }
            }
            for gap in self.moment.gaps.iter() {
                gaps.push_or_end_with(gap, Gap::Crowded);
            }
            if self.play.as_ref().is_some_and(Play::is_before_an_action) {
                break;
            }
        }
        self.moment.sounds = music;
        self.moment.gaps = gaps;
        self.moment.unstaged = unstaged;
        &self.moment
    }
}

fn report_missing_models(opening: &Opening, tables: &StageTables<'_>, moment: &mut Moment) {
    for (slot, figure) in (0u8..).zip(opening.figures()) {
        let look = match figure {
            None => continue,
            Some(Figure::Master(Master::Hero)) => tables.looks.hero(),
            Some(Figure::Master(Master::Model(model))) => tables.looks.master(model),
            Some(Figure::Species(species)) => tables.looks.species(species),
        };
        if look.is_none() {
            moment.note(Gap::MissingModel { slot });
        }
    }
}

fn entrance(opening: &Opening, tables: &StageTables<'_>, moment: &mut Moment) -> Option<Window> {
    let far = u8::from(opening.board().viewer() != 1);
    let master = item_slot(far);
    if moment.actor_mut(master).is_none() {
        moment.note(Gap::SilentEntrance);
        return None;
    }
    let (section, index) = (ENTRANCE_SECTION, MASTER_APPEARS);
    if tables.messages.raw(section.into(), index.into()).is_none() {
        moment.note(Gap::MissingMessage { section, index });
        return None;
    }
    let fill = Fill {
        actor: Some(master),
        ..Fill::default()
    };
    let line = Line::Message {
        section,
        index,
        page: 0,
        fill,
    };
    Some(Window::open(line, moment.step))
}
