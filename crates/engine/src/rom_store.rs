use playdqmj1_core::nds::NdsError;
use playdqmj1_core::nds::index::RomIndex;
use playdqmj1_core::nds::nitrofs::NitroEntry;

#[derive(Debug)]
pub struct RomStore {
    bytes: Vec<u8>,
    index: RomIndex,
}

impl RomStore {
    pub fn load(bytes: Vec<u8>) -> Result<Self, NdsError> {
        let index = RomIndex::parse(&bytes)?;
        Ok(Self { bytes, index })
    }

    pub const fn index(&self) -> &RomIndex {
        &self.index
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn entries(&self) -> &[NitroEntry] {
        self.index.entries()
    }

    pub fn file_by_id(&self, file_id: u16) -> Result<&[u8], NdsError> {
        let range = self.index.file_range(usize::from(file_id))?;
        let (start, end) = (range.start as usize, range.end as usize);
        self.bytes.get(start..end).ok_or(NdsError::InvalidRange {
            section: "file",
            offset: start,
            size: end.saturating_sub(start),
        })
    }

    pub fn file_by_path(&self, path: &str) -> Option<Result<&[u8], NdsError>> {
        let entry = self.index.entry_by_path(path)?;
        Some(self.file_by_id(entry.file_id))
    }
}
