use playdqmj1_core::formats::g3d::model::INVERSE_BIND_LEN;
use playdqmj1_core::formats::g3d::nsbmd::Nsbmd;
use playdqmj1_core::nds::crc16::nds_crc16;
use playdqmj1_engine::clock::DS_FRAME_CYCLES;
use playdqmj1_engine::{RomStage, Session};
use playdqmj1_gfx::{
    MAX_MODEL_COMMANDS, MAX_MODEL_VERTICES, MAX_SKELETON_OPERATIONS, MeshError, ModelMesh,
    build_model_mesh,
};

const SHAPE: [u8; 2] = [0x05, 0];
const END: u8 = 0x01;
const LOAD_MATRIX: [u8; 2] = [0x03, 4];
const BLEND: u8 = 0x09;
const POSITION_SCALE: u8 = 0x0B;
const INVERSE_SCALE: u8 = 0x2B;
const BEGIN_TRIANGLES: u8 = 0x40;
const VERTEX_XY: u8 = 0x25;
const RESTORE_MATRIX: u8 = 0x14;
const NODES: usize = 0x40;
const NAMES: usize = 0x200;

fn words(values: &[usize]) -> Vec<u8> {
    let words = values.iter().map(|value| *value as u32);
    words.flat_map(u32::to_le_bytes).collect()
}

fn dictionary(entries: &[usize]) -> Vec<u8> {
    let count = entries.len();
    let mut bytes = vec![0, count as u8, 0, 0, 0, 0, 8, 0, 4, 0, 0, 0];
    bytes.extend(words(entries));
    bytes.resize(bytes.len() + count * 16, 0);
    bytes
}

fn display_list(opcode: u8, count: usize) -> Vec<u8> {
    let mut list = vec![BEGIN_TRIANGLES, 0, 0, 0, 0, 0, 0, 0];
    for _ in 0..count.div_ceil(4) {
        list.extend([opcode; 4]);
        list.extend([0; 16]);
    }
    list
}

fn model(render_commands: &[u8], display_list: &[u8]) -> Vec<u8> {
    let mut materials = vec![4, 0, 4, 0];
    materials.extend(dictionary(&[]));
    model_with(render_commands, display_list, &materials)
}

fn model_with(render_commands: &[u8], display_list: &[u8], materials: &[u8]) -> Vec<u8> {
    let nodes = dictionary(&[]);
    let header = dictionary(&[0]).len();
    let mut polygons = dictionary(&[header]);
    polygons.extend(words(&[0, 0, 16, display_list.len()]));
    polygons.extend(display_list);
    let commands_at = NODES + nodes.len();
    let materials_at = commands_at + render_commands.len();
    let polygons_at = materials_at + materials.len();
    let binds_at = polygons_at + polygons.len();
    let inverse_bind = vec![0; INVERSE_BIND_LEN];
    let len = binds_at + INVERSE_BIND_LEN;
    let mut raw = words(&[len, commands_at, materials_at, polygons_at, binds_at]);
    raw.resize(NODES, 0);
    [raw[0x17], raw[0x19]] = [1, 1];
    let commands = render_commands.to_vec();
    let materials = materials.to_vec();
    [raw, nodes, commands, materials, polygons, inverse_bind].concat()
}

fn file(model: &[u8]) -> Vec<u8> {
    let entry = dictionary(&[0]).len() + 8;
    let block = [dictionary(&[entry]), model.to_vec()].concat();
    let mut bytes = b"BMD0\xFF\xFE\x02\0".to_vec();
    bytes.extend(words(&[20 + 8 + block.len(), 1 << 16 | 16, 20]));
    bytes.extend(b"MDL0");
    bytes.extend(words(&[8 + block.len()]));
    bytes.extend(block);
    bytes
}

fn named(names: &[&str], entry_size: usize, entries: &[u8]) -> Vec<u8> {
    let mut bytes = vec![
        0,
        names.len() as u8,
        0,
        0,
        0,
        0,
        8,
        0,
        entry_size as u8,
        0,
        0,
        0,
    ];
    bytes.extend(entries);
    for name in names {
        let mut name = name.as_bytes().to_vec();
        name.resize(16, 0);
        bytes.extend(name);
    }
    bytes
}

