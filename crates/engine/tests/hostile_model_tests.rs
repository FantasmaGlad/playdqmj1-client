use playdqmj1_core::formats::g3d::model::INVERSE_BIND_LEN;
use playdqmj1_core::formats::g3d::nsbmd::Nsbmd;
use playdqmj1_core::nds::crc16::nds_crc16;
use playdqmj1_engine::clock::DS_FRAME_CYCLES;
use playdqmj1_engine::{RomStage, Session};
use playdqmj1_gfx::{MAX_MODEL_COMMANDS, MAX_MODEL_VERTICES, MeshError, build_model_mesh};

const SHAPE: [u8; 2] = [0x05, 0];
const END: u8 = 0x01;
const BLEND: u8 = 0x09;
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
    let nodes = dictionary(&[]);
    let mut materials = vec![4, 0, 4, 0];
    materials.extend(dictionary(&[]));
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

fn counts(render_commands: &[u8], display_list: &[u8]) -> Result<[usize; 2], String> {
    let bytes = file(&model(render_commands, display_list));
    let file = Nsbmd::parse(&bytes).map_err(|err| err.to_string())?;
    let mesh = build_model_mesh(&file.models()[0]).map_err(|err| err.to_string())?;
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
