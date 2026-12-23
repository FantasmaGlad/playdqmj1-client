use playdqmj1_core::proto::Board;
use playdqmj1_stage::{Actor, Gap, Master, Moment, OPAQUE, Opening, Posture, Stage, Vitals};

use crate::fixture::{Fault, Files, SPECIES, ally, board, foe, opening, usual_board};

fn first_moment(board: &Board) -> Result<Moment, Fault> {
    let files = Files::without_entrance();
    Ok(*Stage::open(opening(board, 1)?, &files.tables()?).moment())
}

fn ground(moment: &Moment) -> Vec<Option<(i32, i32)>> {
    let place = |actor: &Actor| (actor.place.x.raw(), actor.place.z.raw());
    moment
        .actors
        .iter()
        .map(|one| one.as_ref().map(place))
        .collect()
}

#[test]
fn everyone_stands_where_the_game_puts_them() -> Result<(), Fault> {
    let foes = [4, 5, 6].map(|slot| foe(slot, true));
    let allies = [0, 1, 2].map(|slot| ally(slot, 28));
    let hero = Some((0, 71_680));
    let master = Some((0, -71_680));
    let near = [
        Some((-17_680, 36_950)),
        Some((0, 40_960)),
        Some((17_630, 36_970)),
    ];
    let far = [
        Some((-17_630, -36_970)),
        Some((0, -40_960)),
        Some((17_680, -36_950)),
    ];
    assert_eq!(
        ground(&first_moment(&board(&allies, &foes)?)?),
        [near.as_slice(), &[hero], &far, &[master]].concat()
    );
    let pair = board(&allies[..2], &foes[..2])?;
    assert_eq!(
        ground(&first_moment(&pair)?),
        [
            Some((-9_100, 39_940)),
            Some((9_040, 39_950)),
            None,
            hero,
            Some((-8_670, -40_030)),
            Some((8_730, -40_020)),
            None,
            master,
        ]
    );
    let single = first_moment(&board(&allies[..1], &foes[..1])?)?;
    let alone = [ground(&single)[0], ground(&single)[4]];
    assert_eq!(alone, [Some((0, 40_960)), Some((0, -40_960))]);
    Ok(())
}

#[test]
fn the_side_of_the_viewer_is_the_near_one() -> Result<(), Fault> {
    let seen = |allies: &[u8], foes: &[u8]| {
        let allies: Vec<_> = allies.iter().map(|&slot| ally(slot, 28)).collect();
        let foes: Vec<_> = foes.iter().map(|&slot| foe(slot, true)).collect();
        first_moment(&board(&allies, &foes)?)
    };
    for (moment, own) in [
        (seen(&[0], &[4])?, Some(0)),
        (seen(&[4], &[0])?, Some(4)),
        (seen(&[], &[0, 4])?, None),
    ] {
        let near = own.unwrap_or(0);
        for (slot, actor) in moment.actors.iter().enumerate() {
            let Some(actor) = actor else {
                continue;
            };
            let is_near = slot / 4 == near / 4;
            assert_eq!(actor.place.z.raw() > 0, is_near, "{slot}");
            let center = if is_near { -40_960 } else { 40_960 };
            assert_eq!((actor.facing.x.raw(), actor.facing.z.raw()), (0, center));
            assert_eq!(actor.vitals.is_some(), own == Some(slot), "{slot}");
            assert_eq!((actor.posture, actor.since), (Posture::IDLE, 0));
        }
    }
    Ok(())
}

#[test]
fn the_camera_keeps_the_first_position_of_the_menu() -> Result<(), Fault> {
    let camera = first_moment(&usual_board(28)?)?.camera;
    let raw = [camera.eye, camera.target].map(|at| [at.x.raw(), at.y.raw(), at.z.raw()]);
    assert_eq!(raw, [[-16_764, 10_281, 37_677], [0, 9_912, -40_960]]);
    assert_eq!(camera.since, 0);
    Ok(())
}

#[test]
fn the_fallen_are_not_seen() -> Result<(), Fault> {
    let team = [ally(0, 0), ally(1, 3)];
    let moment = first_moment(&board(&team, &[foe(4, false), foe(5, true)])?)?;
    let opacity = |slot: usize| moment.actors[slot].map(|actor| actor.opacity);
    assert_eq!(
        [0, 1, 4, 5].map(opacity),
        [Some(0), Some(OPAQUE), Some(0), Some(OPAQUE)]
    );
    let vitals = Vitals {
        hp: 3,
        max_hp: 28,
        mp: 9,
        max_mp: 12,
    };
    assert_eq!(
        moment.actors[1].and_then(|actor| actor.vitals),
        Some(vitals)
    );
    Ok(())
}

#[test]
fn a_figure_without_a_model_is_reported() -> Result<(), Fault> {
    let files = Files::new(&[]);
    let tables = files.tables()?;
    let mut stranger = foe(4, true);
    stranger.species_id = SPECIES + 1;
    let stranger = board(&[ally(0, 28)], &[stranger])?;
    let gaps = |board, masters| -> Result<Vec<Gap>, Fault> {
        let opening = Opening::new(board, masters, "bf001a", None, 0)?;
        Ok(Stage::open(opening, &tables).moment().gaps.iter().collect())
    };
    let master = |model| [Some(Master::Hero), Some(Master::Model(model))];
    assert_eq!(gaps(usual_board(28)?, master(35))?, []);
    assert_eq!(
        gaps(stranger, master(36))?,
        [Gap::MissingModel { slot: 4 }, Gap::MissingModel { slot: 7 }]
    );
    let mut looks = foe(4, true);
    looks.species_id = SPECIES;
    assert_eq!(gaps(board(&[ally(0, 28)], &[looks])?, master(0))?, []);
    Ok(())
}
