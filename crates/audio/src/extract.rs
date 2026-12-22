use alloc::borrow::Cow;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::fmt;
use core::ops::Range;

use playdqmj1_core::formats::FormatError;
use playdqmj1_core::formats::audio::sbnk::{Instrument, InstrumentRecord, Sbnk};
use playdqmj1_core::formats::audio::sseq::Sseq;
use playdqmj1_core::formats::audio::swar::{Swar, Swav};
use playdqmj1_core::formats::audio::wave::decode_wave;
use playdqmj1_core::formats::audio::{BankInfo, SdatIndex, SeqInfo};

use crate::prepared::{NO_WAVE, PreparedSequence, Region, SequenceParts, Summary, Wave};

const NO_WAVE_ARCHIVE: u16 = 0xFFFF;
const MAX_KEY: u8 = 0x7F;
const ARCHIVE_ALIGN: u32 = 32;
const SWAV_HEADER_LEN: usize = 12;
const INFO_POINTER: usize = 0x18;
const PLAYER_LIST_POINTER: usize = 0x18;
const PLAYER_VOICES: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractError {
    UnknownSequence(usize),
    UnreadableFile(u16),
    Format(FormatError),
    TooLarge,
}

impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownSequence(index) => write!(f, "no sequence {index} in the sound archive"),
            Self::UnreadableFile(id) => write!(f, "sound file {id} is outside the archive"),
            Self::Format(err) => write!(f, "{err}"),
            Self::TooLarge => f.write_str("sequence data exceeds the 32 bit sample index"),
        }
    }
}

impl core::error::Error for ExtractError {}

type NeededWaves = BTreeMap<(u16, u16), u16>;

pub fn extract_sequence<'r>(
    index: &SdatIndex,
    sequence: usize,
    read: impl Fn(Range<usize>) -> Option<Cow<'r, [u8]>>,
) -> Result<PreparedSequence, ExtractError> {
    let unknown = ExtractError::UnknownSequence(sequence);
    let sequence_id = u16::try_from(sequence).map_err(|_| unknown.clone())?;
    let info = index
        .sequences()
        .get(sequence)
        .copied()
        .flatten()
        .ok_or(unknown)?;
    let files = Files { index, read };
    let raw = files.file(info.file_id)?;
    let sseq = Sseq::parse(&raw).map_err(ExtractError::Format)?;
    let mut parts = SequenceParts {
        summary: summary_of(sequence_id, info, files.player_voices(info.player_id)),
        bytecode: sseq.bytecode(),
        ..SequenceParts::default()
    };
    if let Some(Some(bank)) = index.banks().get(usize::from(info.bank_id)) {
        files.add_bank(bank, &mut parts);
    }
    PreparedSequence::encode(&parts).ok_or(ExtractError::TooLarge)
}

fn summary_of(sequence_id: u16, info: SeqInfo, voices: u16) -> Summary {
    Summary {
        sequence_id,
        bank_id: info.bank_id,
        volume: info.volume,
        voice_priority: info.channel_priority,
        player_priority: info.player_priority,
        player: info.player_id,
        voices,
        ..Summary::default()
    }
}

struct Files<'i, F> {
    index: &'i SdatIndex,
    read: F,
}

