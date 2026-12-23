use playdqmj1_core::proto::Board;
use playdqmj1_core::sim::{
    ActionKind, BattleWinner, ChangeSource, Effect, LogEvent, LossCause, LostCause, MAX_LOG_EVENTS,
    MissCause, SideEffect,
};
use playdqmj1_stage::{Gap, LONGEST_SCRIPT, Moment, OPAQUE, Phase, StageError};

use crate::fixture::{
    Fault, Files, ally, board, foe, script, stage_awaiting_orders, steps, usual_board,
};

const BLOW: LogEvent = LogEvent::ActionStarted {
    actor: 5,
    target: 0,
    kind: ActionKind::Attack,
};
const WOUND: LogEvent = LogEvent::Damaged {
    target: 0,
    amount: 28,
    source: ChangeSource::Action,
    critical: false,
};
const FALL: LogEvent = LogEvent::Fainted { target: 0 };
const END: LogEvent = LogEvent::TurnEnded { turn: 0 };

fn openings(moments: &[Moment]) -> Vec<u32> {
    let mut since: Vec<_> = moments
        .iter()
        .filter_map(|moment| moment.caption.map(|caption| caption.since))
        .collect();
    since.dedup();
    since
}

#[test]
fn a_turn_keeps_the_steps_of_the_original() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let mut stage = stage_awaiting_orders(&usual_board(28)?, 1, &tables)?;
    stage.play(script(&[BLOW, WOUND, FALL, BLOW, END], &usual_board(0)?)?)?;
    assert_eq!(stage.moment().phase, Phase::Orders);
    let moments = steps(&mut stage, &tables, 200);
    let (window, applied, rest) = (26, 1, 30);
    let next = window + applied;
    let wound = 1 + next;
    let fall = wound + next;
    let second = fall + next + rest;
    let end = second + next;
    assert_eq!(openings(&moments), [1, wound, fall, second, end]);

    let first = |found: &dyn Fn(&Moment) -> bool| {
        let moment = moments.iter().find(|moment| found(moment));
        moment.map(|moment| moment.step)
    };
    let hp = |moment: &Moment| {
        moment.actors[0]
            .and_then(|one| one.vitals)
            .map(|one| one.hp)
    };
    let opacity = |moment: &Moment| moment.actors[0].map(|actor| actor.opacity);
    assert_eq!(first(&|moment| hp(moment) == Some(0)), Some(fall));
    assert_eq!(
        first(&|moment| opacity(moment) == Some(0)),
        Some(fall + next)
    );
    assert_eq!(
        first(&|moment| moment.phase == Phase::Orders),
        Some(end + next)
    );
    assert!(moments.iter().all(|moment| moment.gaps.iter().count() == 0));
    let unstaged: u16 = moments.iter().map(|moment| moment.unstaged).sum();
    assert_eq!(unstaged, 5);
    Ok(())
}

const HEAL: LogEvent = LogEvent::Healed {
    target: 0,
    amount: 4,
    source: ChangeSource::Action,
};
const WASTE: LogEvent = LogEvent::Missed {
    target: 4,
    cause: MissCause::NoEffect,
};
const COST: LogEvent = LogEvent::MpChanged {
    target: 0,
    delta: -3,
    source: ChangeSource::Cost,
};

const fn starts(actor: u8) -> LogEvent {
    LogEvent::ActionStarted {
        actor,
        target: 4,
        kind: ActionKind::Attack,
    }
}

const fn loses(actor: u8) -> LogEvent {
    LogEvent::ActionLost {
        actor,
        cause: LostCause::Sleep,
    }
}

const fn item(actor: u8) -> LogEvent {
    LogEvent::ItemUsed {
        actor,
        item_id: 1,
        consumed: true,
    }
}

const fn sheds(target: u8, effect: Effect, cause: LossCause) -> LogEvent {
    LogEvent::EffectLost {
        target,
        effect,
        cause,
    }
}

