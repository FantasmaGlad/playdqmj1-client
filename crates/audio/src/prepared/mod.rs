mod sequence;
mod wave;

pub use sequence::{
    NO_WAVE, NOISE_KIND, PSG_KIND, PreparedSequence, Region, SequenceParts, Summary,
};
pub use wave::{LEAD, TAIL, Wave, WaveFormat, WaveView};

fn word(bytes: &[u8], index: usize) -> u32 {
    bytes
        .get(index * 4..)
        .and_then(<[u8]>::first_chunk::<4>)
        .map_or(0, |raw| u32::from_le_bytes(*raw))
}

fn count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn short_count(count: u32) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}
