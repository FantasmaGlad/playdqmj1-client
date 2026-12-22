use alloc::vec::Vec;

use playdqmj1_core::formats::FormatError;
use playdqmj1_core::formats::audio::swar::{Swav, WaveEncoding};
use playdqmj1_core::formats::audio::wave::decode_wave;

const FILE_MAGIC: [u8; 4] = *b"STRM";
const HEAD_MAGIC: [u8; 4] = *b"HEAD";
const HEAD_AT: usize = 0x10;
const CYCLES_PER_CLOCK: u32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Block {
    len: usize,
    samples: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strm<'a> {
    pub encoding: WaveEncoding,
    pub channels: u8,
    pub period: u16,
    pub loop_start: Option<u32>,
    blocks: usize,
    block: Block,
    last: Block,
    data: &'a [u8],
}

fn word(raw: &[u8], at: usize) -> Result<u32, FormatError> {
    let bytes = raw.get(at..).and_then(<[u8]>::first_chunk);
    bytes
        .map(|bytes| u32::from_le_bytes(*bytes))
        .ok_or(FormatError::Truncated {
            expected: at.saturating_add(4),
            actual: raw.len(),
        })
}

fn check_magic(raw: &[u8], at: usize, expected: [u8; 4]) -> Result<(), FormatError> {
    let actual = word(raw, at)?.to_le_bytes();
    if actual == expected {
        return Ok(());
    }
    Err(FormatError::InvalidMagic { expected, actual })
}

const fn invalid(format: &'static str, offset: usize, size: usize) -> FormatError {
    FormatError::InvalidBlock {
        format,
        offset,
        size,
    }
}

impl<'a> Strm<'a> {
    pub fn parse(raw: &'a [u8]) -> Result<Self, FormatError> {
        check_magic(raw, 0, FILE_MAGIC)?;
        check_magic(raw, HEAD_AT, HEAD_MAGIC)?;
        let size = |at: usize| word(raw, at).map(|value| value as usize);
        let [encoding, loops, channels, _] = word(raw, 0x18)?.to_le_bytes();
        if channels == 0 {
            return Err(invalid("STRM_channels", 0x1A, 0));
        }
        let clock = word(raw, 0x1C)? >> 16;
        let loop_start = word(raw, 0x20)?;
        let data_at = size(0x28)?;
        let block = Block {
            len: size(0x30)?,
            samples: size(0x34)?,
        };
        let last = Block {
            len: size(0x38)?,
            samples: size(0x3C)?,
        };
        let blocks = size(0x2C)?;
        if last.samples == 0 || (blocks != 1 && block.samples == 0) {
            return Err(invalid("STRM_blocks", 0x2C, blocks));
        }
        let period = u16::try_from(clock * CYCLES_PER_CLOCK)
            .map_err(|_| invalid("STRM_clock", 0x1E, clock as usize))?;
        Ok(Self {
            encoding: WaveEncoding::from_raw(encoding),
            channels,
            period,
            loop_start: (loops != 0).then_some(loop_start),
            blocks,
            block,
            last,
            data: raw
                .get(data_at..)
                .ok_or(invalid("STRM_data", data_at, raw.len()))?,
        })
    }

    pub fn channel(&self, channel: usize) -> Result<Vec<i16>, FormatError> {
        let mut samples = Vec::new();
        let mut row = 0usize;
        for rank in 0..self.blocks {
            let block = if rank + 1 == self.blocks {
                self.last
            } else {
                self.block
            };
            let start = row.saturating_add(channel.saturating_mul(block.len));
            let raw = start
                .checked_add(block.len)
                .and_then(|end| self.data.get(start..end))
                .ok_or(invalid("STRM_block", start, block.len))?;
            let decoded = self.decode(raw)?;
            let played = decoded.get(..block.samples).ok_or(invalid(
                "STRM_samples",
                start,
                block.samples,
            ))?;
            samples.extend(played);
            row = row.saturating_add(usize::from(self.channels).saturating_mul(block.len));
        }
        Ok(samples)
    }

    fn decode(&self, raw: &[u8]) -> Result<Vec<i16>, FormatError> {
        let swav = Swav {
            encoding: self.encoding,
            loops: false,
            sample_rate: 0,
            timer: 0,
            loop_start: 0,
            non_loop_len: 0,
            samples: raw,
        };
        decode_wave(&swav).map(|wave| wave.samples)
    }
}