fn limits() -> Vec<(Vec<LogEvent>, Vec<usize>)> {
    let wakes = sheds(5, Effect::Sleep, LossCause::Expired);
    let over = LogEvent::SideEffectChanged {
        side: 0,
        effect: SideEffect::Seal,
        active: false,
    };
    vec![
        (vec![BLOW, WOUND, END], vec![]),
        (vec![BLOW, WOUND, starts(1), WASTE, END], vec![2]),
        (vec![HEAL, item(3), BLOW, WOUND, END], vec![2]),
        (vec![HEAL, item(3), WASTE, item(7), BLOW, END], vec![2, 4]),
        (vec![HEAL, item(3), wakes, loses(5), END], vec![2]),
        (vec![HEAL, item(3), END], vec![]),
        (vec![HEAL, item(3), over, END], vec![]),
        (vec![BLOW, WOUND, HEAL, item(3), starts(1), END], vec![4]),
        (vec![BLOW, WOUND, wakes, loses(5), END], vec![2]),
        (vec![BLOW, WOUND, COST, loses(0), END], vec![2]),
        (vec![starts(0), COST, loses(0), END], vec![2]),
        (vec![starts(0), COST, COST, loses(0), END], vec![2]),
        (vec![starts(1), COST, loses(1), END], vec![2]),
        (vec![BLOW, wakes, loses(4), END], vec![2]),
        (
            vec![BLOW, sheds(1, Effect::Sleep, LossCause::Hit), loses(1), END],
            vec![2],
        ),
        (
            vec![BLOW, sheds(1, Effect::Dodge, LossCause::Expired), loses(1)],
            vec![2],
        ),
        (
            vec![
                BLOW,
                loses(1),
                sheds(1, Effect::Stun, LossCause::Expired),
                END,
            ],
            vec![1],
        ),
    ]
}

#[test]
fn a_rest_falls_between_two_actions_and_never_within_one() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let foes = [0, 1, 4, 5, 6].map(|slot| foe(slot, true));
    let own = [4, 5, 6].map(|slot| ally(slot, 28));
    for start in [
        usual_board(28)?,
        board(&own, &foes[..2])?,
        board(&[], &foes)?,
    ] {
        for (log, limits) in limits() {
            if start.viewer() != 0 && log.contains(&COST) {
                continue;
            }
            let mut stage = stage_awaiting_orders(&start, 1, &tables)?;
            stage.play(script(&log, &start)?)?;
            let mut skipped = stage.clone();
            let begun = openings(&steps(&mut stage, &tables, 400));
            let waits: Vec<_> = begun.windows(2).map(|pair| pair[1] - pair[0]).collect();
            let expected = (1..log.len()).map(|rank| if limits.contains(&rank) { 57 } else { 27 });
            assert!(waits.iter().copied().eq(expected), "{waits:?}: {log:?}");

            let ends = limits.iter().copied().chain([log.len()]);
            let mut done = 0;
            for end in ends {
                let moment = skipped.skip(&tables);
                assert_eq!(usize::from(moment.unstaged), end - done, "{log:?}");
                done = end;
            }
            assert_eq!(skipped.moment().phase, Phase::Orders);
        }
    }
    Ok(())
}

#[test]
fn an_event_awaits_its_key_at_the_last_setting() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let start = usual_board(28)?;
    let mut stage = stage_awaiting_orders(&start, 7, &tables)?;
    stage.play(script(&[END], &start)?)?;
    let moments = steps(&mut stage, &tables, 500);
    let awaits = |moment: &Moment| moment.caption.map(|caption| caption.awaits_key);
    assert_eq!(awaits(&moments[0]), Some(false));
    assert!(moments[1..].iter().all(|one| awaits(one) == Some(true)));
    assert_eq!(awaits(stage.step(&tables, true)), Some(false));
    let last = steps(&mut stage, &tables, 2);
    assert_eq!(last[1].phase, Phase::Orders);
    Ok(())
}

