use playdqmj1_core::formats::g3d::nsbmd::Nsbmd;
use playdqmj1_engine::clock::DS_FRAME_CYCLES;
use playdqmj1_engine::{RomStage, Session};
use playdqmj1_gfx::{
    MAX_MODEL_COMMANDS, MAX_MODEL_VERTICES, MAX_SKELETON_OPERATIONS, MeshError, ModelMesh,
    build_model_mesh,
};

use crate::files::{
    BEGIN_TRIANGLES, END, SHAPE, VERTEX_XY, cartridge, display_list, file, model, shapes,
    textured_file, words,
};

const LOAD_MATRIX: [u8; 2] = [0x03, 4];
const BLEND: u8 = 0x09;
const POSITION_SCALE: u8 = 0x0B;
const INVERSE_SCALE: u8 = 0x2B;
const RESTORE_MATRIX: u8 = 0x14;

fn mesh(render_commands: &[u8], display_list: &[u8]) -> Result<ModelMesh, String> {
    let bytes = file(&model(render_commands, display_list));
    let file = Nsbmd::parse(&bytes).map_err(|err| err.to_string())?;
    build_model_mesh(&file.models()[0]).map_err(|err| err.to_string())
}

fn counts(render_commands: &[u8], display_list: &[u8]) -> Result<[usize; 2], String> {
    let mesh = mesh(render_commands, display_list)?;
    Ok([mesh.vertices.len(), mesh.indices.len()])
}

#[test]
fn a_shape_facing_the_camera_keeps_the_matrix_it_stores() -> Result<(), String> {
    let facing = [0x27, 0, 5];
    let commands = [&[POSITION_SCALE], &facing[..], &LOAD_MATRIX, &shapes(1)].concat();
    let one = 0x1000_1000;
    let list = [
        vec![RESTORE_MATRIX, BEGIN_TRIANGLES, VERTEX_XY, VERTEX_XY],
        words(&[5, 0, one, one]),
        vec![VERTEX_XY, 0, 0, 0],
        words(&[one]),
    ]
    .concat();
    let mut model = model(&commands, &list);
    model[0x1C..0x20].copy_from_slice(&(3i32 << 12).to_le_bytes());
    let bytes = file(&model);
    let file = Nsbmd::parse(&bytes).map_err(|err| err.to_string())?;
    let mesh = build_model_mesh(&file.models()[0]).map_err(|err| err.to_string())?;
    let bounds = mesh.bounds.ok_or("no bounds")?;
    assert_eq!(bounds.max, [3.0, 3.0, 0.0]);
    Ok(())
}

#[test]
fn a_repeated_shape_stops_at_the_vertices_the_console_can_hold() {
    let list = display_list(VERTEX_XY, 96);
    let most = MAX_MODEL_VERTICES / 96;
    assert_eq!(counts(&shapes(most), &list), Ok([MAX_MODEL_VERTICES; 2]));
    let refusal = MeshError::Vertices(MAX_MODEL_VERTICES).to_string();
    for more in [1, 1_000] {
        assert_eq!(counts(&shapes(most + more), &list), Err(refusal.clone()));
    }
}

#[test]
fn commands_without_a_vertex_stop_after_one_frame_of_the_console() {
    assert_eq!(MAX_MODEL_COMMANDS as u128, DS_FRAME_CYCLES);
    let refusal = MeshError::Commands(MAX_MODEL_COMMANDS).to_string();
    for list in [vec![0; 4_096], display_list(RESTORE_MATRIX, 800)] {
        let most = (MAX_MODEL_COMMANDS - 1) / (list.len() + 1);
        assert_eq!(counts(&shapes(most), &list), Ok([0; 2]));
        assert_eq!(counts(&shapes(most + 1), &list), Err(refusal.clone()));
    }
    let blend = [vec![BLEND, 0, 255], vec![0; 255 * 3]].concat();
    let blends = |count| [blend.repeat(count), vec![END]].concat();
    assert_eq!(counts(&blends(2), &[]), Ok([0; 2]));
    let too_many = MAX_MODEL_COMMANDS / 256 + 1;
    assert_eq!(counts(&blends(too_many), &[]), Err(refusal));
}

#[test]
fn a_skeleton_keeps_only_what_its_matrices_need_and_stops_at_the_matrix_stack() {
    let list = display_list(VERTEX_XY, 4);
    let scaled = |count| [vec![POSITION_SCALE; count], shapes(1)].concat();
    let most = MAX_SKELETON_OPERATIONS - 2;
    assert_eq!(counts(&scaled(most), &list), Ok([4, 3]));
    let refusal = MeshError::Skeleton(MAX_SKELETON_OPERATIONS).to_string();
    for more in [1, 100_000] {
        assert_eq!(counts(&scaled(most + more), &list), Err(refusal.clone()));
    }
    let unused = vec![POSITION_SCALE; 100_000];
    let replaced = [&unused[..], &LOAD_MATRIX, &SHAPE, &unused, &[END]].concat();
    let kept = mesh(&replaced, &list).map(|mesh| mesh.skeleton.operation_count());
    assert_eq!(kept, Ok(3));
}

