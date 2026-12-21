use std::path::Path;

use playdqmj1_engine::{ModelCatalog, RomStore};

#[test]
fn real_eur_rom_catalog_loads_every_model_with_its_textures() -> Result<(), String> {
    let rom_path = Path::new("../../../roms/eur/dqmj1-eur.nds");
    if !rom_path.exists() {
        return Ok(());
    }
    let bytes = std::fs::read(rom_path).map_err(|e| e.to_string())?;
    let store = RomStore::load(bytes).map_err(|e| e.to_string())?;
    let catalog = ModelCatalog::scan(&store);
    assert_eq!(catalog.rejected_blobs, 0);
    assert_eq!(catalog.models().len(), 1_069);
    let mut bound = 0usize;
    let mut decoded = 0usize;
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
    }
    assert_eq!(bound, decoded);
    assert_eq!(bound, 8_659);
    Ok(())
}
