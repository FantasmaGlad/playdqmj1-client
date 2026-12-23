use alloc::borrow::Cow;
use alloc::collections::BTreeSet;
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

#[derive(Debug, Clone, Copy)]
struct NeededWave {
    slot: u16,
    wave: u16,
    prepared: u16,
}

#[derive(Debug)]
pub struct SequenceExtraction {
    parts: SequenceParts<'static>,
    bytecode: Vec<u8>,
    archives: Vec<(u16, u32)>,
    needed: Vec<NeededWave>,
    next: usize,
}

pub fn extract_sequence<'r>(
    index: &SdatIndex,
    sequence: usize,
    read: impl Fn(Range<usize>) -> Option<Cow<'r, [u8]>>,
) -> Result<PreparedSequence, ExtractError> {
    let mut extraction = SequenceExtraction::start(index, sequence, &read)?;
    while !extraction.is_complete() {
        extraction.add_next_wave(index, &read);
    }
    extraction.finish()
}

impl SequenceExtraction {
    pub fn start<'r>(
        index: &SdatIndex,
        sequence: usize,
        read: impl Fn(Range<usize>) -> Option<Cow<'r, [u8]>>,
    ) -> Result<Self, ExtractError> {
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
        let mut extraction = Self {
            parts: SequenceParts {
                summary,
                ..SequenceParts::default()
            },
            bytecode: sseq.bytecode().to_vec(),
            archives: Vec::new(),
            needed: Vec::new(),
            next: 0,
        };
        match index.banks().get(usize::from(info.bank_id)) {
            Some(Some(bank)) => extraction.add_bank(&files, bank),
            _ => extraction.parts.summary.rejected_instruments += 1,
        }
        Ok(extraction)
    }

    pub const fn is_complete(&self) -> bool {
        self.next == self.needed.len()
    }

    pub fn add_next_wave<'r>(
        &mut self,
        index: &SdatIndex,
        read: impl Fn(Range<usize>) -> Option<Cow<'r, [u8]>>,
    ) {
        let Some(&NeededWave { slot, wave, .. }) = self.needed.get(self.next) else {
            return;
        };
        let archive = self.archives.get(usize::from(slot)).copied();
        let known = archive.filter(|(archive, _)| *archive != NO_WAVE_ARCHIVE);
        let Some((archive, address)) = known else {
            self.skip_archive(slot);
            return;
        };
        let files = Files::new(index, read);
        let raw = files.wave_archive(archive);
        let Some((raw, swar)) = raw
            .as_deref()
            .and_then(|raw| Some((raw, Swar::parse(raw).ok()?)))
        else {
            self.parts.summary.rejected_waves += 1;
            self.skip_archive(slot);
            return;
        };
        if let Some(following) = swar.waves().get(usize::from(wave)..)
            && let [sample, ..] = following
        {
            let data = raw.len() - following.iter().map(swav_len).sum::<usize>() + SWAV_HEADER_LEN;
            let data = u32::try_from(data).ok();
            match data.and_then(|data| add_wave(sample, address + data, &mut self.parts)) {
                Some(index) => self.needed[self.next].prepared = index,
                None => self.parts.summary.rejected_waves += 1,
            }
        }
        self.next += 1;
    }

    pub fn finish(mut self) -> Result<PreparedSequence, ExtractError> {
        let regions = self.parts.programs.iter_mut().flatten();
        for region in regions.filter(|region| region.is_wave()) {
            let patch = &mut region.patch;
            let key = (patch.wave_archive, patch.wave);
            let known = self.needed.binary_search_by_key(&key, |n| (n.slot, n.wave));
            patch.wave = known.map_or(NO_WAVE, |at| self.needed[at].prepared);
        }
        let parts = SequenceParts {
            bytecode: &self.bytecode,
            ..self.parts
        };
        PreparedSequence::encode(&parts).ok_or(ExtractError::TooLarge)
    }

    fn skip_archive(&mut self, slot: u16) {
        let left = &self.needed[self.next..];
        self.next += left.iter().take_while(|needed| needed.slot == slot).count();
    }

    fn add_bank<'r, F: Fn(Range<usize>) -> Option<Cow<'r, [u8]>>>(
        &mut self,
        files: &Files<'_, F>,
        bank: &BankInfo,
    ) {
        let summary = &mut self.parts.summary;
        let raw = files.file(bank.file_id).ok();
        let Some(sbnk) = raw.as_deref().and_then(|raw| Sbnk::parse(raw).ok()) else {
            summary.rejected_instruments += 1;
            return;
        };
        for record in sbnk.instruments() {
            let instrument = record.as_ref().map(InstrumentRecord::instrument);
            if matches!(instrument, Some(Err(_))) {
                summary.rejected_instruments += 1;
            }
            let instrument = instrument.and_then(Result::ok);
            self.parts
                .programs
                .push(instrument.as_ref().map_or_else(Vec::new, regions_of));
        }
        self.needed = needed_waves(&self.parts.programs);
        let mut address = 0;
        for &archive in &bank.wave_archives {
            self.archives.push((archive, address));
            address += files.archive_len(archive).next_multiple_of(ARCHIVE_ALIGN);
        }
    }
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

    fn archive_len(&self, archive: u16) -> u32 {
        let info = self.index.wave_archives().get(usize::from(archive));
        info.and_then(Option::as_ref)
            .and_then(|info| self.index.file_range(info.file_id).ok())
            .and_then(|range| u32::try_from(range.len()).ok())
            .unwrap_or(0)
    }

    fn wave_archive(&self, archive: u16) -> Option<Cow<'r, [u8]>> {
        let info = self.index.wave_archives().get(usize::from(archive))?;
        self.file(info.as_ref()?.file_id).ok()
    }
}

const fn swav_len(swav: &Swav<'_>) -> usize {
    SWAV_HEADER_LEN + swav.samples.len()
}

fn add_wave(swav: &Swav<'_>, address: u32, parts: &mut SequenceParts<'_>) -> Option<u16> {
    let wave = Wave::describe(swav, address).filter(Wave::is_playable)?;
    parts.push_wave(wave, &decode_wave(swav).ok()?)
}

fn needed_waves(programs: &[Vec<Region>]) -> Vec<NeededWave> {
    let regions = programs.iter().flatten().filter(|region| region.is_wave());
    let keys: BTreeSet<(u16, u16)> = regions
        .map(|region| (region.patch.wave_archive, region.patch.wave))
        .collect();
    keys.into_iter()
        .map(|(slot, wave)| NeededWave {
            slot,
            wave,
            prepared: NO_WAVE,
        })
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
