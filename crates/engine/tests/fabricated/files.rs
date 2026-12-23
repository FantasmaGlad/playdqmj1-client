use std::ops::Range;

use playdqmj1_core::formats::g3d::model::INVERSE_BIND_LEN;
use playdqmj1_core::nds::crc16::nds_crc16;

pub const SHAPE: [u8; 2] = [0x05, 0];
pub const END: u8 = 0x01;
pub const BEGIN_TRIANGLES: u8 = 0x40;
pub const VERTEX_XY: u8 = 0x25;
const NODES: usize = 0x40;
const NAMES: usize = 0x200;

pub fn words(values: &[usize]) -> Vec<u8> {
    let words = values.iter().map(|value| *value as u32);
    words.flat_map(u32::to_le_bytes).collect()
}

pub fn dictionary(entries: &[usize]) -> Vec<u8> {
    let count = entries.len();
    let mut bytes = vec![0, count as u8, 0, 0, 0, 0, 8, 0, 4, 0, 0, 0];
    bytes.extend(words(entries));
    bytes.resize(bytes.len() + count * 16, 0);
    bytes
}

pub fn display_list(opcode: u8, count: usize) -> Vec<u8> {
    let mut list = vec![BEGIN_TRIANGLES, 0, 0, 0, 0, 0, 0, 0];
    for _ in 0..count.div_ceil(4) {
        list.extend([opcode; 4]);
        list.extend([0; 16]);
    }
    list
}

pub fn model(render_commands: &[u8], display_list: &[u8]) -> Vec<u8> {
    let mut materials = vec![4, 0, 4, 0];
    materials.extend(dictionary(&[]));
    model_with(render_commands, display_list, &materials)
}

pub fn model_with(render_commands: &[u8], display_list: &[u8], materials: &[u8]) -> Vec<u8> {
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

pub fn file(model: &[u8]) -> Vec<u8> {
    let entry = dictionary(&[0]).len() + 8;
    let block = [dictionary(&[entry]), model.to_vec()].concat();
    let mut bytes = b"BMD0\xFF\xFE\x02\0".to_vec();
    bytes.extend(words(&[20 + 8 + block.len(), 1 << 16 | 16, 20]));
    bytes.extend(b"MDL0");
    bytes.extend(words(&[8 + block.len()]));
    bytes.extend(block);
    bytes
}

pub fn named(names: &[&str], entry_size: usize, entries: &[u8]) -> Vec<u8> {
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

pub fn textured_materials(textures: &[&str]) -> Vec<u8> {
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

pub fn largest_textures(names: &[&str]) -> Vec<u8> {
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

pub fn textured_file(names: &[&str]) -> Vec<u8> {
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

pub fn shapes(count: usize) -> Vec<u8> {
    [SHAPE.repeat(count), vec![END]].concat()
}

pub fn cartridge(file: &[u8]) -> Vec<u8> {
    cartridge_of(&["m.nsbmd"], file)
}

pub fn direct_texture(name: &str, color: u16) -> Vec<u8> {
    const TEXELS: usize = 8 * 8;
    const DIRECT: usize = 7 << 26;
    let textures = named(&[name], 8, &words(&[DIRECT, 0]));
    let palettes = dictionary(&[]);
    let palettes_at = 0x3C + textures.len();
    let texels_at = palettes_at + palettes.len();
    let mut block = b"TEX0".to_vec();
    block.extend(words(&[texels_at + TEXELS * 2]));
    block.resize(0x3C, 0);
    block[0x0C..0x0E].copy_from_slice(&((TEXELS * 2 / 8) as u16).to_le_bytes());
    block[0x0E] = 0x3C;
    block[0x14..0x18].copy_from_slice(&words(&[texels_at]));
    block[0x34..0x36].copy_from_slice(&(palettes_at as u16).to_le_bytes());
    let texels = color.to_le_bytes().repeat(TEXELS);
    [block, textures, palettes, texels].concat()
}

pub fn cartridge_of(paths: &[&str], file: &[u8]) -> Vec<u8> {
    let mut names = vec![8, 0, 0, 0, 0, 0, 1, 0];
    names.extend(name_records(paths));
    let files: Vec<_> = paths.iter().map(|_| 0..file.len()).collect();
    assembled(&names, &files, file)
}

pub fn cartridge_in_directories(files: &[(&str, &str, &[u8])]) -> Vec<u8> {
    let count = files.len() + 1;
    let mut root = Vec::new();
    let mut tables = Vec::new();
    let mut heads = vec![count * 8, count << 16];
    let root_len: usize = files
        .iter()
        .map(|(directory, ..)| directory.len() + 3)
        .sum();
    for (index, (directory, name, _)) in files.iter().enumerate() {
        root.push(0x80 | directory.len() as u8);
        root.extend(directory.as_bytes());
        root.extend((0xF001 + index as u16).to_le_bytes());
        heads.extend([
            count * 8 + root_len + 1 + tables.len(),
            0xF000 << 16 | index,
        ]);
        tables.extend(name_records(&[name]));
    }
    root.push(0);
    let mut next = 0;
    let ranges: Vec<_> = files
        .iter()
        .map(|(.., content)| {
            next += content.len();
            next - content.len()..next
        })
        .collect();
    let contents: Vec<&[u8]> = files.iter().map(|(.., content)| *content).collect();
    let names = [words(&heads), root, tables].concat();
    assembled(&names, &ranges, &contents.concat())
}

fn name_records(names: &[&str]) -> Vec<u8> {
    let mut records = Vec::new();
    for name in names {
        records.push(name.len() as u8);
        records.extend(name.as_bytes());
    }
    records.push(0);
    records
}

fn assembled(names: &[u8], files: &[Range<usize>], data: &[u8]) -> Vec<u8> {
    let allocation_at = NAMES + names.len();
    let allocation_len = files.len() * 8;
    let start = allocation_at + allocation_len;
    let mut rom = vec![0; NAMES];
    rom[0x0C..0x10].copy_from_slice(b"AJRP");
    rom[0x40..0x50].copy_from_slice(&words(&[NAMES, names.len(), allocation_at, allocation_len]));
    for (covered, at) in [(0xC0..0x15C, 0x15C), (0..0x15E, 0x15E)] {
        let crc = nds_crc16(&rom[covered]);
        rom[at..at + 2].copy_from_slice(&crc.to_le_bytes());
    }
    let ends = files
        .iter()
        .flat_map(|file| [start + file.start, start + file.end]);
    let allocation = words(&ends.collect::<Vec<_>>());
    [rom, names.to_vec(), allocation, data.to_vec()].concat()
}
