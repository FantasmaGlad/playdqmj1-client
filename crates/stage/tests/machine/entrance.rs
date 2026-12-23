use playdqmj1_stage::{Fill, Gap, Line, MAX_WAITS, Moment, Pace, Phase, Sound, Stage, StageError};

use crate::fixture::{
    ASK, AWAIT_KEY, Fault, Files, GLYPH, MUSIC, NEXT_PAGE, PAUSE, WRITE, ally, board, foe, opening,
    script, steps, usual_board,
};

fn page(moment: &Moment) -> Option<u8> {
    match moment.caption?.line {
        Line::Message { page, .. } => Some(page),
        Line::Event(_) => None,
    }
}

fn play(text: &[u8], setting: u8, count: usize) -> Result<Vec<Moment>, Fault> {
    let files = Files::new(text);
    let tables = files.tables()?;
    let mut stage = Stage::open(opening(&usual_board(28)?, setting)?, &tables);
    let first = *stage.moment();
    let mut moments = vec![first];
    moments.extend(steps(&mut stage, &tables, count));
    Ok(moments)
}

fn closing_step(moments: &[Moment]) -> Option<usize> {
    moments.iter().position(|one| one.phase == Phase::Orders)
}

fn gaps(moments: &[Moment]) -> Vec<Gap> {
    moments.iter().flat_map(|one| one.gaps.iter()).collect()
}

#[test]
fn a_window_lasts_its_pauses_and_two_steps() -> Result<(), Fault> {
    for (setting, pause) in (0u8..).zip([16, 24, 32, 40, 48, 56, 64]) {
        let moments = play(&[WRITE, GLYPH, PAUSE], setting, 200)?;
        assert_eq!(closing_step(&moments), Some(pause + 2), "{setting}");
        for (step, moment) in (0u32..).zip(&moments) {
            let open = step < u32::try_from(pause)? + 2;
            assert_eq!(moment.step, step);
            assert_eq!(moment.caption.is_some(), open, "{setting}: {step}");
            assert_eq!(moment.phase == Phase::Entrance, open);
            assert!(moment.caption.is_none_or(|caption| !caption.awaits_key));
        }
        assert_eq!(gaps(&moments), []);
    }
    let bare = play(&[WRITE, GLYPH], 1, 5)?;
    assert_eq!(closing_step(&bare), Some(1));
    Ok(())
}

#[test]
fn the_line_names_the_master_who_appears() -> Result<(), Fault> {
    let moments = play(&[WRITE, 0xD0, 0x62, PAUSE], 1, 1)?;
    let caption = moments[0].caption.ok_or("caption")?;
    let fill = Fill {
        actor: Some(7),
        ..Fill::default()
    };
    assert_eq!(
        caption.line,
        Line::Message {
            section: 1,
            index: 15,
            page: 0,
            fill,
        }
    );
    Ok(())
}

#[test]
fn a_page_begins_when_the_pause_before_it_ends() -> Result<(), Fault> {
    let text = [WRITE, GLYPH, PAUSE, NEXT_PAGE, WRITE, GLYPH, PAUSE];
    let moments = play(&text, 1, 60)?;
    assert_eq!(closing_step(&moments), Some(24 + 24 + 2));
    for (step, moment) in moments.iter().enumerate().take(50) {
        let turned = step >= 25;
        let since = moment.caption.map(|caption| caption.since);
        assert_eq!(page(moment), Some(u8::from(turned)), "{step}");
        assert_eq!(since, Some(if turned { 25 } else { 0 }), "{step}");
    }
    Ok(())
}

