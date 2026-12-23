use playdqmj1_core::formats::staging::look::LOOK_POSTURES;
use playdqmj1_core::proto::ShownEvent;
use playdqmj1_core::sim::{ActionKind, MAX_SLOTS};

use crate::few::Few;
use crate::fx::{Fx, Point};
use crate::gap::Gap;

pub const MAX_EFFECTS: usize = 8;
pub const MAX_SOUNDS: usize = 4;
pub const MAX_GAPS: usize = 8;
pub const OPAQUE: u8 = 31;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    pub step: u32,
    pub phase: Phase,
    pub actors: [Option<Actor>; MAX_SLOTS],
    pub camera: Camera,
    pub effects: Few<EffectPlay, MAX_EFFECTS>,
    pub caption: Option<Caption>,
    pub sounds: Few<Sound, MAX_SOUNDS>,
    pub gaps: Few<Gap, MAX_GAPS>,
    pub unstaged: u16,
}

impl Moment {
    pub(crate) fn note(&mut self, gap: Gap) {
        self.gaps.push_or_end_with(gap, Gap::Crowded);
    }

    pub(crate) fn hear(&mut self, sound: Sound) {
        if self.sounds.push(sound).is_err() {
            self.note(Gap::Crowded);
        }
    }

    pub(crate) fn actor_mut(&mut self, slot: u8) -> Option<&mut Actor> {
        self.actors.get_mut(usize::from(slot))?.as_mut()
    }

    pub(crate) fn clear_numbers(&mut self) {
        for actor in self.actors.iter_mut().flatten() {
            actor.number = None;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Entrance,
    Orders,
    Action,
    Closing,
    Over,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actor {
    pub place: Point,
    pub facing: Point,
    pub posture: Posture,
    pub since: u32,
    pub opacity: u8,
    pub vitals: Option<Vitals>,
    pub number: Option<Number>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Posture(u8);

impl Posture {
    pub const IDLE: Self = Self(0);
    pub const ATTACK: Self = Self(1);
    pub const BREATH: Self = Self(2);
    pub const CAST: Self = Self(3);
    pub const HURT: Self = Self(4);

    pub fn new(rank: u8) -> Option<Self> {
        Some(Self(rank)).filter(|posture| posture.index() < LOOK_POSTURES)
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vitals {
    pub hp: u16,
    pub max_hp: u16,
    pub mp: u16,
    pub max_mp: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Number {
    pub amount: u16,
    pub kind: NumberKind,
    pub since: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberKind {
    Damage,
    Healing,
    ManaLost,
    ManaGained,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Camera {
    pub eye: Point,
    pub target: Point,
    pub since: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectPlay {
    pub file: u16,
    pub place: Point,
    pub facing: Point,
    pub scale: Fx,
    pub since: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caption {
    pub line: Line,
    pub since: u32,
    pub awaits_key: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Message {
        section: u8,
        index: u16,
        page: u8,
        fill: Fill,
    },
    Event(ShownEvent),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Fill {
    pub actor: Option<u8>,
    pub target: Option<u8>,
    pub action: Option<ActionKind>,
    pub amount: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    Sequence(u16),
    Stream(u16),
    Music(u16),
}