#[test]
fn a_refused_model_is_logged_and_the_rom_stays_open() -> Result<(), String> {
    let list = display_list(VERTEX_XY, 96);
    let mut session = Session::new(0);
    let rom = cartridge(&file(&model(&shapes(1_000), &list)));
    session
        .load_rom(Box::new(rom))
        .map_err(|err| err.to_string())?;
    assert!(session.finish_loading());
    let refusal = "model needs more than 6144 vertices";
    assert_eq!(session.log.lines().next_back(), Some(refusal));
    assert_eq!(session.rom_stage(), RomStage::Ready);
    assert!(session.model().is_none());
    let again = session.select_model(0).map_err(|err| err.to_string());
    assert_eq!(again.map(|model| model.label), Err(String::from(refusal)));
    let mut session = Session::new(0);
    let rom = cartridge(&file(&model(&shapes(2), &list)));
    session
        .load_rom(Box::new(rom))
        .map_err(|err| err.to_string())?;
    assert!(session.finish_loading());
    assert_eq!(
        session.model().map(|model| model.mesh.vertices.len()),
        Some(192)
    );
    Ok(())
}

#[test]
fn a_model_with_a_vertex_out_of_the_numbers_of_the_console_is_refused_and_logged()
-> Result<(), String> {
    let list = [vec![BEGIN_TRIANGLES, VERTEX_XY, VERTEX_XY, VERTEX_XY], {
        let ends = [0x1000_1000, 0x1000_F000, 0xF000_F000];
        words(&[&[0], &ends[..]].concat())
    }]
    .concat();
    let refusal = "a vertex is not within 524288 units of the model";
    for (scale, commands, expected) in [
        (0, &[][..], None),
        (0, &[INVERSE_SCALE], Some(refusal)),
        (i32::MAX, &[POSITION_SCALE], None),
        (i32::MAX, &[POSITION_SCALE; 2], Some(refusal)),
        (i32::MAX, &[POSITION_SCALE; 9], Some(refusal)),
    ] {
        let mut model = model(&[commands, &shapes(1)].concat(), &list);
        model[0x1C..0x20].copy_from_slice(&scale.to_le_bytes());
        let mut session = Session::new(0);
        session
            .load_rom(Box::new(cartridge(&file(&model))))
            .map_err(|err| err.to_string())?;
        session.log.clear();
        assert!(session.finish_loading());
        assert_eq!(session.log.lines().next_back(), expected, "{commands:?}");
        assert_eq!(session.model().is_some(), expected.is_none());
        let center = session.orbit.camera_target();
        let finite = center.iter().all(|axis| axis.is_finite());
        assert!(finite && session.orbit.distance.is_finite(), "{commands:?}");
    }
    Ok(())
}

#[test]
fn a_model_with_more_texels_than_the_texture_memory_is_refused_and_logged() -> Result<(), String> {
    let refusal = "model needs more than 2097152 texels";
    for (names, expected) in [
        (&["a", "b"][..], None),
        (&["a", "b", "a"], None),
        (&["a", "b", "c"], Some(refusal)),
    ] {
        let mut session = Session::new(0);
        let rom = cartridge(&textured_file(names));
        session
            .load_rom(Box::new(rom))
            .map_err(|err| err.to_string())?;
        session.log.clear();
        assert!(session.finish_loading());
        assert_eq!(session.models().len(), 1);
        assert_eq!(session.log.lines().next_back(), expected, "{names:?}");
        assert_eq!(session.rom_stage(), RomStage::Ready);
        let failed = session.model().map(|model| model.textures.failed);
        let bound = names.len() as u32;
        assert_eq!(failed, expected.is_none().then_some(bound), "{names:?}");
    }
    Ok(())
}

#[test]
fn every_primitive_keeps_its_front_on_the_same_side() -> Result<(), String> {
    for (primitive, vertices, expected) in [
        (0, 6, &[0, 1, 2, 3, 4, 5][..]),
        (1, 8, &[0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7]),
        (2, 5, &[0, 1, 2, 2, 1, 3, 2, 3, 4]),
        (3, 6, &[0, 1, 2, 2, 1, 3, 2, 3, 4, 4, 3, 5]),
    ] {
        let mut list = vec![BEGIN_TRIANGLES, 0, 0, 0, primitive, 0, 0, 0];
        for _ in 0..vertices {
            list.extend([VERTEX_XY, 0, 0, 0, 0, 0, 0, 0]);
        }
        let mesh = mesh(&shapes(1), &list)?;
        assert_eq!(mesh.indices, expected, "{primitive}");
    }
    Ok(())
}
