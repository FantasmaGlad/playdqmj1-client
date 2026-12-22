use alloc::vec::Vec;
use core::fmt;

use super::wave::{LEAD, Span, TAIL, WaveFormat, append_guarded};
use super::word;
use crate::driver::{CHANNELS, LOUDEST, STREAM_PLAYERS};

pub const STREAM_CHANNELS: usize = 2;
const MAGIC: [u8; 4] = *b"STR1";
const HEADER_LEN: usize = 24;
const NO_VOICE: u8 = u8::MAX;
const NO_LOOP: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamHead {
    pub stream_id: u16,
    pub period: u16,
    pub volume: u8,
    pub priority: u8,
    pub player: u8,
    pub format: WaveFormat,
    pub voices: [Option<u8>; STREAM_CHANNELS],
    pub len: u32,
    pub loop_start: Option<u32>,
}

impl StreamHead {
    fn encode(&self) -> [u8; HEADER_LEN] {
        let voices = self.voices.map(|voice| voice.unwrap_or(NO_VOICE));
        let playback = [self.volume, self.priority, self.player, self.format.code()];
        let loop_start = self.loop_start.unwrap_or(NO_LOOP);
        let mut out = [0; HEADER_LEN];
        out[0..4].copy_from_slice(&MAGIC);
        out[4..6].copy_from_slice(&self.stream_id.to_le_bytes());
        out[6..8].copy_from_slice(&self.period.to_le_bytes());
        out[8..12].copy_from_slice(&playback);
        out[12..14].copy_from_slice(&voices);
        out[16..20].copy_from_slice(&self.len.to_le_bytes());
        out[20..24].copy_from_slice(&loop_start.to_le_bytes());
        out
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < HEADER_LEN || !bytes.starts_with(&MAGIC) {
            return None;
        }
        let [volume, priority, player, format] = word(bytes, 2).to_le_bytes();
        let voice = |voice: u8| (voice != NO_VOICE).then_some(voice);
        let head = Self {
            stream_id: word(bytes, 1) as u16,
            period: (word(bytes, 1) >> 16) as u16,
            volume,
            priority,
            player,
            format: WaveFormat::from_code(format)?,
            voices: [voice(bytes[12]), voice(bytes[13])],
            len: word(bytes, 4),
            loop_start: Some(word(bytes, 5)).filter(|&start| start != NO_LOOP),
        };
        head.is_in_range().then_some(head)
    }

    fn is_in_range(&self) -> bool {
        let [first, second] = self.voices;
        let exists = |voice: Option<u8>| voice.is_none_or(|voice| usize::from(voice) < CHANNELS);
        self.volume <= LOUDEST
            && self.player < STREAM_PLAYERS
            && first.is_some()
            && first != second
            && self.voices.into_iter().all(exists)
            && self.period > 0
            && self.len > 0
            && self.loop_start.is_none_or(|start| start < self.len)
    }

    const fn guarded_len(&self) -> usize {
        LEAD + self.len as usize + TAIL
    }

    fn sample_count(&self) -> Option<usize> {
        let channels = self.voices.iter().flatten().count();
        let guards = channels.checked_mul(LEAD + TAIL)?;
        channels.checked_mul(self.len as usize)?.checked_add(guards)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PreparedStream {
    bytes: Vec<u8>,
    head: StreamHead,
}

impl fmt::Debug for PreparedStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreparedStream")
            .field("head", &self.head)
            .field("bytes", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

impl PreparedStream {
    pub fn encode(head: &StreamHead, channels: &[Vec<i16>]) -> Option<Self> {
        let mut samples = Vec::new();
        for channel in channels {
            let played = channel.get(..head.len as usize)?;
            append_guarded(played, head.loop_start.map(|at| at as usize), &mut samples);
        }
        let mut bytes = Vec::with_capacity(HEADER_LEN + samples.len() * 2);
        bytes.extend(head.encode());
        bytes.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
        Self::from_bytes(bytes)
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Option<Self> {
        let head = StreamHead::decode(&bytes)?;
        let expected = head.sample_count()?.checked_mul(2)?;
        (bytes.len() - HEADER_LEN == expected).then_some(Self { bytes, head })
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub const fn byte_len(&self) -> usize {
        self.bytes.len()
    }

    pub const fn head(&self) -> &StreamHead {
        &self.head
    }

    pub fn samples(&self) -> &[[u8; 2]] {
        self.bytes[HEADER_LEN..].as_chunks().0
    }

    pub fn span(&self, channel: u16) -> Option<Span> {
        let channel = usize::from(channel);
        self.head.voices.get(channel).copied().flatten()?;
        Some(Span {
            start: LEAD + channel * self.head.guarded_len(),
            len: self.head.len as usize,
            loop_start: self.head.loop_start.map(|start| start as usize),
            source_bits: self.head.format.source_bits(),
        })
    }
}
