use core::num::TryFromIntError;

use crate::driver::{SEQUENCE_PLAYERS, STREAM_PLAYERS};
use crate::output::{OUTPUT_WORDS, OutputReport};
use crate::quality::AudioQuality;
use crate::volume::MasterVolume;

const REJECTED_COMMANDS_AT: usize = 9;
const MASTER_VOLUME_AT: usize = 15;
const OUTPUT_AT: usize = 18;
const VOICES_AT: usize = OUTPUT_AT + OUTPUT_WORDS;
const VOICE_WORDS: usize = 4;
const APPLIED_COMMANDS_AT: usize = VOICES_AT + VOICE_WORDS;
const PRIORITIES_AT: usize = APPLIED_COMMANDS_AT + 1;
const PRIORITY_WORDS: usize = (SEQUENCE_PLAYERS + STREAM_PLAYERS) as usize / 4;
pub const REPORT_WORDS: usize = PRIORITIES_AT + PRIORITY_WORDS;
pub const OUTPUT_CHANNELS: u8 = 2;
pub const OUTPUT_BITS: u8 = 32;
const NO_ID: u32 = u32::MAX;

pub(crate) const fn quality_code(quality: AudioQuality) -> u8 {
    match quality {
        AudioQuality::Classic => 0,
        AudioQuality::High => 1,
        AudioQuality::Ultra => 2,
    }
}

pub(crate) const fn quality_of(code: u32) -> Option<AudioQuality> {
    match code {
        0 => Some(AudioQuality::Classic),
        1 => Some(AudioQuality::High),
        2 => Some(AudioQuality::Ultra),
        _ => None,
    }
}

fn id_word(id: Option<u16>) -> u32 {
    id.map_or(NO_ID, u32::from)
}

fn word_id(word: u32) -> Result<Option<u16>, TryFromIntError> {
    if word == NO_ID {
        return Ok(None);
    }
    u16::try_from(word).map(Some)
}

