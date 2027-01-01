use std::borrow::Cow;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use playdqmj1_engine::{
    CatalogScan, MAX_CATALOG_ENTRIES, ModelCatalog, RomSource, RomStage, RomStore, Session,
};

use crate::files::{
    VERTEX_XY, cartridge, cartridge_in_directories, cartridge_of, dictionary, direct_texture,
    display_list, file, largest_textures, model, model_with, shapes, textured_materials, words,
};

const FRAME_BYTES: usize = 4 << 20;

fn archive(items: usize, stored: &[&[u8]]) -> Vec<u8> {
    let mut bytes = b"FPK\0".to_vec();
    bytes.extend(words(&[items]));
    let mut at = Vec::new();
    let mut next = 8 + items * 40;
    for data in stored {
        at.push((next, data.len()));
        next += data.len();
    }
    for index in 0..items {
        let (start, len) = at[index % at.len()];
        let mut name = b"a".to_vec();
        name.resize(32, 0);
        bytes.extend(name);
        bytes.extend(words(&[start, len]));
    }
    [bytes, stored.concat()].concat()
}

fn nitro(magic: [u8; 4], block: &[u8]) -> Vec<u8> {
    let mut bytes = magic.to_vec();
    bytes.extend(b"\xFF\xFE\x02\0");
    bytes.extend(words(&[20 + block.len(), 1 << 16 | 16, 20]));
    bytes.extend(block);
    bytes
}

fn models_on_the_same_bytes(count: usize) -> Vec<u8> {
    let model = model(&shapes(1), &display_list(VERTEX_XY, 4));
    let entry = dictionary(&vec![0; count]).len() + 8;
    let block = [dictionary(&vec![entry; count]), model].concat();
    let mut models = b"MDL0".to_vec();
    models.extend(words(&[8 + block.len()]));
    models.extend(block);
    nitro(*b"BMD0", &models)
}

fn textures(count: usize) -> Vec<u8> {
    nitro(*b"BTX0", &largest_textures(&vec!["t"; count]))
}

fn scanned(rom: Vec<u8>, budget: usize) -> Result<(ModelCatalog, usize), String> {
    let store = RomStore::load(rom).map_err(|err| err.to_string())?;
    let mut scan = CatalogScan::default();
    let mut steps = 1;
    while !scan.step(&store, budget) {
        steps += 1;
    }
    Ok((scan.finish(), steps))
}

fn refusals(catalog: &ModelCatalog) -> Vec<String> {
    let refusals = catalog.refusals();
    refusals
        .map(|(refusal, count)| format!("{count}: {refusal}"))
        .collect()
}

#[test]
fn models_cannot_take_more_bytes_than_the_file_that_holds_them() -> Result<(), String> {
    const ITEMS: usize = 8_192;
    let file = models_on_the_same_bytes(255);
    let rom = cartridge(&archive(ITEMS, &[&file]));
    let (bytes, block) = (
        rom.len(),
        model(&shapes(1), &display_list(VERTEX_XY, 4)).len(),
    );
    let (full, _) = scanned(rom.clone(), usize::MAX)?;
    let found = full.models().len();
    assert!(found > 0 && found * block <= bytes, "{found}");
    let left_out = ITEMS * 255 - found;
    assert!(full.rejected_blobs > 0 && full.rejected_blobs as usize <= left_out);
    for budget in [1, 1 << 16] {
        let (stepped, steps) = scanned(rom.clone(), budget)?;
        assert_eq!(stepped, full);
        assert!(steps > 100, "{steps}");
    }
    let mut session = Session::new(0);
    session
        .load_rom(Box::new(rom))
        .map_err(|err| err.to_string())?;
    session.log.clear();
    assert!(session.finish_loading());
    let line = format!(
        "{} entries of the ROM left out: their bytes belong to other entries",
        full.rejected_blobs
    );
    assert_eq!(session.log.lines().collect::<Vec<_>>(), [line]);
    assert_eq!(session.rom_stage(), RomStage::Ready);
    assert!(session.model().is_some());
    Ok(())
}

#[test]
fn a_rom_without_a_readable_model_is_ready_and_says_so() -> Result<(), String> {
    let mut session = Session::new(0);
    session
        .load_rom(Box::new(cartridge(&textures(1))))
        .map_err(|err| err.to_string())?;
    session.log.clear();
    assert!(session.finish_loading());
    let line = "no model to show in this ROM, files read: 1";
    assert_eq!(session.log.lines().collect::<Vec<_>>(), [line]);
    assert_eq!(session.rom_stage(), RomStage::Ready);
    assert!(session.models().is_empty() && session.model().is_none());
    assert!(session.finish_loading());
    assert_eq!(session.log.lines().count(), 1);
    Ok(())
}

