use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use playdqmj1_audio::AudioCommand;
use playdqmj1_engine::{CatalogScan, ModelCatalog, RomSource, RomStage, RomStore, Session};
use playdqmj1_gfx::MAX_MODEL_TEXELS;

fn rom() -> Result<Vec<u8>, String> {
    let path =
        std::env::var("PLAYDQMJ1_ROM_EUR").map_err(|err| format!("PLAYDQMJ1_ROM_EUR: {err}"))?;
    std::fs::read(&path).map_err(|err| format!("{path}: {err}"))
}

#[derive(Debug)]
struct CopyingSource(Vec<u8>);

impl RomSource for CopyingSource {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn read(&self, range: Range<usize>) -> Option<Cow<'_, [u8]>> {
        self.0.get(range).map(|bytes| Cow::Owned(bytes.to_vec()))
    }
}

fn model_labels(catalog: &ModelCatalog) -> Vec<String> {
    catalog.models().iter().map(|m| m.label.clone()).collect()
}

#[test]
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn bounded_scan_over_a_copying_source_matches_the_full_scan() -> Result<(), String> {
    let bytes = rom()?;
    let full = ModelCatalog::scan(&RomStore::load(bytes.clone()).map_err(|e| e.to_string())?);
    let store = RomStore::open(Box::new(CopyingSource(bytes))).map_err(|e| e.to_string())?;
    let mut scan = CatalogScan::default();
    let mut steps = 1usize;
    while !scan.step(&store, 1 << 20) {
        steps += 1;
    }
    let bounded = scan.finish();
    assert!(steps > 1);
    assert_eq!(bounded.rejected_blobs, 0);
    assert_eq!(model_labels(&bounded), model_labels(&full));
    let model = bounded.load(&store, 1).map_err(|e| e.to_string())?;
    assert_eq!(model.textures.missing, 0);
    Ok(())
}

#[test]
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn real_eur_rom_catalog_loads_every_model_with_its_textures() -> Result<(), String> {
    let bytes = rom()?;
    let store = RomStore::load(bytes).map_err(|e| e.to_string())?;
    let catalog = ModelCatalog::scan(&store);
    assert_eq!(catalog.rejected_blobs, 0);
    assert_eq!(catalog.models().len(), 1_069);
    let mut bound = 0usize;
    let mut decoded = 0usize;
    let mut most_texels = 0usize;
    for index in 0..catalog.models().len() {
        let model = catalog.load(&store, index).map_err(|e| e.to_string())?;
        assert_eq!(model.textures.failed, 0, "{}", model.label);
        assert_eq!(model.textures.missing, 0, "{}", model.label);
        bound += model
            .mesh
            .materials
            .iter()
            .filter(|m| m.texture.is_some())
            .count();
        decoded += model.textures.images.iter().flatten().count();
        let mut counted = HashSet::new();
        let images = model.textures.images.iter().flatten();
        let distinct = images.filter(|texture| counted.insert(texture.id));
        let texels = distinct.map(|texture| texture.image.pixels.len() / 4).sum();
        most_texels = most_texels.max(texels);
    }
    assert_eq!(bound, decoded);
    assert_eq!(bound, 8_659);
    assert_eq!(most_texels, 196_608);
    assert!(most_texels < MAX_MODEL_TEXELS);
    Ok(())
}

#[test]
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn a_real_rom_is_ready_after_three_frames() -> Result<(), String> {
    let mut session = Session::new(0);
    let loaded = session.load_rom(Box::new(rom()?));
    loaded.map_err(|err| err.to_string())?;
    let mut frames = 0;
    while session.rom_stage() != RomStage::Ready {
        session.advance(16.0, 1.0);
        frames += 1;
        assert!(frames <= 3, "{:?}", session.rom_stage());
    }
    Ok(())
}

#[derive(Debug)]
struct CountingSource {
    bytes: Vec<u8>,
    read: Rc<Cell<usize>>,
}

impl RomSource for CountingSource {
    fn len(&self) -> usize {
        self.bytes.len()
    }

    fn read(&self, range: Range<usize>) -> Option<Cow<'_, [u8]>> {
        let bytes = self.bytes.get(range)?;
        self.read.set(self.read.get() + bytes.len());
        Some(Cow::Borrowed(bytes))
    }
}

#[test]
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn a_selected_sequence_reads_only_its_own_sound_data() -> Result<(), String> {
    let bytes = rom()?;
    let read = Rc::new(Cell::new(0));
    let mut session = Session::new(0);
    for bytes in [bytes.clone(), bytes] {
        let source = CountingSource {
            bytes,
            read: Rc::clone(&read),
        };
        session
            .load_rom(Box::new(source))
            .map_err(|e| e.to_string())?;
    }
    let before = read.get();
    assert!(session.select_sequence(2));
    assert!(session.select_sequence(1));
    assert_eq!(read.get(), before);
    let commands = session.drain_audio_commands();
    assert!(read.get() - before < 1 << 20);
    let [
        settings @ ..,
        AudioCommand::StopAll,
        AudioCommand::Play(sequence),
    ] = &commands[..]
    else {
        return Err(String::from(
            "the selected sequence must be played alone and last",
        ));
    };
    assert_eq!(
        usize::from(sequence.sequence_id()),
        session.sequences()[1].0
    );
    assert!(
        !settings
            .iter()
            .any(|command| matches!(command, AudioCommand::Play(_)))
    );
    assert_eq!(session.drain_audio_commands().len(), 0);
    Ok(())
}
