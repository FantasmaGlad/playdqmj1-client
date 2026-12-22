mod scan;

pub use scan::{CatalogRefusal, CatalogScan, MAX_CATALOG_ENTRIES};

use core::fmt;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use playdqmj1_core::formats::FormatError;
use playdqmj1_core::formats::g3d::nsbmd::Nsbmd;
use playdqmj1_core::formats::g3d::nsbtx::Nsbtx;
use playdqmj1_core::nds::{FpkArchive, NdsError};
use playdqmj1_gfx::{
    MaterialTextures, MeshError, ModelMesh, TextureSource as GpuTextureSource, build_model_mesh,
    decode_material_textures,
};

use crate::rom_store::RomStore;

const BMD0: &[u8] = b"BMD0";
const BTX0: &[u8] = b"BTX0";
const FPK0: &[u8] = b"FPK\0";
const MAGIC_LEN: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AssetLocation {
    pub file_id: u16,
    pub entry: Option<u16>,
}

impl AssetLocation {
    fn source_id(self) -> u64 {
        u64::from(self.file_id) << 32 | self.entry.map_or(0, |entry| u64::from(entry) + 1)
    }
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
    name_bytes: usize,
    past_the_end: u32,
    overlapping: u32,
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

fn fpk_entry(file: &[u8], entry: u16) -> Result<&[u8], SceneError> {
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

pub fn blob(store: &RomStore, location: AssetLocation) -> Result<Cow<'_, [u8]>, SceneError> {
    let file = store.file_by_id(location.file_id)?;
    let Some(entry) = location.entry else {
        return Ok(file);
    };
    match file {
        Cow::Borrowed(bytes) => fpk_entry(bytes, entry).map(Cow::Borrowed),
        Cow::Owned(bytes) => fpk_entry(&bytes, entry).map(|data| Cow::Owned(data.to_vec())),
    }
}

type Files<'s> = BTreeMap<u16, Cow<'s, [u8]>>;

fn files_of<'s>(
    store: &'s RomStore,
    wanted: &[(u8, AssetLocation)],
) -> Result<Files<'s>, SceneError> {
    let mut files = Files::new();
    for (_, location) in wanted {
        if let Entry::Vacant(file) = files.entry(location.file_id) {
            file.insert(store.file_by_id(location.file_id)?);
        }
    }
    Ok(files)
}

fn part_of<'f>(files: &'f Files<'_>, location: AssetLocation) -> Result<&'f [u8], SceneError> {
    let file = files.get(&location.file_id).ok_or(NdsError::InvalidRange {
        section: "file",
        offset: usize::from(location.file_id),
        size: files.len(),
    })?;
    match location.entry {
        Some(entry) => fpk_entry(file, entry),
        None => Ok(file),
    }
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
        let model_blob = blob(store, entry.location)?;
        let bmd = Nsbmd::parse(&model_blob)?;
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
        let files = files_of(store, &external)?;
        let parsed: Vec<Nsbtx<'_>> = external
            .iter()
            .map(|(_, location)| Ok(Nsbtx::parse(part_of(&files, *location)?)?))
            .collect::<Result<_, SceneError>>()?;
        let mut sources: Vec<GpuTextureSource<'_>> = own
            .into_iter()
            .map(|tex0| GpuTextureSource {
                id: entry.location.source_id(),
                tex0,
            })
            .collect();
        let others = external.iter().zip(&parsed);
        sources.extend(others.map(|((_, location), btx)| GpuTextureSource {
            id: location.source_id(),
            tex0: &btx.tex0,
        }));
        let textures = decode_material_textures(&mesh.materials, &sources)?;
        Ok(LoadedModel {
            label: entry.label.clone(),
            mesh,
            textures,
        })
    }
}
