use playdqmj1_core::proto::{Events, SPECTATOR_SIDE, ShownEvent};
use playdqmj1_core::sim::{
    ActionKind, BattleWinner, ChangeSource, Effect, LogEvent, LossCause, LostCause, MissCause,
    SideEffect, StatKind,
};
use playdqmj1_stage::{Gap, LONGEST_SCRIPT, Line, Number, NumberKind, OPAQUE, Phase, Stage};

use crate::fixture::{Fault, Files, ally, board, foe, script, stage_awaiting_orders, usual_board};

const SOURCE: ChangeSource = ChangeSource::Action;

pub const EVERY: [LogEvent; 20] = [
    LogEvent::ActionStarted {
        actor: 0,
        target: 4,
        kind: ActionKind::Attack,
    },
    LogEvent::ActionLost {
        actor: 5,
        cause: LostCause::Sleep,
    },
    LogEvent::Damaged {
        target: 0,
        amount: 5,
        source: SOURCE,
        critical: false,
    },
    LogEvent::Missed {
        target: 4,
        cause: MissCause::Evaded,
    },
    LogEvent::Healed {
        target: 0,
        amount: 4,
        source: SOURCE,
    },
    LogEvent::MpChanged {
        target: 0,
        delta: -3,
        source: ChangeSource::Cost,
    },
    LogEvent::MpChanged {
        target: 1,
        delta: 2,
        source: SOURCE,
    },
    LogEvent::Reflected { from: 4, onto: 0 },
    LogEvent::EffectGained {
        target: 1,
        effect: Effect::Poison,
        level: 1,
    },
    LogEvent::EffectLost {
        target: 1,
        effect: Effect::Poison,
        cause: LossCause::Cured,
    },
    LogEvent::StageChanged {
        target: 4,
        stat: StatKind::Attack,
        level: 1,
    },
    LogEvent::TensionChanged {
        target: 4,
        stage: 1,
    },
    LogEvent::SideEffectChanged {
        side: 1,
        effect: SideEffect::Headwind,
        active: true,
    },
    LogEvent::ItemUsed {
        actor: 3,
        item_id: 1,
        consumed: true,
    },
    LogEvent::ScoutAttempted {
        target: 4,
        chance_bp: 100,
        succeeded: false,
    },
    LogEvent::Fainted { target: 4 },
    LogEvent::Revived { target: 4 },
    LogEvent::Left { target: 6 },
    LogEvent::TurnEnded { turn: 0 },
    LogEvent::BattleEnded {
        winner: BattleWinner::Side(0),
    },
];

const fn kind_of(event: LogEvent) -> usize {
    match event {
        LogEvent::ActionStarted { .. } => 0,
        LogEvent::ActionLost { .. } => 1,
        LogEvent::Damaged { .. } => 2,
        LogEvent::Missed { .. } => 3,
        LogEvent::Healed { .. } => 4,
        LogEvent::MpChanged { delta: ..0, .. } => 5,
        LogEvent::MpChanged { .. } => 6,
        LogEvent::Reflected { .. } => 7,
        LogEvent::EffectGained { .. } => 8,
        LogEvent::EffectLost { .. } => 9,
        LogEvent::StageChanged { .. } => 10,
        LogEvent::TensionChanged { .. } => 11,
        LogEvent::SideEffectChanged { .. } => 12,
        LogEvent::ItemUsed { .. } => 13,
        LogEvent::ScoutAttempted { .. } => 14,
        LogEvent::Fainted { .. } => 15,
        LogEvent::Revived { .. } => 16,
        LogEvent::Left { .. } => 17,
        LogEvent::TurnEnded { .. } => 18,
        LogEvent::BattleEnded { .. } => 19,
    }
}

#[test]
fn every_event_has_a_line_and_a_gap_for_every_viewer() -> Result<(), Fault> {
    assert!(EVERY.map(kind_of).into_iter().eq(0..EVERY.len()));
    let (files, tables);
    files = Files::without_entrance();
    tables = files.tables()?;
    let foes = [0, 1, 4, 5, 6].map(|slot| foe(slot, true));
    let own = [4, 5, 6].map(|slot| ally(slot, 28));
    for start in [
        usual_board(28)?,
        board(&own, &foes[..2])?,
        board(&[], &foes)?,
    ] {
        let shown: Vec<_> = Events::new(&EVERY, start.viewer())?.iter().collect();
        assert_eq!(shown.len(), if start.viewer() == 0 { 20 } else { 19 });
        let mut stage = stage_awaiting_orders(&start, 1, &tables)?;
        stage.play(script(&EVERY, &start)?)?;
        let (mut lines, mut ranks, mut last) = (Vec::<ShownEvent>::new(), Vec::new(), None);
        for _ in 0..LONGEST_SCRIPT {
            let moment = *stage.step(&tables, false);
            let caption = moment.caption.filter(|one| Some(one.since) != last);
            if let Some(caption) = caption {
                last = Some(caption.since);
                assert_eq!(caption.since, moment.step);
                if let Line::Event(event) = caption.line {
                    lines.push(event);
                }
            }
            ranks.extend(moment.gaps.iter().filter_map(|gap| match gap {
                Gap::UnstagedEvent { rank } => Some(usize::from(rank)),
                Gap::VitalsDrift { .. } => None,
                other => Some(usize::MAX - usize::from(other == Gap::Crowded)),
            }));
        }
        assert_eq!(lines, shown);
        assert!(ranks.into_iter().eq(0..shown.len()));
        assert_eq!(stage.moment().phase, Phase::Over);
    }
    Ok(())
}

