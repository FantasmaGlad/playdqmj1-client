use std::borrow::Cow;
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use playdqmj1_core::nds::NdsError;
use playdqmj1_core::nds::header::{Header, TableRange};
use playdqmj1_core::nds::index::{HEADER_READ_LEN, RomIndex, RomLayout, RomTables};
use playdqmj1_core::nds::nitrofs::NitroEntry;

pub const MAX_ROM_BYTES: u64 = 512 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RomSizeError(pub u64);

impl fmt::Display for RomSizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(size) = self;
        write!(f, "ROM size {size} is outside 1 to {MAX_ROM_BYTES} bytes")
    }
}

impl core::error::Error for RomSizeError {}

pub const fn check_rom_size(size: u64) -> Result<(), RomSizeError> {
    if size == 0 || size > MAX_ROM_BYTES {
        return Err(RomSizeError(size));
    }
    Ok(())
}

pub trait RomSource: fmt::Debug {
    fn len(&self) -> usize;

    fn read(&self, range: Range<usize>) -> Option<Cow<'_, [u8]>>;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl RomSource for Vec<u8> {
    fn len(&self) -> usize {
        self.as_slice().len()
    }

    fn read(&self, range: Range<usize>) -> Option<Cow<'_, [u8]>> {
        self.get(range).map(Cow::Borrowed)
    }
}

impl RomSource for Arc<Vec<u8>> {
    fn len(&self) -> usize {
        Vec::len(self)
    }

    fn read(&self, range: Range<usize>) -> Option<Cow<'_, [u8]>> {
        self.get(range).map(Cow::Borrowed)
    }
}

#[derive(Debug)]
pub struct RomStore {
    source: Box<dyn RomSource>,
    index: RomIndex,
}

fn read_range<'s>(
    source: &'s dyn RomSource,
    section: &'static str,
    offset: usize,
    size: usize,
) -> Result<Cow<'s, [u8]>, NdsError> {
    let invalid = NdsError::InvalidRange {
        section,
        offset,
        size,
    };
    let end = offset.checked_add(size).ok_or_else(|| invalid.clone())?;
    source.read(offset..end).ok_or(invalid)
}

fn read_table<'s>(
    source: &'s dyn RomSource,
    section: &'static str,
    range: TableRange,
) -> Result<Cow<'s, [u8]>, NdsError> {
    if range.size == 0 {
        return Ok(Cow::Borrowed(&[]));
    }
    read_range(source, section, range.offset as usize, range.size as usize)
}

fn open_index(source: &dyn RomSource) -> Result<RomIndex, NdsError> {
    let head_len = HEADER_READ_LEN.min(source.len());
    let head = read_range(source, "header", 0, head_len)?;
    let header = Header::parse(&head)?;
    let layout = RomLayout::of(&header);
    let fnt = read_table(source, "fnt", layout.fnt)?;
    let fat = read_table(source, "fat", layout.fat)?;
    let arm9_overlay = read_table(source, "overlay", layout.arm9_overlay)?;
    let arm7_overlay = read_table(source, "overlay", layout.arm7_overlay)?;
    let tables = RomTables {
        fnt: &fnt,
        fat: &fat,
        arm9_overlay: &arm9_overlay,
        arm7_overlay: &arm7_overlay,
    };
    RomIndex::from_tables(header, &tables, source.len())
}

impl RomStore {
    pub fn open(source: Box<dyn RomSource>) -> Result<Self, NdsError> {
        let index = open_index(source.as_ref())?;
        Ok(Self { source, index })
    }

    pub fn load(bytes: Vec<u8>) -> Result<Self, NdsError> {
        Self::open(Box::new(bytes))
    }

    pub const fn index(&self) -> &RomIndex {
        &self.index
    }

    pub fn entries(&self) -> &[NitroEntry] {
        self.index.entries()
    }

    pub fn file_by_id(&self, file_id: u16) -> Result<Cow<'_, [u8]>, NdsError> {
        let range = self.index.file_range(usize::from(file_id))?;
        let (start, end) = (range.start as usize, range.end as usize);
        read_range(
            self.source.as_ref(),
            "file",
            start,
            end.saturating_sub(start),
        )
    }

    pub fn file_prefix(&self, file_id: u16, len: usize) -> Result<Cow<'_, [u8]>, NdsError> {
        let range = self.index.file_range(usize::from(file_id))?;
        let start = range.start as usize;
        let size = (range.end as usize).saturating_sub(start).min(len);
        read_range(self.source.as_ref(), "file", start, size)
    }

    pub fn file_range_by_path(&self, path: &str) -> Option<Range<usize>> {
        let entry = self.index.entry_by_path(path)?;
        let range = self.index.file_range(usize::from(entry.file_id)).ok()?;
        Some(range.start as usize..range.end as usize)
    }

    pub fn read(&self, range: Range<usize>) -> Option<Cow<'_, [u8]>> {
        self.source.read(range)
    }

    pub fn file_by_path(&self, path: &str) -> Option<Result<Cow<'_, [u8]>, NdsError>> {
        let entry = self.index.entry_by_path(path)?;
        Some(self.file_by_id(entry.file_id))
    }
}
