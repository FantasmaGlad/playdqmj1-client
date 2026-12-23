use playdqmj1_stage::{Fill, Gap, Line, MAX_WAITS, Moment, Phase, Sound, Stage, StageError};

use crate::fixture::{
    ASK, AWAIT_KEY, Fault, Files, GLYPH, MUSIC, NEXT_PAGE, PAUSE, WRITE, opening, script, steps,
    usual_board,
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
fn a_key_does_not_shorten_a_pause() -> Result<(), Fault> {
    let files = Files::new(&[WRITE, PAUSE]);
    let tables = files.tables()?;
    let mut stage = Stage::open(opening(&usual_board(28)?, 0)?, &tables);
    for step in 1..18 {
        assert_eq!(stage.step(&tables, true).phase, Phase::Entrance, "{step}");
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