fn textured_materials(textures: &[&str]) -> Vec<u8> {
    const RECORD: usize = 0x2C;
    let count = textures.len();
    let records_at = 4 + 12 + count * 20;
    let bindings_at = records_at + count * RECORD;
    let indices_at = bindings_at + 12 + count * 20;
    let palettes_at = indices_at + count;
    let offsets: Vec<usize> = (0..count)
        .map(|index| records_at + index * RECORD)
        .collect();
    let mut section = [bindings_at as u16, palettes_at as u16]
        .map(u16::to_le_bytes)
        .concat();
    section.extend(named(textures, 4, &words(&offsets)));
    for _ in textures {
        let mut record = vec![0, 0, RECORD as u8, 0];
        record.resize(RECORD, 0);
        section.extend(record);
    }
    let bound = (0..count).flat_map(|index| {
        let [low, high] = ((indices_at + index) as u16).to_le_bytes();
        [low, high, 1, 0]
    });
    section.extend(named(textures, 4, &bound.collect::<Vec<u8>>()));
    section.extend((0..count).map(|index| index as u8));
    section.extend(dictionary(&[]));
    section
}

fn largest_textures(names: &[&str]) -> Vec<u8> {
    const LARGEST_COLOR4: usize = 7 << 20 | 7 << 23 | 2 << 26;
    let entries = names.iter().flat_map(|_| words(&[LARGEST_COLOR4, 0]));
    let textures = named(names, 8, &entries.collect::<Vec<u8>>());
    let palettes = dictionary(&[]);
    let mut block = b"TEX0".to_vec();
    block.extend(words(&[0x3C + textures.len() + palettes.len()]));
    block.resize(0x3C, 0);
    block[0x0E] = 0x3C;
    let palettes_at = ((0x3C + textures.len()) as u16).to_le_bytes();
    block[0x34..0x36].copy_from_slice(&palettes_at);
    [block, textures, palettes].concat()
}

fn textured_file(names: &[&str]) -> Vec<u8> {
    let list = display_list(VERTEX_XY, 4);
    let mdl = file(&model_with(&shapes(1), &list, &textured_materials(names)));
    let mdl = &mdl[20..];
    let tex = largest_textures(names);
    let mut bytes = b"BMD0\xFF\xFE\x02\0".to_vec();
    bytes.extend(words(&[
        24 + mdl.len() + tex.len(),
        2 << 16 | 16,
        24,
        24 + mdl.len(),
    ]));
    [bytes, mdl.to_vec(), tex].concat()
}

fn mesh(render_commands: &[u8], display_list: &[u8]) -> Result<ModelMesh, String> {
    let bytes = file(&model(render_commands, display_list));
    let file = Nsbmd::parse(&bytes).map_err(|err| err.to_string())?;
    build_model_mesh(&file.models()[0]).map_err(|err| err.to_string())
}

fn counts(render_commands: &[u8], display_list: &[u8]) -> Result<[usize; 2], String> {
    let mesh = mesh(render_commands, display_list)?;
    Ok([mesh.vertices.len(), mesh.indices.len()])
}

fn shapes(count: usize) -> Vec<u8> {
    [SHAPE.repeat(count), vec![END]].concat()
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
    assert_eq!(counts(&blend.repeat(2), &[]), Ok([0; 2]));
    let too_many = MAX_MODEL_COMMANDS / 256 + 1;
    assert_eq!(counts(&blend.repeat(too_many), &[]), Err(refusal));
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

fn cartridge(file: &[u8]) -> Vec<u8> {
    let name = b"m.nsbmd";
    let mut names = vec![8, 0, 0, 0, 0, 0, 1, 0, name.len() as u8];
    names.extend(name);
    names.push(0);
    let allocation_at = NAMES + names.len();
    let start = allocation_at + 8;
    let mut rom = vec![0; NAMES];
    rom[0x0C..0x10].copy_from_slice(b"AJRP");
    rom[0x40..0x50].copy_from_slice(&words(&[NAMES, names.len(), allocation_at, 8]));
    for (covered, at) in [(0xC0..0x15C, 0x15C), (0..0x15E, 0x15E)] {
        let crc = nds_crc16(&rom[covered]);
        rom[at..at + 2].copy_from_slice(&crc.to_le_bytes());
    }
    let allocation = words(&[start, start + file.len()]);
    [rom, names, allocation, file.to_vec()].concat()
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
