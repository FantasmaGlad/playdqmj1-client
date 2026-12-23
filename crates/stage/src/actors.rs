use playdqmj1_core::proto::{Board, ShownEvent};
use playdqmj1_core::sim::{LogEvent, MAX_SLOTS, Outline, SIDE_SLOTS};

use crate::fx::{Fx, Point};
use crate::gap::Gap;
use crate::moment::{Actor, Moment, Number, NumberKind, OPAQUE, Posture, Vitals};
use crate::opening::{Figure, Opening};

type Places = [&'static [(i32, i32)]; 3];

const NEAR: Places = [
    &[(0, 40_960)],
    &[(-9_100, 39_940), (9_040, 39_950)],
    &[(-17_680, 36_950), (0, 40_960), (17_630, 36_970)],
];
const FAR: Places = [
    &[(0, -40_960)],
    &[(-8_670, -40_030), (8_730, -40_020)],
    &[(-17_630, -36_970), (0, -40_960), (17_680, -36_950)],
];
const MASTER: i32 = 71_680;
const CENTER: i32 = 40_960;

pub(crate) type Actors = [Option<Actor>; MAX_SLOTS];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Absences([bool; MAX_SLOTS]);

impl Absences {
    pub fn follow(&mut self, slot: u8, change: Change) {
        if let Some(absent) = self.0.get_mut(usize::from(slot)) {
            *absent = match change {
                Change::Leave => true,
                Change::Rise => false,
                _ => *absent,
            };
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    Unseen,
    Hurt(u16),
    Mend(u16),
    Mana(i16),
    Fall,
    Leave,
    Rise,
}

impl Change {
    pub fn of(event: ShownEvent) -> Self {
        let told = match event {
            ShownEvent::Told(told) => told,
            ShownEvent::Outlined(_) => return Self::Unseen,
        };
        match told {
            LogEvent::Damaged { amount, .. } => Self::Hurt(amount),
            LogEvent::Healed { amount, .. } => Self::Mend(amount),
            LogEvent::MpChanged { delta, .. } => Self::Mana(delta),
            LogEvent::Fainted { .. } => Self::Fall,
            LogEvent::Left { .. } => Self::Leave,
            LogEvent::Revived { .. } => Self::Rise,
            _ => Self::Unseen,
        }
    }

    pub const fn number(self, since: u32) -> Option<Number> {
        let (amount, kind) = match self {
            Self::Hurt(amount) => (amount, NumberKind::Damage),
            Self::Mend(amount) => (amount, NumberKind::Healing),
            Self::Mana(delta @ ..0) => (delta.unsigned_abs(), NumberKind::ManaLost),
            Self::Mana(delta) => (delta.unsigned_abs(), NumberKind::ManaGained),
            Self::Unseen | Self::Fall | Self::Leave | Self::Rise => return None,
        };
        Some(Number {
            amount,
            kind,
            since,
        })
    }

    pub fn apply(self, actor: &mut Actor) {
        match self {
            Self::Unseen => {}
            Self::Leave => actor.opacity = 0,
            Self::Fall => {
                actor.opacity = 0;
                if let Some(vitals) = &mut actor.vitals {
                    vitals.hp = 0;
                }
            }
            Self::Rise => actor.opacity = OPAQUE,
            Self::Hurt(_) | Self::Mend(_) | Self::Mana(_) => {
                if let Some(vitals) = &mut actor.vitals {
                    self.apply_to(vitals);
                }
            }
        }
    }

    fn apply_to(self, vitals: &mut Vitals) {
        match self {
            Self::Hurt(amount) => vitals.hp = vitals.hp.saturating_sub(amount),
            Self::Mend(amount) => {
                vitals.hp = vitals.hp.saturating_add(amount).min(vitals.max_hp);
            }
            Self::Mana(delta) => {
                vitals.mp = vitals.mp.saturating_add_signed(delta).min(vitals.max_mp);
            }
            Self::Unseen | Self::Fall | Self::Leave | Self::Rise => {}
        }
    }
}

pub(crate) const fn subject(event: ShownEvent) -> Option<u8> {
    let slot = match event {
        ShownEvent::Told(
            LogEvent::ActionStarted { actor: slot, .. }
            | LogEvent::ActionLost { actor: slot, .. }
            | LogEvent::ItemUsed { actor: slot, .. }
            | LogEvent::Reflected { from: slot, .. }
            | LogEvent::Damaged { target: slot, .. }
            | LogEvent::Missed { target: slot, .. }
            | LogEvent::Healed { target: slot, .. }
            | LogEvent::MpChanged { target: slot, .. }
            | LogEvent::EffectGained { target: slot, .. }
            | LogEvent::EffectLost { target: slot, .. }
            | LogEvent::StageChanged { target: slot, .. }
            | LogEvent::TensionChanged { target: slot, .. }
            | LogEvent::ScoutAttempted { target: slot, .. }
            | LogEvent::Fainted { target: slot }
            | LogEvent::Revived { target: slot }
            | LogEvent::Left { target: slot },
        )
        | ShownEvent::Outlined(
            Outline::Healed { target: slot, .. }
            | Outline::MpRestored { target: slot, .. }
            | Outline::ItemUsed { actor: slot, .. },
        ) => slot,
        ShownEvent::Told(
            LogEvent::SideEffectChanged { .. }
            | LogEvent::TurnEnded { .. }
            | LogEvent::BattleEnded { .. },
        ) => return None,
    };
    Some(slot)
}

pub(crate) fn enter(opening: &Opening) -> Actors {
    let figures = opening.figures();
    let near = near_side(opening.board());
    let (seen, mut actors) = (seen_on(opening.board()), [None; MAX_SLOTS]);
    let slots = actors.iter_mut().zip(figures).enumerate();
    for (slot, (actor, figure)) in slots {
        let Some(figure) = figure else {
            continue;
        };
        let (side, member) = (slot / SIDE_SLOTS, slot % SIDE_SLOTS);
        let first = side * SIDE_SLOTS;
        let is_species = |figure: &Option<Figure>| matches!(figure, Some(Figure::Species(_)));
        let count = |slots: &[Option<Figure>]| slots.iter().filter(|one| is_species(one)).count();
        let team = &figures[first..first + SIDE_SLOTS];
        let (x, z) = match (figure, side == near) {
            (Figure::Master(_), true) => (0, MASTER),
            (Figure::Master(_), false) => (0, -MASTER),
            (Figure::Species(_), true) => place(&NEAR, count(team), count(&team[..member])),
            (Figure::Species(_), false) => place(&FAR, count(team), count(&team[..member])),
        };
        let seen = seen[slot];
        *actor = Some(Actor {
            place: on_ground(x, z),
            facing: on_ground(0, if side == near { -CENTER } else { CENTER }),
            posture: Posture::IDLE,
            since: 0,
            opacity: seen.map_or(OPAQUE, |seen| seen.opacity),
            vitals: seen.and_then(|seen| seen.vitals),
            number: None,
        });
    }
    actors
}

pub(crate) fn settle(moment: &mut Moment, absences: Absences, after: &Board) {
    for (slot, seen) in (0u8..).zip(seen_on(after)) {
        let Some(seen) = seen else {
            continue;
        };
        let Some(actor) = &mut moment.actors[usize::from(slot)] else {
            continue;
        };
        let is_absent = absences.0[usize::from(slot)];
        let opacity = if is_absent { 0 } else { seen.opacity };
        if (actor.opacity, actor.vitals) != (opacity, seen.vitals) {
            (actor.opacity, actor.vitals) = (opacity, seen.vitals);
            moment.note(Gap::VitalsDrift { slot });
        }
    }
}

fn near_side(board: &Board) -> usize {
    usize::from(board.viewer() == 1)
}

fn place(places: &Places, count: usize, rank: usize) -> (i32, i32) {
    let team = count.checked_sub(1).and_then(|team| places.get(team));
    team.and_then(|team| team.get(rank))
        .copied()
        .unwrap_or_default()
}

const fn on_ground(x: i32, z: i32) -> Point {
    Point {
        x: Fx::from_raw(x),
        y: Fx::ZERO,
        z: Fx::from_raw(z),
    }
}

#[derive(Debug, Clone, Copy)]
struct Seen {
    opacity: u8,
    vitals: Option<Vitals>,
}

fn seen_on(board: &Board) -> [Option<Seen>; MAX_SLOTS] {
    let allies = board.allies().iter().map(|view| {
        let vitals = Vitals {
            hp: view.hp,
            max_hp: view.max_hp,
            mp: view.mp,
            max_mp: view.max_mp,
        };
        (view.slot, view.hp > 0, Some(vitals))
    });
    let foes = board
        .foes()
        .iter()
        .map(|view| (view.slot, view.alive, None));
    let mut seen = [None; MAX_SLOTS];
    for (slot, stands, vitals) in allies.chain(foes) {
        if let Some(place) = seen.get_mut(usize::from(slot)) {
            let opacity = if stands { OPAQUE } else { 0 };
            *place = Some(Seen { opacity, vitals });
        }
    }
    seen
}
