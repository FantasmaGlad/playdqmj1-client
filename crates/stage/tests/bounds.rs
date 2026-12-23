use playdqmj1_core::proto::{Board, Events, ProtoError, SPECTATOR_SIDE, ShownEvent};
use playdqmj1_core::sim::{ChangeSource, FoeView, LogEvent, MAX_LOG_EVENTS, MonsterView, SideView};
use playdqmj1_stage::{
    EFFECT_FILES, Figure, LengthError, Lengths, MAX_FRAMES, Master, MessageSpeed, Opening,
    OpeningError, Pace, Posture, REFRESHES_PER_STEP, Script, ScriptError,
};

const HEALED: LogEvent = LogEvent::Healed {
    target: 4,
    amount: 30,
    source: ChangeSource::Action,
};

fn ally(slot: u8) -> MonsterView {
    MonsterView {
        slot,
        species_id: 144,
        level: 5,
        hp: 28,
        max_hp: 28,
        ..MonsterView::default()
    }
}

fn foe(slot: u8) -> FoeView {
    FoeView {
        slot,
        species_id: 240 + u16::from(slot),
        alive: true,
        ..FoeView::default()
    }
}

fn board(allies: &[u8], foes: &[u8]) -> Result<Board, ProtoError> {
    let allies: Vec<_> = allies.iter().copied().map(ally).collect();
    let foes: Vec<_> = foes.iter().copied().map(foe).collect();
    Board::new(&allies, &foes, [SideView::default(); 2])
}

#[test]
fn an_opening_names_the_figure_of_every_slot() -> Result<(), Box<dyn std::error::Error>> {
    let masters = [Some(Master::Hero), Some(Master::Model(2))];
    let opening = Opening::new(board(&[0], &[4, 5, 6])?, masters, "bf001a", Some(56), 7)?;
    assert_eq!(opening.scenery(), "bf001a");
    assert_eq!((opening.music, opening.camera_seed), (Some(56), 7));
    assert_eq!(opening.message_speed, MessageSpeed::default());
    assert_eq!(
        opening.figures(),
        [
            Some(Figure::Species(144)),
            None,
            None,
            Some(Figure::Master(Master::Hero)),
            Some(Figure::Species(244)),
            Some(Figure::Species(245)),
            Some(Figure::Species(246)),
            Some(Figure::Master(Master::Model(2))),
        ]
    );
    let watched = Opening::new(board(&[], &[0, 4])?, [None; 2], "bf021a", None, 0)?;
    assert_eq!((watched.music, watched.camera_seed), (None, 0));
    let slots = watched.figures().map(|figure| figure.is_some());
    assert_eq!(
        slots,
        [true, false, false, false, true, false, false, false]
    );
    Ok(())
}

#[test]
fn an_opening_refuses_an_empty_side_and_an_unusable_scenery() -> Result<(), ProtoError> {
    let open = |allies: &[u8], foes: &[u8], scenery: &str| {
        let opening = Opening::new(board(allies, foes)?, [None; 2], scenery, None, 0);
        Ok::<_, ProtoError>(opening.err())
    };
    let empty = |side| Some(OpeningError::EmptySide { side });
    assert_eq!(open(&[0, 1], &[], "bf001a")?, empty(1));
    assert_eq!(open(&[], &[5], "bf001a")?, empty(0));
    assert_eq!(open(&[4], &[0], "b123456")?, None);
    for scenery in ["", "b1234567", "bf 01a", "bf\u{e9}01", "bf\0"] {
        let refusal = open(&[0], &[4], scenery)?;
        assert_eq!(refusal, Some(OpeningError::InvalidScenery), "{scenery:?}");
    }
    Ok(())
}

#[test]
fn a_script_holds_a_whole_log_and_nothing_more() -> Result<(), Box<dyn std::error::Error>> {
    let after = board(&[0], &[4])?;
    assert_eq!(MAX_LOG_EVENTS, 640);
    let log = [LogEvent::Fainted { target: 4 }; 641];
    let script = Script::new(&Events::new(&log[1..], 0)?, after)?;
    assert_eq!(script.events().len(), MAX_LOG_EVENTS);
    assert_eq!(script.after(), &after);
    let refusal = Script::new(&Events::new(&log, 0)?, after);
    assert_eq!(refusal, Err(ScriptError::TooManyEvents));
    Ok(())
}

#[test]
fn a_script_refuses_the_events_of_another_viewer() -> Result<(), Box<dyn std::error::Error>> {
    let log = [LogEvent::Fainted { target: 0 }, HEALED];
    let hidden = Err(ScriptError::HiddenEvent { rank: 1 });
    let own = board(&[4], &[0])?;
    let told = Events::new(&log, 1)?;
    assert_eq!(Script::new(&told, own)?.events(), log.map(ShownEvent::Told));
    for other in [board(&[0], &[4])?, board(&[], &[0, 4])?] {
        assert_eq!(Script::new(&told, other), hidden);
        let shown = Events::new(&log, other.viewer())?;
        let script = Script::new(&shown, other)?;
        assert_eq!(script.events().len(), 2);
        assert_ne!(script.events()[1], ShownEvent::Told(HEALED));
    }
    assert_eq!(board(&[], &[0, 4])?.viewer(), SPECTATOR_SIDE);
    Ok(())
}