fn count_word(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

const fn counter_words(counter: u64) -> [u32; 2] {
    [counter as u32, (counter >> 32) as u32]
}

fn words_counter(low: u32, high: u32) -> u64 {
    u64::from(low) | (u64::from(high) << 32)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioMetrics {
    pub active_sseq_id: Option<u16>,
    pub active_sbnk_id: Option<u16>,
    pub active_channels: usize,
    pub sample_rate: u32,
    pub quality: AudioQuality,
    pub rejected_waves: u32,
    pub rejected_instruments: u32,
    pub missed_notes: u32,
    pub missing_waves: u32,
    pub lost_notes: u32,
    pub stolen_voices: u32,
    pub sequence_players: u32,
    pub stream_players: u32,
    pub sequence_priorities: [u8; SEQUENCE_PLAYERS as usize],
    pub stream_priorities: [u8; STREAM_PLAYERS as usize],
    pub frames_rendered: u64,
    pub source_bits: u64,
    pub output_channels: u8,
    pub output_bits: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioRates {
    pub output_bits_per_second: u64,
    pub source_bits_per_second: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerReport {
    pub metrics: Option<AudioMetrics>,
    pub master_volume: Option<MasterVolume>,
    pub applied_commands: u32,
    pub rejected_commands: u32,
    pub output: OutputReport,
}

impl PlayerReport {
    pub fn rates_since(&self, earlier: &Self) -> Option<AudioRates> {
        let (now, then) = (self.metrics?, earlier.metrics?);
        if now.sample_rate != then.sample_rate {
            return None;
        }
        let rate = u64::from(now.sample_rate);
        let frames = now.frames_rendered.checked_sub(then.frames_rendered)?;
        let bits = now.source_bits.checked_sub(then.source_bits)?;
        Some(AudioRates {
            output_bits_per_second: rate
                * u64::from(now.output_channels)
                * u64::from(now.output_bits),
            source_bits_per_second: bits.checked_mul(rate)?.checked_div(frames)?,
        })
    }

    pub fn to_words(&self) -> [u32; REPORT_WORDS] {
        let mut words = [0; REPORT_WORDS];
        if let Some(metrics) = &self.metrics {
            words[..OUTPUT_AT].copy_from_slice(&metrics_words(metrics));
            words[VOICES_AT..APPLIED_COMMANDS_AT].copy_from_slice(&voice_words(metrics));
            let (sequences, _) = metrics.sequence_priorities.as_chunks();
            let (streams, _) = metrics.stream_priorities.as_chunks();
            let priorities = sequences.iter().chain(streams);
            for (word, players) in words[PRIORITIES_AT..].iter_mut().zip(priorities) {
                *word = u32::from_le_bytes(*players);
            }
        }
        words[REJECTED_COMMANDS_AT] = self.rejected_commands;
        words[APPLIED_COMMANDS_AT] = self.applied_commands;
        words[MASTER_VOLUME_AT] = self.master_volume.map_or(NO_ID, |v| u32::from(v.step()));
        words[OUTPUT_AT..VOICES_AT].copy_from_slice(&self.output.to_words());
        words
    }

    pub fn from_words(words: &[u32]) -> Option<Self> {
        let words: &[u32; REPORT_WORDS] = words.try_into().ok()?;
        let metrics = match words[0] {
            0 => None,
            1 => Some(metrics_of(words)?),
            _ => return None,
        };
        let master_volume = match words[MASTER_VOLUME_AT] {
            NO_ID => None,
            step => Some(MasterVolume::from_step(u8::try_from(step).ok()?)?),
        };
        Some(Self {
            metrics,
            master_volume,
            applied_commands: words[APPLIED_COMMANDS_AT],
            rejected_commands: words[REJECTED_COMMANDS_AT],
            output: OutputReport::from_words(*words[OUTPUT_AT..].first_chunk()?)?,
        })
    }
}

fn metrics_words(m: &AudioMetrics) -> [u32; OUTPUT_AT] {
    let [frames_low, frames_high] = counter_words(m.frames_rendered);
    let [bits_low, bits_high] = counter_words(m.source_bits);
    [
        1,
        id_word(m.active_sseq_id),
        id_word(m.active_sbnk_id),
        count_word(m.active_channels),
        m.sample_rate,
        u32::from(quality_code(m.quality)),
        m.rejected_waves,
        m.rejected_instruments,
        m.missed_notes,
        0,
        m.missing_waves,
        frames_low,
        frames_high,
        bits_low,
        bits_high,
        0,
        u32::from(m.output_channels),
        u32::from(m.output_bits),
    ]
}

const fn voice_words(m: &AudioMetrics) -> [u32; VOICE_WORDS] {
    [
        m.lost_notes,
        m.stolen_voices,
        m.sequence_players,
        m.stream_players,
    ]
}

fn metrics_of(words: &[u32; REPORT_WORDS]) -> Option<AudioMetrics> {
    let mut priorities = [[0; 4]; PRIORITY_WORDS];
    for (players, word) in priorities.iter_mut().zip(&words[PRIORITIES_AT..]) {
        *players = word.to_le_bytes();
    }
    let (sequences, streams) = priorities.as_flattened().split_first_chunk()?;
    Some(AudioMetrics {
        active_sseq_id: word_id(words[1]).ok()?,
        active_sbnk_id: word_id(words[2]).ok()?,
        active_channels: usize::try_from(words[3]).ok()?,
        sample_rate: words[4],
        quality: quality_of(words[5])?,
        rejected_waves: words[6],
        rejected_instruments: words[7],
        missed_notes: words[8],
        missing_waves: words[10],
        lost_notes: words[VOICES_AT],
        stolen_voices: words[VOICES_AT + 1],
        sequence_players: words[VOICES_AT + 2],
        stream_players: words[VOICES_AT + 3],
        sequence_priorities: *sequences,
        stream_priorities: *streams.first_chunk()?,
        frames_rendered: words_counter(words[11], words[12]),
        source_bits: words_counter(words[13], words[14]),
        output_channels: u8::try_from(words[16]).ok()?,
        output_bits: u8::try_from(words[17]).ok()?,
    })
}