#[test]
fn a_skip_reports_every_grave_gap_before_it_says_crowded() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let start = usual_board(28)?;
    let gaps = |log: &[LogEvent], after: &Board| -> Result<_, Fault> {
        let mut stage = stage_awaiting_orders(&start, 1, &tables)?;
        stage.play(script(log, after)?)?;
        let moment = stage.skip(&tables);
        Ok((moment.gaps.iter().collect::<Vec<_>>(), moment.unstaged))
    };
    let many = [[BLOW].as_slice(), &[WASTE; 30]].concat();
    let drift = vec![Gap::VitalsDrift { slot: 0 }];
    assert_eq!(gaps(&many, &usual_board(3)?)?, (drift, 31));

    let lost = [LogEvent::Fainted { target: 2 }; 9];
    let unknown = Gap::UnknownFighter { slot: 2 };
    assert_eq!(gaps(&lost[..8], &start)?, (vec![unknown; 8], 8));
    let crowded = [[unknown; 7].as_slice(), &[Gap::Crowded]].concat();
    assert_eq!(gaps(&lost, &start)?, (crowded, 9));
    Ok(())
}

#[test]
fn a_monster_healed_without_its_return_is_settled() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let mut stage = stage_awaiting_orders(&usual_board(28)?, 1, &tables)?;
    stage.play(script(&[FALL, HEAL], &usual_board(4)?)?)?;
    let moment = stage.skip(&tables);
    let gaps: Vec<_> = moment.gaps.iter().collect();
    assert_eq!(gaps, [Gap::VitalsDrift { slot: 0 }]);
    assert_eq!(moment.actors[0].map(|actor| actor.opacity), Some(OPAQUE));
    Ok(())
}

#[test]
fn an_empty_script_only_settles() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let mut stage = stage_awaiting_orders(&usual_board(28)?, 1, &tables)?;
    let after = board(
        &[ally(0, 3), ally(1, 28)],
        &[foe(4, true), foe(5, false), foe(6, true)],
    )?;
    stage.play(script(&[], &after)?)?;
    let moment = *stage.step(&tables, false);
    assert_eq!(
        (moment.phase, moment.step, moment.caption),
        (Phase::Orders, 1, None)
    );
    let gaps: Vec<_> = moment.gaps.iter().collect();
    assert_eq!(gaps, [0, 5].map(|slot| Gap::VitalsDrift { slot }));
    let shown = moment.actors[0].and_then(|actor| actor.vitals);
    assert_eq!(shown.map(|vitals| vitals.hp), Some(3));
    assert_eq!(moment.actors[5].map(|actor| actor.opacity), Some(0));
    Ok(())
}

#[test]
fn an_own_monster_that_left_stays_away() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let start = usual_board(28)?;
    let mut stage = stage_awaiting_orders(&start, 1, &tables)?;
    for log in [[LogEvent::Left { target: 0 }].as_slice(), &[END]] {
        stage.play(script(log, &start)?)?;
        let gaps: Vec<_> = stage.skip(&tables).gaps.iter().collect();
        assert_eq!(gaps, []);
        let opacity = stage.moment().actors[0].map(|actor| actor.opacity);
        assert_eq!(opacity, Some(0));
    }
    Ok(())
}

#[test]
fn a_monster_revived_after_it_left_stands_again() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let start = usual_board(28)?;
    let mut stage = stage_awaiting_orders(&start, 1, &tables)?;
    let log = [
        LogEvent::Left { target: 0 },
        LogEvent::Revived { target: 0 },
    ];
    stage.play(script(&log, &start)?)?;
    let moment = stage.skip(&tables);
    assert_eq!(moment.gaps.iter().count(), 0);
    assert_eq!(moment.actors[0].map(|actor| actor.opacity), Some(OPAQUE));
    Ok(())
}

#[test]
fn a_fall_or_a_return_that_was_not_told_is_settled() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let mut stage = stage_awaiting_orders(&usual_board(28)?, 1, &tables)?;
    for (hp, opacity) in [(0, 0), (9, OPAQUE)] {
        stage.play(script(&[], &usual_board(hp)?)?)?;
        let moment = stage.step(&tables, false);
        let gaps: Vec<_> = moment.gaps.iter().collect();
        assert_eq!(gaps, [Gap::VitalsDrift { slot: 0 }]);
        assert_eq!(moment.actors[0].map(|actor| actor.opacity), Some(opacity));
    }
    Ok(())
}