#[test]
fn a_catalog_stops_at_the_files_a_rom_can_hold() -> Result<(), String> {
    const EACH: usize = 255;
    const ITEMS: usize = 300;
    let file = textures(EACH);
    let stored = vec![&file[..]; ITEMS];
    let rom = cartridge(&archive(ITEMS, &stored));
    let (catalog, steps) = scanned(rom, FRAME_BYTES)?;
    let left_out = ITEMS * EACH - MAX_CATALOG_ENTRIES;
    let expected =
        format!("{left_out}: the catalog holds {MAX_CATALOG_ENTRIES} models and textures");
    assert_eq!(refusals(&catalog), [expected]);
    assert!(steps > ITEMS * EACH * 1_024 / FRAME_BYTES, "{steps}");
    let long = "n".repeat(127);
    let rom = cartridge_of(&[&long], &archive(ITEMS, &stored));
    let (catalog, _) = scanned(rom, FRAME_BYTES)?;
    let held = MAX_CATALOG_ENTRIES * 127 / 128;
    assert_eq!(catalog.rejected_blobs as usize, ITEMS * EACH - held);
    Ok(())
}

#[derive(Debug)]
struct CountingSource(Vec<u8>, Rc<Cell<usize>>);

impl RomSource for CountingSource {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn read(&self, range: Range<usize>) -> Option<Cow<'_, [u8]>> {
        let bytes = self.0.get(range)?;
        self.1.set(self.1.get() + bytes.len());
        Some(Cow::Borrowed(bytes))
    }
}

#[test]
fn a_model_reads_the_archive_of_its_textures_once_whatever_their_number() -> Result<(), String> {
    const NAMES: [&str; 2] = ["a", "b"];
    let materials = textured_materials(&NAMES);
    let model = file(&model_with(
        &shapes(1),
        &display_list(VERTEX_XY, 4),
        &materials,
    ));
    let textures = NAMES.map(|name| nitro(*b"BTX0", &largest_textures(&[name])));
    let mut stored: Vec<&[u8]> = vec![&model];
    stored.extend(textures.iter().map(Vec::as_slice));
    let archive = archive(stored.len(), &stored);
    let read = Rc::new(Cell::new(0));
    let source = CountingSource(cartridge(&archive), Rc::clone(&read));
    let store = RomStore::open(Box::new(source)).map_err(|err| err.to_string())?;
    let catalog = ModelCatalog::scan(&store);
    let scanned = read.get();
    let loaded = catalog.load(&store, 0).map_err(|err| err.to_string())?;
    assert_eq!((loaded.textures.missing, loaded.textures.failed), (0, 2));
    assert_eq!(read.get() - scanned, 2 * archive.len());
    Ok(())
}

#[test]
fn files_on_the_same_bytes_are_read_no_further_than_the_size_of_the_rom() -> Result<(), String> {
    const FILES: usize = 2_000;
    let mut file = models_on_the_same_bytes(1);
    file.resize(100_000, 0);
    let names: Vec<String> = (0..FILES).map(|index| format!("{index}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let rom = cartridge_of(&names, &file);
    let (bytes, read) = (rom.len(), Rc::new(Cell::new(0)));
    let source = CountingSource(rom, Rc::clone(&read));
    let store = RomStore::open(Box::new(source)).map_err(|err| err.to_string())?;
    let opened = read.get();
    let catalog = ModelCatalog::scan(&store);
    assert!(read.get() - opened <= bytes + FILES * 4, "{}", read.get());
    let left_out = FILES - catalog.models().len();
    assert_eq!(catalog.models().len(), bytes / file.len());
    let expected = format!("{left_out}: their bytes belong to other entries");
    assert_eq!(refusals(&catalog), [expected]);
    Ok(())
}

#[test]
fn a_texture_of_the_directory_of_the_model_is_preferred() -> Result<(), String> {
    const RED: u16 = 0x801F;
    const BLUE: u16 = 0xFC00;
    let list = display_list(VERTEX_XY, 4);
    let body = file(&model_with(
        &shapes(1),
        &list,
        &textured_materials(&["wing"]),
    ));
    let [red, blue] = [RED, BLUE].map(|color| nitro(*b"BTX0", &direct_texture("wing", color)));
    let rom = cartridge_in_directories(&[
        ("a", "wing.nsbtx", &red),
        ("b", "body.nsbmd", &body),
        ("b", "wing.nsbtx", &blue),
    ]);
    let store = RomStore::load(rom).map_err(|err| err.to_string())?;
    let catalog = ModelCatalog::scan(&store);
    let model = catalog.load(&store, 0).map_err(|err| err.to_string())?;
    let image = model.textures.images[0].as_ref().ok_or("no texture")?;
    assert_eq!(image.image.pixels[..4], [0, 0, 255, 255]);
    Ok(())
}

#[test]
fn a_frame_scans_a_bounded_part_of_the_rom() -> Result<(), String> {
    const ITEMS: usize = 300;
    let texture = textures(255);
    let rom = cartridge(&archive(ITEMS, &vec![&texture[..]; ITEMS]));
    let mut session = Session::new(0);
    session
        .load_rom(Box::new(rom))
        .map_err(|err| err.to_string())?;
    let mut frames = 0;
    while session.rom_stage() != RomStage::Ready {
        session.advance(16.0, 1.0);
        frames += 1;
        assert!(frames < 100, "{:?}", session.rom_stage());
    }
    assert!(frames >= ITEMS * 255 * 1_024 / (24 << 20), "{frames}");
    Ok(())
}
