use core::fmt;

use playdqmj1_core::formats::g3d::nsbmd::Nsbmd;
use playdqmj1_core::formats::g3d::nsbtx::{Nsbtx, Tex0};
use playdqmj1_core::nds::FpkArchive;
use playdqmj1_core::nds::nitrofs::{MAX_FAT_ENTRIES, NitroEntry};

use super::{AssetLocation, BMD0, BTX0, FPK0, MAGIC_LEN, ModelCatalog, ModelEntry, TextureSource};
use crate::rom_store::RomStore;

pub const MAX_CATALOG_ENTRIES: usize = MAX_FAT_ENTRIES;
const LONGEST_FILE_NAME: usize = 127;
const MAX_CATALOG_NAMES: usize = MAX_CATALOG_ENTRIES * LONGEST_FILE_NAME;
const ENTRY_COST: usize = 1 << 10;
const REFUSED_BLOB_COST: usize = 3 * u8::MAX as usize * ENTRY_COST;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogRefusal {
    Full,
    Overlap,
}

impl fmt::Display for CatalogRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Full => write!(
                f,
                "the catalog holds {MAX_CATALOG_ENTRIES} models and textures"
            ),
            Self::Overlap => f.write_str("their bytes belong to other entries"),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Cursor {
    next: usize,
    room: usize,
}

#[derive(Debug, Clone)]
struct OpenArchive {
    path: String,
    file_id: u16,
    data: Vec<u8>,
    cursor: Cursor,
}

#[derive(Debug, Clone, Default)]
pub struct CatalogScan {
    catalog: ModelCatalog,
    next: usize,
    file_bytes: usize,
    archive: Option<OpenArchive>,
}

impl CatalogScan {
    pub fn step(&mut self, store: &RomStore, byte_budget: usize) -> bool {
        let entries = store.entries();
        let mut spent = self.resume_archive(byte_budget);
        while self.archive.is_none() {
            let Some(entry) = entries.get(self.next) else {
                return true;
            };
            if spent > 0 && spent >= byte_budget {
                return false;
            }
            self.next += 1;
            let left = byte_budget.saturating_sub(spent);
            spent = spent.saturating_add(self.scan_entry(store, entry, left));
        }
        false
    }

    pub const fn scanned(&self) -> usize {
        self.next
    }

    pub fn finish(mut self) -> ModelCatalog {
        self.catalog.textures.sort_by(|a, b| a.name.cmp(&b.name));
        self.catalog
    }

    fn resume_archive(&mut self, byte_budget: usize) -> usize {
        let Some(mut archive) = self.archive.take() else {
            return 0;
        };
        let place = (archive.path.as_str(), archive.file_id);
        let (spent, stopped) =
            self.catalog
                .scan_archive(place, &archive.data, archive.cursor, byte_budget);
        if let Some(cursor) = stopped {
            archive.cursor = cursor;
            self.archive = Some(archive);
        }
        spent
    }

    fn scan_entry(&mut self, store: &RomStore, entry: &NitroEntry, byte_budget: usize) -> usize {
        let Ok(magic) = store.file_prefix(entry.file_id, MAGIC_LEN) else {
            self.catalog.rejected_blobs += 1;
            return ENTRY_COST;
        };
        if ![BMD0, BTX0, FPK0].iter().any(|known| magic == *known) {
            return ENTRY_COST;
        }
        let file_bytes = self.file_bytes.saturating_add(entry.fat.len());
        if file_bytes > store.index().rom_len() {
            self.catalog.refuse(CatalogRefusal::Overlap, 1);
            return ENTRY_COST;
        }
        self.file_bytes = file_bytes;
        let Ok(data) = store.file_by_id(entry.file_id) else {
            self.catalog.rejected_blobs += 1;
            return ENTRY_COST;
        };
        let read = ENTRY_COST + data.len();
        if !data.starts_with(FPK0) {
            let location = AssetLocation {
                file_id: entry.file_id,
                entry: None,
            };
            return read + self.catalog.add_blob(&entry.path, location, &data);
        }
        let cursor = Cursor {
            next: 0,
            room: data.len(),
        };
        let place = (entry.path.as_str(), entry.file_id);
        let left = byte_budget.saturating_sub(read);
        let (spent, stopped) = self.catalog.scan_archive(place, &data, cursor, left);
        self.archive = stopped.map(|cursor| OpenArchive {
            path: entry.path.clone(),
            file_id: entry.file_id,
            data: data.into_owned(),
            cursor,
        });
        read + spent
    }
}

