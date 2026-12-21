use core::fmt;

use playdqmj1_core::formats::FormatError;
use playdqmj1_core::formats::g3d::nsbmd::Nsbmd;
use playdqmj1_core::formats::g3d::nsbtx::{Nsbtx, Tex0};
use playdqmj1_core::nds::{FpkArchive, NdsError};
use playdqmj1_gfx::{
    MaterialTextures, MeshError, ModelMesh, build_model_mesh, decode_material_textures,
};

use crate::rom_store::RomStore;

const BMD0: &[u8] = b"BMD0";
const BTX0: &[u8] = b"BTX0";
const FPK0: &[u8] = b"FPK\0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AssetLocation {
    pub file_id: u16,
    pub entry: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelEntry {
    pub label: String,
    pub location: AssetLocation,
    pub model: u8,
    directory: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TextureSource {
    name: String,
    location: AssetLocation,
    directory: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelCatalog {
    models: Vec<ModelEntry>,
    textures: Vec<TextureSource>,
    pub rejected_blobs: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedModel {
    pub label: String,
    pub mesh: ModelMesh,
    pub textures: MaterialTextures,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneError {
    Nds(NdsError),
    Format(FormatError),
    Mesh(MeshError),
    ModelIndex(usize),
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Nds(err) => write!(f, "{err}"),
            Self::Format(err) => write!(f, "{err}"),
            Self::Mesh(err) => write!(f, "{err}"),
            Self::ModelIndex(index) => write!(f, "model index {index} out of range"),
        }
    }
}

impl core::error::Error for SceneError {}

impl From<NdsError> for SceneError {
    fn from(err: NdsError) -> Self {
        Self::Nds(err)
    }
}

impl From<FormatError> for SceneError {
    fn from(err: FormatError) -> Self {
        Self::Format(err)
    }
}

impl From<MeshError> for SceneError {
    fn from(err: MeshError) -> Self {
        Self::Mesh(err)
    }
}

fn directory_of(path: &str) -> String {
    path.rsplit_once('/')
        .map_or_else(String::new, |(dir, _)| dir.to_owned())
}

pub fn blob(store: &RomStore, location: AssetLocation) -> Result<&[u8], SceneError> {
    let file = store.file_by_id(location.file_id)?;
    let Some(entry) = location.entry else {
        return Ok(file);
    };
    let archive = FpkArchive::parse(file)?;
    archive
        .entries()
        .get(usize::from(entry))
        .map(|item| item.data)
        .ok_or(SceneError::Nds(NdsError::InvalidRange {
            section: "fpk_entry",
            offset: usize::from(entry),
            size: archive.entries().len(),
        }))
}

fn rank_of(model: &ModelEntry, source: &TextureSource) -> u8 {
    if source.location.file_id == model.location.file_id {
        0
    } else if source.directory == model.directory {
        1
    } else {
        2
    }
}

impl ModelCatalog {
    pub fn scan(store: &RomStore) -> Self {
        let mut catalog = Self::default();
        for entry in store.entries() {
            let Ok(data) = store.file_by_id(entry.file_id) else {
                catalog.rejected_blobs += 1;
                continue;
            };
            let location = AssetLocation {
                file_id: entry.file_id,
                entry: None,
            };
            if data.starts_with(FPK0) {
                catalog.scan_archive(&entry.path, entry.file_id, data);
            } else {
                catalog.add_blob(&entry.path, location, data);
            }
        }
        catalog.textures.sort_by(|a, b| a.name.cmp(&b.name));
        catalog
    }

    fn scan_archive(&mut self, path: &str, file_id: u16, data: &[u8]) {
        let Ok(archive) = FpkArchive::parse(data) else {
            self.rejected_blobs += 1;
            return;
        };
        for (index, item) in archive.entries().iter().enumerate() {
            let Ok(entry) = u16::try_from(index) else {
                self.rejected_blobs += 1;
                continue;
            };
            let location = AssetLocation {
                file_id,
                entry: Some(entry),
            };
            self.add_blob(&format!("{path}/{}", item.name), location, item.data);
        }
    }

    fn add_blob(&mut self, label: &str, location: AssetLocation, data: &[u8]) {
        let directory = directory_of(label);
        if data.starts_with(BMD0) {
            let Ok(bmd) = Nsbmd::parse(data) else {
                self.rejected_blobs += 1;
                return;
            };
            for (model, info) in bmd.models().iter().enumerate() {
                let Ok(model) = u8::try_from(model) else {
                    self.rejected_blobs += 1;
                    continue;
                };
                let suffix = if bmd.models().len() > 1 {
                    format!("#{}", info.name)
                } else {
                    String::new()
                };
                self.models.push(ModelEntry {
                    label: format!("{label}{suffix}"),
                    location,
                    model,
                    directory: directory.clone(),
                });
            }
        } else if data.starts_with(BTX0) {
            let Ok(btx) = Nsbtx::parse(data) else {
                self.rejected_blobs += 1;
                return;
            };
            for texture in btx.tex0.textures() {
                self.textures.push(TextureSource {
                    name: texture.name.to_owned(),
                    location,
                    directory: directory.clone(),
                });
            }
        }
    }

    pub fn models(&self) -> &[ModelEntry] {
        &self.models
    }

    fn best_source(&self, model: &ModelEntry, name: &str) -> Option<(u8, AssetLocation)> {
        let start = self.textures.partition_point(|t| t.name.as_str() < name);
        self.textures[start..]
            .iter()
            .take_while(|t| t.name == name)
            .min_by_key(|t| (rank_of(model, t), t.location))
            .map(|t| (rank_of(model, t), t.location))
    }

    pub fn load(&self, store: &RomStore, index: usize) -> Result<LoadedModel, SceneError> {
        let entry = self
            .models
            .get(index)
            .ok_or(SceneError::ModelIndex(index))?;
        let bmd = Nsbmd::parse(blob(store, entry.location)?)?;
        let info = bmd
            .models()
            .get(usize::from(entry.model))
            .ok_or(SceneError::ModelIndex(index))?;
        let mesh = build_model_mesh(info)?;
        let own = bmd.textures();
        let mut external: Vec<(u8, AssetLocation)> = mesh
            .materials
            .iter()
            .filter_map(|m| m.texture.as_deref())
            .filter(|name| own.is_none_or(|tex0| tex0.texture(name).is_none()))
            .filter_map(|name| self.best_source(entry, name))
            .collect();
        external.sort_unstable();
        external.dedup_by_key(|(_, location)| *location);
        let parsed: Vec<Nsbtx<'_>> = external
            .iter()
            .map(|&(_, location)| Nsbtx::parse(blob(store, location)?).map_err(SceneError::from))
            .collect::<Result<_, _>>()?;
        let mut sources: Vec<&Tex0<'_>> = own.into_iter().collect();
        sources.extend(parsed.iter().map(|btx| &btx.tex0));
        let textures = decode_material_textures(&mesh.materials, &sources);
        Ok(LoadedModel {
            label: entry.label.clone(),
            mesh,
            textures,
        })
    }
}