fn after_one(event: LogEvent, start_hp: u16) -> Result<(Stage, Option<Number>), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let start = usual_board(start_hp)?;
    let mut stage = stage_awaiting_orders(&start, 1, &tables)?;
    stage.play(script(&[event, LogEvent::TurnEnded { turn: 0 }], &start)?)?;
    let slot = usize::from(match event {
        LogEvent::Damaged { target, .. }
        | LogEvent::Healed { target, .. }
        | LogEvent::MpChanged { target, .. } => target,
        _ => 4,
    });
    let number = |stage: &Stage| stage.moment().actors[slot].and_then(|actor| actor.number);
    let before = stage.moment().actors[slot];
    stage.step(&tables, false);
    let shown = number(&stage);
    for _ in 0..25 {
        stage.step(&tables, false);
        assert_eq!(number(&stage), shown);
    }
    stage.step(&tables, false);
    assert_eq!(
        (number(&stage), stage.moment().actors[slot]),
        (None, before)
    );
    stage.step(&tables, false);
    Ok((stage, shown))
}

#[test]
fn a_change_shows_its_number_and_counts_after_the_window() -> Result<(), Fault> {
    let hurt = |target, amount| LogEvent::Damaged {
        target,
        amount,
        source: SOURCE,
        critical: false,
    };
    let mended = |amount| LogEvent::Healed {
        target: 0,
        amount,
        source: SOURCE,
    };
    let mana = |delta| LogEvent::MpChanged {
        target: 0,
        delta,
        source: SOURCE,
    };
    let (damage, healing) = (NumberKind::Damage, NumberKind::Healing);
    for (event, amount, kind, hp, mp) in [
        (hurt(0, 5), 5, damage, 15, 9),
        (hurt(0, 999), 999, damage, 0, 9),
        (mended(4), 4, healing, 24, 9),
        (mended(999), 999, healing, 28, 9),
        (mana(-4), 4, NumberKind::Mana, 20, 5),
        (mana(-40), 40, NumberKind::Mana, 20, 0),
        (mana(40), 40, NumberKind::Mana, 20, 12),
    ] {
        let (stage, number) = after_one(event, 20)?;
        let expected = number.map(|number| (number.amount, number.kind));
        assert_eq!(expected, Some((amount, kind)), "{event:?}");
        assert_eq!(number.map(|number| number.since), Some(1), "{event:?}");
        let vitals = stage.moment().actors[0].and_then(|actor| actor.vitals);
        assert_eq!(vitals.map(|one| (one.hp, one.mp)), Some((hp, mp)));
    }
    let (stage, number) = after_one(hurt(4, 7), 20)?;
    assert_eq!(number.map(|number| number.amount), Some(7));
    assert_eq!(
        stage.moment().actors[4].and_then(|actor| actor.vitals),
        None
    );
    Ok(())
}

#[test]
fn the_fallen_vanish_and_the_revived_return() -> Result<(), Fault> {
    let seen = |event, slot: usize| -> Result<_, Fault> {
        let (stage, number) = after_one(event, 20)?;
        assert_eq!(number, None);
        let actor = stage.moment().actors[slot].ok_or("actor")?;
        Ok((actor.opacity, actor.vitals.map(|vitals| vitals.hp)))
    };
    assert_eq!(seen(LogEvent::Fainted { target: 4 }, 4)?, (0, None));
    assert_eq!(seen(LogEvent::Left { target: 4 }, 4)?, (0, None));
    assert_eq!(seen(LogEvent::Revived { target: 4 }, 4)?, (OPAQUE, None));
    assert_eq!(seen(LogEvent::Fainted { target: 0 }, 0)?, (0, Some(0)));
    assert_eq!(seen(LogEvent::Left { target: 0 }, 0)?, (0, Some(20)));
    Ok(())
}

#[test]
fn an_amount_that_was_not_told_is_not_shown() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let foes = [0, 4].map(|slot| foe(slot, true));
    let start = board(&[], &foes)?;
    assert_eq!(start.viewer(), SPECTATOR_SIDE);
    let mut stage = stage_awaiting_orders(&start, 1, &tables)?;
    stage.play(script(&[EVERY[4], EVERY[13]], &start)?)?;
    for _ in 0..200 {
        let moment = stage.step(&tables, false);
        for actor in moment.actors.iter().flatten() {
            assert_eq!((actor.number, actor.vitals), (None, None));
        }
    }
    Ok(())
}