#[test]
fn a_line_that_awaits_a_key_waits_for_it() -> Result<(), Fault> {
    let waits = [
        (vec![WRITE, GLYPH, PAUSE], 7),
        (vec![GLYPH, AWAIT_KEY], 0),
        (vec![GLYPH, ASK], 6),
    ];
    for (text, setting) in waits {
        let files = Files::new(&text);
        let tables = files.tables()?;
        let mut stage = Stage::open(opening(&usual_board(28)?, setting)?, &tables);
        let awaits = |moment: &Moment| moment.caption.map(|caption| caption.awaits_key);
        assert_eq!(awaits(stage.moment()), Some(false));
        assert!(
            steps(&mut stage, &tables, 1_000)
                .iter()
                .all(|moment| awaits(moment) == Some(true))
        );
        assert_eq!(awaits(stage.step(&tables, true)), Some(false));
        assert_eq!(stage.step(&tables, false).phase, Phase::Orders);
    }
    Ok(())
}

#[test]
fn a_key_held_down_answers_one_wait_at_every_pace() -> Result<(), Fault> {
    let files = Files::new(&[AWAIT_KEY; 4]);
    let tables = files.tables()?;
    for pace in [Pace::Original, Pace::Double, Pace::Quadruple] {
        let mut stage = Stage::open(opening(&usual_board(28)?, 0)?, &tables);
        let mut frame = |key_down| {
            for _ in 0..pace.steps() {
                stage.step(&tables, key_down);
            }
            stage.moment().phase
        };
        frame(false);
        for _ in 0..3 {
            assert_eq!(
                [true, true, true, false].map(&mut frame),
                [Phase::Entrance; 4]
            );
        }
        frame(true);
        assert_eq!(frame(true), Phase::Orders, "{pace:?}");
    }
    Ok(())
}

#[test]
fn a_key_that_was_already_down_answers_nothing() -> Result<(), Fault> {
    let files = Files::new(&[AWAIT_KEY]);
    let tables = files.tables()?;
    let mut stage = Stage::open(opening(&usual_board(28)?, 0)?, &tables);
    for _ in 0..100 {
        assert_eq!(stage.step(&tables, true).phase, Phase::Entrance);
    }
    stage.step(&tables, false);
    stage.step(&tables, true);
    assert_eq!(stage.step(&tables, true).phase, Phase::Orders);
    Ok(())
}

#[test]
fn the_master_across_from_the_viewer_appears() -> Result<(), Fault> {
    let files = Files::new(&[PAUSE]);
    let tables = files.tables()?;
    let foes = [foe(0, true), foe(4, true)];
    for (start, master) in [
        (board(&[ally(0, 28)], &foes[1..])?, 7),
        (board(&[ally(4, 28)], &foes[..1])?, 3),
        (board(&[], &foes)?, 7),
    ] {
        let stage = Stage::open(opening(&start, 1)?, &tables);
        let line = stage.moment().caption.map(|caption| caption.line);
        let Some(Line::Message { fill, .. }) = line else {
            return Err("no line".into());
        };
        assert_eq!(fill.actor, Some(master));
    }
    Ok(())
}

#[test]
fn a_resumed_battle_awaits_orders_and_doubts_who_left() -> Result<(), Fault> {
    let files = Files::new(&[PAUSE]);
    let tables = files.tables()?;
    let team = [ally(0, 0), ally(1, 28), ally(2, 3)];
    let start = board(&team, &[foe(4, true), foe(5, false)])?;
    let mut stage = Stage::resume(opening(&start, 1)?, &tables);
    let moment = *stage.moment();
    assert_eq!((moment.phase, moment.caption), (Phase::Orders, None));
    assert_eq!(
        moment.sounds.iter().collect::<Vec<_>>(),
        [Sound::Music(MUSIC)]
    );
    assert_eq!(gaps(&[moment]), [1, 2].map(|slot| Gap::MaybeLeft { slot }));
    assert_eq!(stage.play(script(&[], &start)?), Ok(()));
    let watched = board(&[], &[foe(0, true), foe(4, true)])?;
    let stage = Stage::resume(opening(&watched, 1)?, &tables);
    assert_eq!(gaps(&[*stage.moment()]), []);
    Ok(())
}

