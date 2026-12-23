use core::fmt::Debug;

use playdqmj1_core::sim::{ActionKind, MAX_SLOTS};
use playdqmj1_stage::{
    Actor, Camera, Caption, EffectPlay, Few, Fill, Full, Fx, Gap, Line, MAX_EFFECTS, MAX_GAPS,
    MAX_SOUNDS, Moment, Number, NumberKind, OPAQUE, Phase, Point, Posture, Sound, Vitals,
};

const LARGEST_MOMENT: usize = 1_024;

const fn point(raw: i32) -> Point {
    Point {
        x: Fx::from_raw(raw),
        y: Fx::from_raw(raw + 1),
        z: Fx::from_raw(raw + 2),
    }
}

fn filled<T: Copy, const MAX: usize>(item: T) -> Result<Few<T, MAX>, Full> {
    let mut few = Few::EMPTY;
    for _ in 0..MAX {
        few.push(item)?;
    }
    Ok(few)
}

fn full_moment(raw: i32) -> Result<Moment, Full> {
    let actor = Actor {
        place: point(raw),
        facing: point(raw),
        posture: Posture::HURT,
        since: 102,
        opacity: OPAQUE,
        vitals: Some(Vitals {
            hp: 23,
            max_hp: 28,
            mp: 6,
            max_mp: 9,
        }),
        number: Some(Number {
            amount: 5,
            kind: NumberKind::Damage,
            since: 103,
        }),
    };
    let fill = Fill {
        actor: Some(5),
        target: Some(0),
        action: Some(ActionKind::Attack),
        amount: Some(5),
    };
    Ok(Moment {
        step: 104,
        phase: Phase::Action,
        actors: [Some(actor); MAX_SLOTS],
        camera: Camera {
            eye: point(raw),
            target: point(raw),
            since: 102,
        },
        effects: filled::<_, MAX_EFFECTS>(EffectPlay {
            file: 60,
            place: point(raw),
            facing: point(raw),
            scale: Fx::ONE,
            since: 102,
        })?,
        caption: Some(Caption {
            line: Line::Message {
                section: 2,
                index: 326,
                page: 1,
                fill,
            },
            since: 103,
            awaits_key: false,
        }),
        sounds: filled::<_, MAX_SOUNDS>(Sound::Sequence(132))?,
        gaps: filled::<_, MAX_GAPS>(Gap::Crowded)?,
        unstaged: 1,
    })
}

#[test]
fn a_moment_is_compared_exactly_and_holds_no_reference() -> Result<(), Full> {
    fn is_exact<T: Copy + Eq + Debug + Send + Sync + 'static>(_: T) {}
    is_exact(full_moment(0)?);
    assert_eq!(full_moment(7)?, full_moment(7)?);
    assert_ne!(full_moment(7)?, full_moment(8)?);
    Ok(())
}

#[test]
fn a_moment_fits_in_a_kibibyte() {
    let size = size_of::<Moment>();
    assert!(size <= LARGEST_MOMENT, "{size}");
}

#[test]
fn a_moment_carries_the_items_that_its_reference_gives() -> Result<(), Full> {
    let mut moment = full_moment(0)?;
    assert_eq!(moment.effects.iter().count(), 8);
    assert_eq!(moment.sounds.iter().count(), 4);
    assert_eq!(moment.gaps.iter().count(), 8);
    assert_eq!(moment.sounds.push(Sound::Music(56)), Err(Full { max: 4 }));
    assert_eq!(OPAQUE, 31);
    Ok(())
}

#[test]
fn a_gap_says_its_cause() {
    let said = [
        Gap::UnknownFighter { slot: 5 },
        Gap::MissingModel { slot: 7 },
        Gap::MaybeLeft { slot: 2 },
        Gap::UnstagedEffect { effect: 95 },
        Gap::MissingMessage {
            section: 2,
            index: 326,
        },
        Gap::BrokenMessage {
            section: 1,
            index: 15,
        },
        Gap::SilentEntrance,
        Gap::MissingPosture {
            slot: 4,
            posture: 3,
        },
        Gap::MissingEffectFile { file: 60 },
        Gap::VitalsDrift { slot: 1 },
        Gap::Crowded,
    ]
    .map(|gap| gap.to_string());
    let expected = [
        "no fighter stands in slot 5",
        "the figure of slot 7 has no model",
        "the board does not say whether the monster of slot 2 has left",
        "effect 95 has no staging",
        "section 2 of the messages holds no entry 326",
        "entry 15 of section 1 is cut short or pauses too often",
        "no line is known for a battle without a master",
        "the fighter of slot 4 has no posture 3",
        "effect file 60 has no length",
        "the events of slot 1 do not add up to its board",
        "a step holds more items than a moment carries",
    ];
    assert_eq!(said, expected);
}

#[test]
fn a_list_keeps_the_order_and_refuses_one_item_too_many() -> Result<(), Full> {
    let mut sounds = Few::<Sound, 2>::EMPTY;
    sounds.push(Sound::Music(56))?;
    sounds.push(Sound::Stream(54))?;
    assert_eq!(sounds.push(Sound::Sequence(132)), Err(Full { max: 2 }));
    let held: Vec<_> = sounds.iter().collect();
    assert_eq!(held, [Sound::Music(56), Sound::Stream(54)]);
    Ok(())
}

#[test]
fn a_posture_is_one_of_the_eleven_of_a_look() {
    let known = [
        Posture::IDLE,
        Posture::ATTACK,
        Posture::BREATH,
        Posture::CAST,
        Posture::HURT,
    ];
    for (rank, posture) in (0..).zip(known) {
        assert_eq!(Posture::new(rank), Some(posture));
        assert_eq!(posture.index(), usize::from(rank));
    }
    assert!(Posture::new(10).is_some());
    assert_eq!(Posture::new(11), None);
}

#[test]
fn a_fixed_point_number_has_the_unit_of_the_game() {
    assert_eq!(Fx::ONE.raw(), 4_096);
    assert_eq!(Fx::from_raw(-1).raw(), -1);
    assert!(Fx::from_raw(-1) < Fx::ZERO);
}
