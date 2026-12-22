use alloc::vec::Vec;

use playdqmj1_core::formats::audio::swar::{Swav, WaveEncoding};
use playdqmj1_core::formats::audio::wave::PcmWave;

use super::word;

pub const LEAD: usize = 8;
pub const TAIL: usize = 16;
pub const WAVE_LEN: usize = 20;
const PCM_ONE: f32 = 32_768.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaveFormat {
    Pcm8,
    Pcm16,
    Adpcm,
}

impl WaveFormat {
    pub const fn from_encoding(encoding: WaveEncoding) -> Option<Self> {
        match encoding {
            WaveEncoding::Pcm8 => Some(Self::Pcm8),
            WaveEncoding::Pcm16 => Some(Self::Pcm16),
            WaveEncoding::ImaAdpcm => Some(Self::Adpcm),
            WaveEncoding::Unknown(_) => None,
        }
    }

    const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Pcm8),
            1 => Some(Self::Pcm16),
            2 => Some(Self::Adpcm),
            _ => None,
        }
    }

    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn source_bits(self) -> u8 {
        match self {
            Self::Pcm8 => 8,
            Self::Pcm16 => 16,
            Self::Adpcm => 4,
        }
    }

    const fn samples(self, words: u64) -> u64 {
        match self {
            Self::Pcm8 => words * 4,
            Self::Pcm16 => words * 2,
            Self::Adpcm => words.saturating_sub(1) * 8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wave {
    pub start: u32,
    pub address: u32,
    pub length_words: u32,
    pub loop_words: u16,
    pub timer: u16,
    pub format: WaveFormat,
    pub loops: bool,
    pub sample_rate: u16,
}

impl Wave {
    pub fn describe(swav: &Swav<'_>, address: u32) -> Option<Self> {
        Some(Self {
            start: 0,
            address,
            length_words: swav.non_loop_len,
            loop_words: swav.loop_start,
            timer: swav.timer,
            format: WaveFormat::from_encoding(swav.encoding)?,
            loops: swav.loops,
            sample_rate: swav.sample_rate.max(1),
        })
    }

    pub(super) fn encode(&self) -> [u8; WAVE_LEN] {
        let mut out = [0; WAVE_LEN];
        out[0..4].copy_from_slice(&self.start.to_le_bytes());
        out[4..8].copy_from_slice(&self.address.to_le_bytes());
        out[8..12].copy_from_slice(&self.length_words.to_le_bytes());
        out[12..14].copy_from_slice(&self.loop_words.to_le_bytes());
        out[14..16].copy_from_slice(&self.timer.to_le_bytes());
        out[16] = self.format.code();
        out[17] = u8::from(self.loops);
        out[18..20].copy_from_slice(&self.sample_rate.to_le_bytes());
        out
    }

    pub(super) fn decode(bytes: &[u8; WAVE_LEN]) -> Option<Self> {
        Some(Self {
            start: word(bytes, 0),
            address: word(bytes, 1),
            length_words: word(bytes, 2),
            loop_words: u16::from_le_bytes([bytes[12], bytes[13]]),
            timer: u16::from_le_bytes([bytes[14], bytes[15]]),
            format: WaveFormat::from_code(bytes[16])?,
            loops: bytes[17] != 0,
            sample_rate: u16::from_le_bytes([bytes[18], bytes[19]]),
        })
    }

    pub fn len(&self) -> usize {
        let words = u64::from(self.loop_words) + u64::from(self.length_words);
        usize::try_from(self.format.samples(words)).unwrap_or(usize::MAX)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn loop_start(&self) -> usize {
        self.format.samples(u64::from(self.loop_words)) as usize
    }

    pub fn is_playable(&self) -> bool {
        !self.is_empty() && (!self.loops || self.loop_start() < self.len())
    }

    pub(super) fn fits(&self, samples: usize) -> bool {
        let start = self.start as usize;
        self.is_playable()
            && self.sample_rate > 0
            && start >= LEAD
            && start
                .checked_add(self.len())
                .and_then(|end| end.checked_add(TAIL))
                .is_some_and(|end| end <= samples)
    }

    pub(super) fn append(mut self, pcm: &PcmWave, samples: &mut Vec<i16>) -> Option<Self> {
        let played = pcm.samples.get(..self.len())?;
        samples.extend([0; LEAD]);
        self.start = u32::try_from(samples.len()).ok()?;
        samples.extend(played);
        if self.loops {
            let repeated = played[self.loop_start()..].iter().cycle();
            samples.extend(repeated.take(TAIL));
        } else {
            samples.extend([0; TAIL]);
        }
        Some(self)
    }

    pub fn bits_between(&self, start: usize, end: usize) -> u64 {
        let end = if self.loops { end } else { end.min(self.len()) };
        end.saturating_sub(start) as u64 * u64::from(self.format.source_bits())
    }

    pub fn view<'a>(&self, samples: &'a [[u8; 2]]) -> Option<WaveView<'a>> {
        let start = self.start as usize;
        Some(WaveView {
            samples: samples.get(start..start.checked_add(self.len())?)?,
            loop_start: self.loop_start(),
            loops: self.loops,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WaveView<'a> {
    samples: &'a [[u8; 2]],
    pub loop_start: usize,
    pub loops: bool,
}

impl WaveView<'_> {
    pub const fn len(&self) -> usize {
        self.samples.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn at(&self, index: usize) -> f32 {
        f32::from(i16::from_le_bytes(self.samples[index])) / PCM_ONE
    }
}