fn entry_count(textures: &Tex0<'_>) -> usize {
    textures.textures().len() + textures.palettes().len()
}

impl ModelCatalog {
    pub fn scan(store: &RomStore) -> Self {
        let mut scan = CatalogScan::default();
        while !scan.step(store, usize::MAX) {}
        scan.finish()
    }

    pub fn refusals(&self) -> impl Iterator<Item = (CatalogRefusal, u32)> {
        let refusals = [
            (CatalogRefusal::Full, self.past_the_end),
            (CatalogRefusal::Overlap, self.overlapping),
        ];
        refusals.into_iter().filter(|(_, count)| *count > 0)
    }

    fn refuse(&mut self, refusal: CatalogRefusal, count: usize) {
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        let refused = match refusal {
            CatalogRefusal::Full => &mut self.past_the_end,
            CatalogRefusal::Overlap => &mut self.overlapping,
        };
        *refused = refused.saturating_add(count);
        self.rejected_blobs = self.rejected_blobs.saturating_add(count);
    }

    fn scan_archive(
        &mut self,
        (path, file_id): (&str, u16),
        data: &[u8],
        mut cursor: Cursor,
        byte_budget: usize,
    ) -> (usize, Option<Cursor>) {
        let Ok(archive) = FpkArchive::parse(data) else {
            self.rejected_blobs += 1;
            return (ENTRY_COST, None);
        };
        let mut spent = 0;
        while let Some(item) = archive.entries().get(cursor.next) {
            if spent > 0 && spent >= byte_budget {
                return (spent, Some(cursor));
            }
            let entry = u16::try_from(cursor.next);
            cursor.next += 1;
            spent += ENTRY_COST;
            let Some(room) = cursor.room.checked_sub(item.data.len()) else {
                self.refuse(CatalogRefusal::Overlap, 1);
                continue;
            };
            cursor.room = room;
            let Ok(entry) = entry else {
                self.rejected_blobs += 1;
                continue;
            };
            let location = AssetLocation {
                file_id,
                entry: Some(entry),
            };
            spent += self.add_blob(&format!("{path}/{}", item.name), location, item.data);
        }
        (spent, None)
    }

    fn add_blob(&mut self, label: &str, location: AssetLocation, data: &[u8]) -> usize {
        let entries = if data.starts_with(BMD0) {
            self.add_models(label, location, data)
        } else if data.starts_with(BTX0) {
            self.add_textures(label, location, data)
        } else {
            Some(0)
        };
        entries.map_or_else(
            || {
                self.rejected_blobs += 1;
                REFUSED_BLOB_COST
            },
            |entries| entries * ENTRY_COST,
        )
    }

    fn holds(&mut self, name_bytes: usize) -> bool {
        let names = self.name_bytes.saturating_add(name_bytes);
        let entries = self.models.len() + self.textures.len();
        if entries >= MAX_CATALOG_ENTRIES || names > MAX_CATALOG_NAMES {
            self.refuse(CatalogRefusal::Full, 1);
            return false;
        }
        self.name_bytes = names;
        true
    }

    fn add_models(&mut self, label: &str, location: AssetLocation, data: &[u8]) -> Option<usize> {
        let bmd = Nsbmd::parse(data).ok()?;
        let models = bmd.models();
        let directory = super::directory_of(label);
        let mut room = data.len();
        for (model, info) in (0..=u8::MAX).zip(models) {
            let Some(left) = room.checked_sub(info.block_size as usize) else {
                self.refuse(CatalogRefusal::Overlap, models.len() - usize::from(model));
                break;
            };
            room = left;
            let label = if models.len() > 1 {
                format!("{label}#{}", info.name)
            } else {
                label.to_owned()
            };
            if self.holds(label.len() + directory.len()) {
                self.models.push(ModelEntry {
                    label,
                    location,
                    model,
                    directory: directory.clone(),
                });
            }
        }
        Some(models.len() + bmd.textures().map_or(0, entry_count))
    }

    fn add_textures(&mut self, label: &str, location: AssetLocation, data: &[u8]) -> Option<usize> {
        let btx = Nsbtx::parse(data).ok()?;
        let directory = super::directory_of(label);
        for texture in btx.tex0.textures() {
            let name = texture.name.to_string();
            if self.holds(name.len() + directory.len()) {
                self.textures.push(TextureSource {
                    name,
                    location,
                    directory: directory.clone(),
                });
            }
        }
        Some(entry_count(&btx.tex0))
    }
}