impl<'r, F: Fn(Range<usize>) -> Option<Cow<'r, [u8]>>> Files<'_, F> {
    fn file(&self, id: u16) -> Result<Cow<'r, [u8]>, ExtractError> {
        let range = self.index.file_range(id).map_err(ExtractError::Format)?;
        (self.read)(range).ok_or(ExtractError::UnreadableFile(id))
    }

    fn word(&self, at: usize) -> Option<usize> {
        let raw = (self.read)(at..at.checked_add(4)?)?;
        let word = u32::from_le_bytes(*raw.first_chunk()?);
        usize::try_from(word).ok()
    }

    fn player_voices(&self, player: u8) -> u16 {
        self.player_record(player)
            .and_then(|record| self.word(record))
            .map_or(0, |word| (word >> (PLAYER_VOICES * 8)) as u16)
    }

    fn player_record(&self, player: u8) -> Option<usize> {
        let info = self.word(INFO_POINTER)?;
        let list = info.checked_add(self.word(info.checked_add(PLAYER_LIST_POINTER)?)?)?;
        if usize::from(player) >= self.word(list)? {
            return None;
        }
        let entry = list.checked_add(4 + usize::from(player) * 4)?;
        let offset = self.word(entry).filter(|&offset| offset != 0)?;
        info.checked_add(offset)
    }

    fn add_bank(&self, bank: &BankInfo, parts: &mut SequenceParts<'_>) {
        let raw = self.file(bank.file_id).ok();
        let Some(sbnk) = raw.as_deref().and_then(|raw| Sbnk::parse(raw).ok()) else {
            parts.summary.rejected_instruments += 1;
            return;
        };
        for record in sbnk.instruments() {
            let instrument = record.as_ref().map(InstrumentRecord::instrument);
            if matches!(instrument, Some(Err(_))) {
                parts.summary.rejected_instruments += 1;
            }
            let instrument = instrument.and_then(Result::ok);
            parts
                .programs
                .push(instrument.as_ref().map_or_else(Vec::new, regions_of));
        }
        let mut needed = needed_waves(&parts.programs);
        let mut address = 0;
        for (slot, &archive) in (0u16..).zip(&bank.wave_archives) {
            let mut waves = needed.range_mut((slot, 0)..=(slot, u16::MAX)).peekable();
            if archive != NO_WAVE_ARCHIVE && waves.peek().is_some() {
                self.add_waves(archive, address, waves, parts);
            }
            address += self.archive_len(archive).next_multiple_of(ARCHIVE_ALIGN);
        }
        for region in parts.programs.iter_mut().flatten().filter(|r| r.is_wave()) {
            let patch = &mut region.patch;
            patch.wave = needed
                .get(&(patch.wave_archive, patch.wave))
                .copied()
                .unwrap_or(NO_WAVE);
        }
    }

    fn archive_len(&self, archive: u16) -> u32 {
        let info = self.index.wave_archives().get(usize::from(archive));
        info.and_then(Option::as_ref)
            .and_then(|info| self.index.file_range(info.file_id).ok())
            .and_then(|range| u32::try_from(range.len()).ok())
            .unwrap_or(0)
    }

    fn add_waves<'n>(
        &self,
        archive: u16,
        address: u32,
        needed: impl Iterator<Item = (&'n (u16, u16), &'n mut u16)>,
        parts: &mut SequenceParts<'_>,
    ) {
        let info = self.index.wave_archives().get(usize::from(archive));
        let raw = info
            .and_then(Option::as_ref)
            .and_then(|info| self.file(info.file_id).ok());
        let Some((raw, swar)) = raw
            .as_deref()
            .and_then(|raw| Some((raw, Swar::parse(raw).ok()?)))
        else {
            parts.summary.rejected_waves += 1;
            return;
        };
        for (&(_, wave), slot) in needed {
            let Some(sample) = swar.waves().get(usize::from(wave)) else {
                continue;
            };
            let following = &swar.waves()[usize::from(wave)..];
            let data = raw.len() - following.iter().map(swav_len).sum::<usize>() + SWAV_HEADER_LEN;
            match u32::try_from(data)
                .ok()
                .and_then(|data| add_wave(sample, address + data, parts))
            {
                Some(index) => *slot = index,
                None => parts.summary.rejected_waves += 1,
            }
        }
    }
}

const fn swav_len(swav: &Swav<'_>) -> usize {
    SWAV_HEADER_LEN + swav.samples.len()
}

fn add_wave(swav: &Swav<'_>, address: u32, parts: &mut SequenceParts<'_>) -> Option<u16> {
    let wave = Wave::describe(swav, address).filter(Wave::is_playable)?;
    parts.push_wave(wave, &decode_wave(swav).ok()?)
}

fn needed_waves(programs: &[Vec<Region>]) -> NeededWaves {
    programs
        .iter()
        .flatten()
        .filter(|region| region.is_wave())
        .map(|region| ((region.patch.wave_archive, region.patch.wave), NO_WAVE))
        .collect()
}

fn regions_of(instrument: &Instrument) -> Vec<Region> {
    let mut regions: Vec<Region> = Vec::new();
    for key in 0..=MAX_KEY {
        let Some(&patch) = instrument.resolve(key) else {
            continue;
        };
        match regions.last_mut() {
            Some(last) if last.high_key + 1 == key && last.patch == patch => last.high_key = key,
            _ => regions.push(Region {
                low_key: key,
                high_key: key,
                patch,
            }),
        }
    }
    regions
}
