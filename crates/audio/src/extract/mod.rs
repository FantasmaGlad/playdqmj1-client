mod sequence;
mod stream;
mod strm;

pub use sequence::{SequenceExtraction, extract_sequence};
pub use stream::extract_stream;

use alloc::borrow::Cow;
use core::fmt;
use core::ops::Range;

use playdqmj1_core::formats::FormatError;
use playdqmj1_core::formats::audio::SdatIndex;

const INFO_POINTER: usize = 0x18;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractError {
    UnknownSequence(usize),
    UnknownStream(usize),
    UnreadableFile(u16),
    Format(FormatError),
    SequenceOutOfRange(usize),
    NoStreamPlayer(u8),
    StreamOutOfRange(usize),
    TooLarge,
}

impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownSequence(index) => write!(f, "no sequence {index} in the sound archive"),
            Self::UnknownStream(index) => write!(f, "no stream {index} in the sound archive"),
            Self::UnreadableFile(id) => write!(f, "sound file {id} is outside the archive"),
            Self::Format(err) => write!(f, "{err}"),
            Self::SequenceOutOfRange(index) => {
                write!(
                    f,
                    "sequence {index} has a volume or a player that does not exist"
                )
            }
            Self::NoStreamPlayer(player) => write!(f, "stream player {player} has no voice"),
            Self::StreamOutOfRange(index) => write!(f, "stream {index} does not fit its player"),
            Self::TooLarge => f.write_str("sequence data exceeds the 32 bit sample index"),
        }
    }
}

impl core::error::Error for ExtractError {}

struct Files<'i, F> {
    index: &'i SdatIndex,
    read: F,
}

impl<'i, 'r, F: Fn(Range<usize>) -> Option<Cow<'r, [u8]>>> Files<'i, F> {
    const fn new(index: &'i SdatIndex, read: F) -> Self {
        Self { index, read }
    }

    fn file(&self, id: u16) -> Result<Cow<'r, [u8]>, ExtractError> {
        let range = self.index.file_range(id).map_err(ExtractError::Format)?;
        (self.read)(range).ok_or(ExtractError::UnreadableFile(id))
    }

    fn word(&self, at: usize) -> Option<usize> {
        let raw = (self.read)(at..at.checked_add(4)?)?;
        let word = u32::from_le_bytes(*raw.first_chunk()?);
        usize::try_from(word).ok()
    }

    fn info_record(&self, list_pointer: usize, record: u8) -> Option<usize> {
        let info = self.word(INFO_POINTER)?;
        let list = info.checked_add(self.word(info.checked_add(list_pointer)?)?)?;
        if usize::from(record) >= self.word(list)? {
            return None;
        }
        let entry = list.checked_add(4 + usize::from(record) * 4)?;
        let offset = self.word(entry).filter(|&offset| offset != 0)?;
        info.checked_add(offset)
    }
}
