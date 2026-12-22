use alloc::borrow::Cow;
use alloc::vec::Vec;
use core::ops::Range;

use playdqmj1_core::formats::FormatError;
use playdqmj1_core::formats::audio::SdatIndex;

use super::strm::Strm;
use super::{ExtractError, Files};
use crate::prepared::{PreparedStream, STREAM_CHANNELS, StreamHead, WaveFormat};

const STREAM_PLAYER_LIST: usize = 0x20;

pub fn extract_stream<'r>(
    index: &SdatIndex,
    stream: usize,
    read: impl Fn(Range<usize>) -> Option<Cow<'r, [u8]>>,
) -> Result<PreparedStream, ExtractError> {
    let unknown = ExtractError::UnknownStream(stream);
    let stream_id = u16::try_from(stream).map_err(|_| unknown.clone())?;
    let info = index
        .streams()
        .get(stream)
        .copied()
        .flatten()
        .ok_or(unknown)?;
    let files = Files::new(index, read);
    let raw = files.file(info.file_id)?;
    let strm = Strm::parse(&raw).map_err(ExtractError::Format)?;
    let voices = files.stream_voices(info.player_id, strm.channels)?;
    let channels = (0..voices.iter().flatten().count())
        .map(|channel| strm.channel(channel))
        .collect::<Result<Vec<_>, _>>()
        .map_err(ExtractError::Format)?;
    let out_of_range = || ExtractError::StreamOutOfRange(stream);
    let len = channels.first().map_or(0, Vec::len);
    let head = StreamHead {
        stream_id,
        period: strm.period,
        volume: info.volume,
        priority: info.priority,
        player: info.player_id,
        format: WaveFormat::from_encoding(strm.encoding).ok_or_else(out_of_range)?,
        voices,
        len: u32::try_from(len).map_err(|_| out_of_range())?,
        loop_start: strm.loop_start,
    };
    PreparedStream::encode(&head, &channels).ok_or_else(out_of_range)
}

impl<'r, F: Fn(Range<usize>) -> Option<Cow<'r, [u8]>>> Files<'_, F> {
    fn stream_voices(
        &self,
        player: u8,
        channels: u8,
    ) -> Result<[Option<u8>; STREAM_CHANNELS], ExtractError> {
        let record = self
            .info_record(STREAM_PLAYER_LIST, player)
            .and_then(|record| self.word(record))
            .ok_or(ExtractError::NoStreamPlayer(player))?;
        let [count, first, second, _] = (record as u32).to_le_bytes();
        match count.min(channels) {
            0 => Err(ExtractError::NoStreamPlayer(player)),
            1 => Ok([Some(first), None]),
            2 => Ok([Some(first), Some(second)]),
            count => Err(ExtractError::Format(FormatError::TooManyRecords {
                table: "STRM_channels",
                count: usize::from(count),
                max: STREAM_CHANNELS,
            })),
        }
    }
}