#[test]
fn a_script_refuses_the_outline_of_an_own_event() -> Result<(), Box<dyn std::error::Error>> {
    let restored = LogEvent::MpChanged {
        target: 4,
        delta: 3,
        source: ChangeSource::Action,
    };
    let used = LogEvent::ItemUsed {
        actor: 7,
        item_id: 1,
        consumed: true,
    };
    let mirrored = [
        LogEvent::Healed {
            target: 0,
            amount: 30,
            source: ChangeSource::Action,
        },
        LogEvent::MpChanged {
            target: 0,
            delta: 3,
            source: ChangeSource::Action,
        },
        LogEvent::ItemUsed {
            actor: 3,
            item_id: 1,
            consumed: true,
        },
    ];
    let boards = [board(&[0], &[4])?, board(&[4], &[0])?];
    for (side, events) in [(1, [HEALED, restored, used]), (0, mirrored)] {
        let (own, other) = (boards[side], boards[1 - side]);
        for event in events {
            let log = [LogEvent::Fainted { target: 0 }, event];
            for viewer in [other.viewer(), SPECTATOR_SIDE] {
                let shown = Events::new(&log, viewer)?;
                let refusal = Err(ScriptError::OtherViewer { rank: 1 });
                assert_eq!(Script::new(&shown, own), refusal, "{event:?}");
                assert!(Script::new(&shown, other).is_ok(), "{event:?}");
            }
        }
    }
    Ok(())
}

#[test]
fn a_length_is_kept_within_the_files_of_the_game() -> Result<(), LengthError> {
    let mut lengths = Lengths::default();
    assert_eq!(lengths.posture(5, Posture::ATTACK), None);
    assert_eq!(lengths.effect(60), None);
    lengths.set_posture(5, Posture::ATTACK, 47)?;
    lengths.set_effect(430, 500)?;
    lengths.set_effect(511, 512)?;
    assert_eq!(lengths.posture(5, Posture::ATTACK), Some(47));
    assert_eq!(lengths.posture(5, Posture::HURT), None);
    assert_eq!(lengths.posture(4, Posture::ATTACK), None);
    assert_eq!(lengths.effect(430), Some(500));
    assert_eq!(lengths.effect(511), Some(512));
    assert_eq!(lengths.posture(8, Posture::IDLE), None);
    assert_eq!(lengths.effect(512), None);

    let slot = lengths.set_posture(8, Posture::IDLE, 1);
    assert_eq!(slot, Err(LengthError::UnknownSlot { slot: 8 }));
    let file = lengths.set_effect(512, 1);
    assert_eq!(file, Err(LengthError::UnknownFile { file: 512 }));
    assert_eq!((EFFECT_FILES, MAX_FRAMES), (512, 512));
    for frames in [0, 513] {
        let refusal = Err(LengthError::OutOfRange { frames });
        assert_eq!(lengths.set_posture(5, Posture::ATTACK, frames), refusal);
        assert_eq!(lengths.set_effect(60, frames), refusal);
    }
    assert_eq!(lengths.posture(5, Posture::ATTACK), Some(47));
    Ok(())
}

#[test]
fn a_refusal_says_what_it_refuses() {
    let said = [
        OpeningError::EmptySide { side: 1 }.to_string(),
        OpeningError::InvalidScenery.to_string(),
        ScriptError::TooManyEvents.to_string(),
        ScriptError::HiddenEvent { rank: 3 }.to_string(),
        ScriptError::OtherViewer { rank: 4 }.to_string(),
        LengthError::UnknownSlot { slot: 8 }.to_string(),
        LengthError::UnknownFile { file: 512 }.to_string(),
        LengthError::OutOfRange { frames: 0 }.to_string(),
    ];
    let expected = [
        "side 1 brings no monster",
        "the name of a scenery is 1 to 7 visible ASCII signs",
        "a turn holds more than 640 events",
        "event 3 tells what the viewer of the board must not see",
        "event 4 hides from the viewer of the board what is its own",
        "a battle has no slot 8",
        "effect file 512 is not below 512",
        "0 frames are not between 1 and 512",
    ];
    assert_eq!(said, expected);
}

#[test]
fn a_message_pauses_for_the_steps_of_its_setting() {
    let pauses: Vec<_> = (0..8)
        .map(|setting| MessageSpeed::new(setting).map(MessageSpeed::pause_steps))
        .collect();
    let steps = [16, 24, 32, 40, 48, 56, 64].map(|steps| Some(Some(steps)));
    assert_eq!(pauses[..7], steps);
    assert_eq!(pauses[7], Some(None));
    assert_eq!(MessageSpeed::new(8), None);
    assert_eq!(MessageSpeed::default().pause_steps(), Some(24));
}

#[test]
fn a_faster_pace_plays_more_steps_and_never_other_ones() {
    let steps = [Pace::Original, Pace::Double, Pace::Quadruple].map(Pace::steps);
    assert_eq!(steps, [1, 2, 4]);
    assert_eq!(Pace::default(), Pace::Original);
    assert_eq!(REFRESHES_PER_STEP, 2);
}
