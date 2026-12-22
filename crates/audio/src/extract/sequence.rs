use alloc::borrow::Cow;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::ops::Range;

use playdqmj1_core::formats::audio::sbnk::{Instrument, InstrumentRecord, Sbnk};
use playdqmj1_core::formats::audio::sseq::Sseq;
use playdqmj1_core::formats::audio::swar::{Swar, Swav};
use playdqmj1_core::formats::audio::wave::decode_wave;
use playdqmj1_core::formats::audio::{BankInfo, SdatIndex, SeqInfo};

use super::{ExtractError, Files};
use crate::prepared::{NO_WAVE, PreparedSequence, Region, SequenceParts, Summary, Wave};

const NO_WAVE_ARCHIVE: u16 = 0xFFFF;
const MAX_KEY: u8 = 0x7F;
const ARCHIVE_ALIGN: u32 = 32;
const SWAV_HEADER_LEN: usize = 12;
const PLAYER_LIST: usize = 0x18;
const PLAYER_VOICES: usize = 2;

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
    let files = Files::new(index, read);
    let summary = summary_of(sequence_id, info, files.player_voices(info.player_id));
    if !summary.is_in_range() {
        return Err(ExtractError::SequenceOutOfRange(sequence));
    }
    let raw = files.file(info.file_id)?;
    let sseq = Sseq::parse(&raw).map_err(ExtractError::Format)?;
    let mut parts = SequenceParts {
        summary,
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

impl<'r, F: Fn(Range<usize>) -> Option<Cow<'r, [u8]>>> Files<'_, F> {
    fn player_voices(&self, player: u8) -> u16 {
        self.info_record(PLAYER_LIST, player)
            .and_then(|record| self.word(record))
            .map_or(0, |word| (word >> (PLAYER_VOICES * 8)) as u16)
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
