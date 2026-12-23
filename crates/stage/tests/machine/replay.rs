use playdqmj1_core::proto::Board;
use playdqmj1_core::sim::LogEvent;
use playdqmj1_stage::{Few, Gap, LONGEST_SCRIPT, Moment, Pace, Phase, Sound, Stage, StageTables};

use crate::draws::Draws;
use crate::events::EVERY;
use crate::fixture::{
    Fault, Files, NEXT_PAGE, PAUSE, ally, board, foe, opening, script, usual_board,
};

const SEEDS: u32 = 200;
const ORDERED_AT: usize = 140;
const ENTRANCE: [u8; 10] = [0xE7, 9, PAUSE, NEXT_PAGE, 0xE6, 40, 0xE5, 3, PAUSE, 0xFC];

fn viewed(seed: u32) -> Result<Board, Fault> {
    let foes = [0, 1, 4, 5, 6].map(|slot| foe(slot, true));
    let own = [4, 5, 6].map(|slot| ally(slot, 28));
    Ok(match seed % 3 {
        0 => usual_board(28)?,
        1 => board(&own, &foes[..2])?,
        _ => board(&[], &foes)?,
    })
}

fn is_at_rest(stage: &Stage) -> bool {
    matches!(stage.moment().phase, Phase::Orders | Phase::Over)
}

fn open(seed: u32, tables: &StageTables<'_>) -> Result<Stage, Fault> {
    let setting = (seed % 7) as u8;
    Ok(Stage::open(opening(&viewed(seed)?, setting)?, tables))
}

fn order(stage: &mut Stage, seed: u32) -> Result<(), Fault> {
    Ok(stage.play(script(&Draws(seed).log(), &viewed(seed)?)?)?)
}

fn whole_turn(seed: u32, tables: &StageTables<'_>) -> Result<Vec<Moment>, Fault> {
    let mut stage = open(seed, tables)?;
    let mut moments = vec![*stage.moment()];
    moments.extend((1..=ORDERED_AT).map(|_| *stage.step(tables, false)));
    assert!(is_at_rest(&stage));
    order(&mut stage, seed)?;
    for _ in 0..LONGEST_SCRIPT {
        moments.push(*stage.step(tables, false));
        if is_at_rest(&stage) && moments.len() % 4 == 1 {
            return Ok(moments);
        }
    }
    Err(format!("the script of seed {seed} does not end").into())
}

#[test]
fn every_pace_gives_the_same_moments_to_the_same_steps() -> Result<(), Fault> {
    let files = Files::new(&ENTRANCE);
    let tables = files.tables()?;
    for seed in 0..SEEDS {
        let expected = whole_turn(seed, &tables)?;
        assert!(
            (0..)
                .zip(&expected)
                .all(|(step, moment)| moment.step == step)
        );
        for pace in [Pace::Original, Pace::Double, Pace::Quadruple] {
            let mut stage = open(seed, &tables)?;
            let mut played = vec![*stage.moment()];
            while played.len() < expected.len() {
                if played.len() == ORDERED_AT + 1 {
                    order(&mut stage, seed)?;
                }
                for _ in 0..pace.steps() {
                    played.push(*stage.step(&tables, false));
                }
            }
            assert_eq!(played, expected, "{seed}, {pace:?}");
        }
    }
    Ok(())
}

#[test]
fn a_copy_taken_at_any_step_goes_on_alike() -> Result<(), Fault> {
    let files = Files::new(&ENTRANCE);
    let tables = files.tables()?;
    for seed in 0..SEEDS {
        let expected = whole_turn(seed, &tables)?;
        let mut stage = open(seed, &tables)?;
        for (step, moment) in expected.iter().enumerate().skip(1) {
            let mut copy = stage.clone();
            assert_eq!(copy, stage, "{seed}: {step}");
            assert_eq!(copy.step(&tables, false), moment, "{seed}: {step}");
            assert_eq!(stage.step(&tables, false), moment, "{seed}: {step}");
            stage = copy;
            if step == ORDERED_AT {
                order(&mut stage, seed)?;
            }
        }
    }
    Ok(())
}

fn silent(moment: &Moment) -> Moment {
    Moment {
        sounds: Few::EMPTY,
        gaps: Few::EMPTY,
        ..*moment
    }
}

#[test]
fn a_skip_from_any_step_ends_on_the_values_of_the_whole() -> Result<(), Fault> {
    let files = Files::new(&ENTRANCE);
    let tables = files.tables()?;
    for seed in 0..SEEDS {
        let expected = whole_turn(seed, &tables)?;
        let mut stage = open(seed, &tables)?;
        for step in 1..expected.len() {
            stage.step(&tables, false);
            if step == ORDERED_AT {
                order(&mut stage, seed)?;
            }
            if step % 13 != 0 && step != ORDERED_AT {
                continue;
            }
            let mut skipped = stage.clone();
            for _ in 0..12 {
                let moment = *skipped.skip(&tables);
                assert!(moment.caption.is_none());
                assert_eq!(silent(&moment), silent(&expected[moment.step as usize]));
            }
            assert!(is_at_rest(&skipped), "{seed}: {step}");
        }
    }
    Ok(())
}

#[test]
fn a_skip_stops_before_the_next_action() -> Result<(), Fault> {
    let files = Files::new(&ENTRANCE);
    let tables = files.tables()?;
    let start = usual_board(28)?;
    let mut stage = Stage::open(opening(&start, 0)?, &tables);
    let entered = *stage.skip(&tables);
    let sounds: Vec<_> = entered.sounds.iter().collect();
    assert_eq!(
        (entered.phase, sounds),
        (Phase::Orders, vec![Sound::Music(40)])
    );
    let log = [
        EVERY[0],
        EVERY[2],
        EVERY[1],
        LogEvent::TurnEnded { turn: 0 },
    ];
    stage.play(script(&log, &start)?)?;
    let first = *stage.skip(&tables);
    assert_eq!((first.phase, first.caption), (Phase::Action, None));
    assert_eq!(first.step - entered.step, 1 + 19 + 19 + 29);
    let hp = first.actors[0].and_then(|actor| actor.vitals);
    assert_eq!(hp.map(|vitals| vitals.hp), Some(23));
    let gaps: Vec<_> = first.gaps.iter().collect();
    assert_eq!(gaps, [0, 1].map(|rank| Gap::UnstagedEvent { rank }));
    let second = *stage.skip(&tables);
    assert_eq!(second.phase, Phase::Orders);
    assert_eq!(second.step - first.step, 1 + 19 + 19);
    let idle = *stage.skip(&tables);
    assert_eq!(idle, silent(&second));
    Ok(())
}

#[test]
fn a_skip_passes_every_key() -> Result<(), Fault> {
    let files = Files::new(&ENTRANCE);
    let tables = files.tables()?;
    let start = usual_board(28)?;
    let mut stage = Stage::open(opening(&start, 7)?, &tables);
    assert_eq!(stage.skip(&tables).phase, Phase::Orders);
    stage.play(script(&EVERY, &start)?)?;
    for _ in 0..EVERY.len() {
        stage.skip(&tables);
    }
    assert_eq!(stage.moment().phase, Phase::Over);
    let gaps = stage.moment().gaps;
    assert_eq!(gaps.iter().count(), 0);
    Ok(())
}