#[test]
fn a_key_does_not_shorten_a_pause() -> Result<(), Fault> {
    let files = Files::new(&[WRITE, PAUSE]);
    let tables = files.tables()?;
    let mut stage = Stage::open(opening(&usual_board(28)?, 0)?, &tables);
    for step in 1..18 {
        assert_eq!(
            stage.step(&tables, step % 2 == 0).phase,
            Phase::Entrance,
            "{step}"
        );
    }
    assert_eq!(stage.step(&tables, true).phase, Phase::Orders);
    Ok(())
}

#[test]
fn a_line_plays_its_sounds_once() -> Result<(), Fault> {
    let text = [0xE5, 54, 0xE7, 132, PAUSE, 0xE6, 41, PAUSE];
    let moments = play(&text, 0, 60)?;
    let heard: Vec<_> = (0..)
        .zip(&moments)
        .flat_map(|(step, moment)| moment.sounds.iter().map(move |sound| (step, sound)))
        .collect();
    assert_eq!(
        heard,
        [
            (0, Sound::Music(MUSIC)),
            (1, Sound::Stream(54)),
            (1, Sound::Sequence(132)),
            (17, Sound::Music(41)),
        ]
    );
    let crowd = [0xE7, 1].repeat(5);
    let moments = play(&crowd, 0, 3)?;
    assert_eq!(moments[1].sounds.iter().count(), 4);
    assert_eq!(gaps(&moments), [Gap::Crowded]);
    Ok(())
}

#[test]
fn a_broken_line_closes_and_says_so() -> Result<(), Fault> {
    let broken = Gap::BrokenMessage {
        section: 1,
        index: 15,
    };
    assert_eq!(MAX_WAITS, 8);
    let cut = play(&[PAUSE, 0xE7], 0, 30)?;
    assert_eq!((closing_step(&cut), gaps(&cut)), (Some(18), vec![broken]));
    let longest = play(&[PAUSE; 8], 6, 600)?;
    assert_eq!(
        (closing_step(&longest), gaps(&longest)),
        (Some(514), vec![])
    );
    let endless = play(&[PAUSE; 9], 6, 600)?;
    assert_eq!(
        (closing_step(&endless), gaps(&endless)),
        (Some(514), vec![broken])
    );
    Ok(())
}

#[test]
fn a_battle_without_a_known_line_awaits_orders_at_once() -> Result<(), Fault> {
    let files = Files::without_entrance();
    let tables = files.tables()?;
    let stage = Stage::open(opening(&usual_board(28)?, 1)?, &tables);
    let missing = Gap::MissingMessage {
        section: 1,
        index: 15,
    };
    assert_eq!(stage.moment().phase, Phase::Orders);
    assert_eq!(gaps(&[*stage.moment()]), [missing]);

    let wild = playdqmj1_stage::Opening::new(usual_board(28)?, [None; 2], "bf001a", None, 0)?;
    let stage = Stage::open(wild, &tables);
    assert_eq!(stage.moment().phase, Phase::Orders);
    assert_eq!(stage.moment().sounds.iter().count(), 0);
    assert_eq!(gaps(&[*stage.moment()]), [Gap::SilentEntrance]);
    Ok(())
}

#[test]
fn a_line_that_the_tables_lose_closes_and_says_so() -> Result<(), Fault> {
    let (files, emptied) = (Files::new(&[PAUSE]), Files::without_entrance());
    let (tables, emptied) = (files.tables()?, emptied.tables()?);
    let mut stage = Stage::open(opening(&usual_board(28)?, 1)?, &tables);
    let moment = *stage.step(&emptied, false);
    let missing = Gap::MissingMessage {
        section: 1,
        index: 15,
    };
    assert_eq!(
        (moment.phase, gaps(&[moment])),
        (Phase::Orders, vec![missing])
    );
    Ok(())
}

#[test]
fn no_script_plays_during_the_entrance() -> Result<(), Fault> {
    let files = Files::new(&[PAUSE]);
    let tables = files.tables()?;
    let board = usual_board(28)?;
    let mut stage = Stage::open(opening(&board, 1)?, &tables);
    let refusal = stage.play(script(&[], &board)?);
    assert_eq!(refusal, Err(StageError::NotAwaitingOrders));
    Ok(())
}
