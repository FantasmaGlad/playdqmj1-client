use playdqmj1_core::sim::{ActionKind, BattleWinner, ChangeSource, LogEvent, MAX_LOG_EVENTS};
use playdqmj1_stage::{Gap, LONGEST_SCRIPT, Moment, OPAQUE, Phase, StageError};

use crate::events::EVERY;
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
    let drifts = moments.iter().flat_map(|moment| moment.gaps.iter());
    assert!(
        drifts
            .into_iter()
            .all(|gap| matches!(gap, Gap::UnstagedEvent { .. }))
    );
    Ok(())
}

#[test]
fn only_an_action_waits_for_the_one_before() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let foes = [foe(0, true), foe(4, true)];
    for start in [usual_board(28)?, board(&[], &foes)?] {
        for event in EVERY {
            let price = matches!(event, LogEvent::MpChanged { delta: ..0, .. });
            if price && start.viewer() != 0 {
                continue;
            }
            let mut stage = stage_awaiting_orders(&start, 1, &tables)?;
            stage.play(script(&[END, event], &start)?)?;
            let action = matches!(
                event,
                LogEvent::ActionStarted { .. }
                    | LogEvent::ActionLost { .. }
                    | LogEvent::ItemUsed { .. }
            );
            let second = if action { 58 } else { 28 };
            let begun = openings(&steps(&mut stage, &tables, 90));
            assert_eq!(begun, [1, second], "{event:?}");
        }
    }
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
        assert_eq!(gaps, [Gap::UnstagedEvent { rank: 0 }]);
        let opacity = stage.moment().actors[0].map(|actor| actor.opacity);
        assert_eq!(opacity, Some(0));
    }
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
        .filter(|gap| !matches!(gap, Gap::UnstagedEvent { .. }))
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
