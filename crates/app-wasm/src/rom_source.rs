use std::borrow::Cow;
use std::ops::Range;

use playdqmj1_engine::RomSource;

#[derive(Debug)]
pub struct JsRomSource {
    bytes: js_sys::Uint8Array,
    len: usize,
}

impl JsRomSource {
    pub fn new(bytes: js_sys::Uint8Array) -> Self {
        let len = bytes.length() as usize;
        Self { bytes, len }
    }
}

impl RomSource for JsRomSource {
    fn len(&self) -> usize {
        self.len
    }

    fn read(&self, range: Range<usize>) -> Option<Cow<'_, [u8]>> {
        if range.start > range.end || range.end > self.bytes.length() as usize {
            return None;
        }
        let start = u32::try_from(range.start).ok()?;
        let end = u32::try_from(range.end).ok()?;
        let mut out = vec![0u8; range.len()];
        self.bytes.subarray(start, end).copy_to(&mut out);
        Some(Cow::Owned(out))
    }
}