#[test]
fn a_script_plays_alone_and_in_its_own_battle() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let start = usual_board(28)?;
    let mut stage = stage_awaiting_orders(&start, 1, &tables)?;
    let foes = [4, 5, 6].map(|slot| foe(slot, true));
    let mut stranger = foes;
    stranger[2].species_id = 9;
    let team = [ally(0, 28), ally(1, 28)];
    let watched = [foe(0, true), foe(1, true), foes[0], foes[1], foes[2]];
    for other in [
        board(&team, &foes[..2])?,
        board(&team[..1], &foes)?,
        board(&team, &stranger)?,
        board(&[], &watched)?,
    ] {
        let refusal = stage.play(script(&[], &other)?);
        assert_eq!(refusal, Err(StageError::OtherBattle));
    }
    let mut twin = foe(0, true);
    twin.species_id = 5;
    let mut own = ally(4, 28);
    own.species_id = 7;
    let duel = board(&[ally(0, 28)], &[foe(4, true)])?;
    let across = board(&[own], &[twin])?;
    let mut duelling = stage_awaiting_orders(&duel, 1, &tables)?;
    let watched = board(&[], &[twin, foe(4, true)])?;
    for other in [across, watched] {
        let refusal = duelling.play(script(&[], &other)?);
        assert_eq!(refusal, Err(StageError::OtherBattle));
    }
    assert_eq!(duelling.play(script(&[], &duel)?), Ok(()));

    stage.play(script(&[END], &start)?)?;
    let busy = Err(StageError::NotAwaitingOrders);
    assert_eq!(stage.play(script(&[], &start)?), busy);
    stage.step(&tables, false);
    assert_eq!(stage.play(script(&[], &start)?), busy);
    stage.skip(&tables);
    assert_eq!(stage.play(script(&[], &start)?), Ok(()));
    let said = [
        StageError::NotAwaitingOrders.to_string(),
        StageError::OtherBattle.to_string(),
    ];
    assert_eq!(
        said,
        [
            "a script plays only while orders are awaited",
            "the script tells of other fighters or to another viewer",
        ]
    );
    Ok(())
}

#[test]
fn an_ended_battle_stays_over() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let start = usual_board(28)?;
    let mut stage = stage_awaiting_orders(&start, 0, &tables)?;
    let winner = BattleWinner::Draw;
    let log = [END, LogEvent::BattleEnded { winner }, END];
    stage.play(script(&log, &start)?)?;
    let phases: Vec<_> = steps(&mut stage, &tables, 100)
        .iter()
        .map(|moment| moment.phase)
        .collect();
    let expected = [
        [Phase::Action; 19].as_slice(),
        &[Phase::Closing; 38],
        &[Phase::Over; 43],
    ];
    assert_eq!(phases, expected.concat());
    let refusal = stage.play(script(&[], &start)?);
    assert_eq!(refusal, Err(StageError::NotAwaitingOrders));
    Ok(())
}

#[test]
fn an_unknown_fighter_gets_a_line_and_changes_no_one() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let start = usual_board(28)?;
    let mut stage = stage_awaiting_orders(&start, 0, &tables)?;
    let actors = stage.moment().actors;
    let log = [2, 8, 200].map(|target| LogEvent::Fainted { target });
    stage.play(script(&log, &start)?)?;
    let moments = steps(&mut stage, &tables, 60);
    let unknown: Vec<_> = moments
        .iter()
        .flat_map(|moment| moment.gaps.iter())
        .collect();
    assert_eq!(
        unknown,
        [2, 8, 200].map(|slot| Gap::UnknownFighter { slot })
    );
    assert_eq!(openings(&moments).len(), 3);
    assert!(moments.iter().all(|moment| moment.actors == actors));
    Ok(())
}

#[test]
fn the_longest_script_ends_within_its_bound() -> Result<(), Fault> {
    assert_eq!(LONGEST_SCRIPT, 62_081);
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let start = usual_board(28)?;
    let mut stage = stage_awaiting_orders(&start, 6, &tables)?;
    stage.play(script(&[BLOW; MAX_LOG_EVENTS], &start)?)?;
    let last = (1..=LONGEST_SCRIPT).find(|_| stage.step(&tables, false).phase == Phase::Orders);
    assert_eq!(last, Some(LONGEST_SCRIPT - 30));
    Ok(())
}
