use std::borrow::Cow;
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use playdqmj1_audio::{AudioCommand, ExtractError, PreparedSequence, SequenceExtraction};
use playdqmj1_core::formats::audio::{SDAT_HEADER_LEN, SdatIndex};

use super::Session;
use crate::rom_store::RomStore;

const MIN_SEQUENCE_BYTES: usize = 64;
const COPIED_BYTES_PER_STEP: usize = 1 << 20;

#[derive(Debug)]
pub(super) struct SoundArchive {
    start: usize,
    head: Vec<u8>,
    index: SdatIndex,
}

impl SoundArchive {
    pub(super) fn open(store: &RomStore) -> Result<Self, ExtractError> {
        let path = store.index().profile().sdat_path;
        let archive = store.file_range_by_path(path).unwrap_or_default();
        let head = |len: usize| {
            let end = archive.end.min(archive.start.saturating_add(len));
            store.read(archive.start..end).unwrap_or_default()
        };
        let head_len = SdatIndex::head_len(&head(SDAT_HEADER_LEN)).map_err(ExtractError::Format)?;
        let head = head(head_len).into_owned();
        let index = SdatIndex::parse(&head, archive.len()).map_err(ExtractError::Format)?;
        Ok(Self {
            start: archive.start,
            head,
            index,
        })
    }

    pub(super) fn playable_sequences(&self) -> Vec<(usize, String)> {
        let symbols = self.index.sequence_symbols();
        let sequences = self.index.sequences().iter().enumerate();
        sequences
            .filter_map(|(index, entry)| {
                let file = self.index.file_range(entry.as_ref()?.file_id).ok()?;
                (file.len() > MIN_SEQUENCE_BYTES).then(|| {
                    let label = symbols
                        .get(index)
                        .and_then(Option::clone)
                        .unwrap_or_else(|| format!("SEQ_{index:03}"));
                    (index, label)
                })
            })
            .collect()
    }

    fn files_of(&self, id: usize) -> Vec<Range<usize>> {
        let Some(sequence) = self.index.sequences().get(id).copied().flatten() else {
            return Vec::new();
        };
        let bank = self.index.banks().get(usize::from(sequence.bank_id));
        let bank = bank.copied().flatten();
        let archives = bank.into_iter().flat_map(|bank| bank.wave_archives);
        let waves = archives.filter_map(|archive| {
            let info = self.index.wave_archives().get(usize::from(archive))?;
            Some(info.as_ref()?.file_id)
        });
        let mut files: Vec<Range<usize>> = waves
            .chain(bank.map(|bank| bank.file_id))
            .chain([sequence.file_id])
            .filter_map(|file| self.index.file_range(file).ok())
            .collect();
        files.dedup();
        files
    }
}

pub struct SequenceJob {
    ticket: u32,
    id: usize,
    sounds: Arc<SoundArchive>,
    wanted: Vec<Range<usize>>,
    copied: Vec<(Range<usize>, Vec<u8>)>,
    extraction: Option<SequenceExtraction>,
}

#[derive(Debug)]
pub enum SequenceStep {
    Working(SequenceJob),
    Ready(SequenceResult),
}

impl fmt::Debug for SequenceJob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SequenceJob")
            .field("ticket", &self.ticket)
            .field("id", &self.id)
            .field("copied_bytes", &self.copied_bytes())
            .finish_non_exhaustive()
    }
}

impl SequenceJob {
    pub fn copied_bytes(&self) -> usize {
        self.copied.iter().map(|(_, bytes)| bytes.len()).sum()
    }

    fn copy_some(&mut self, store: &RomStore) {
        let start = self.copied_bytes();
        while let Some(range) = self.wanted.pop() {
            let from = |offset: usize| self.sounds.start.saturating_add(offset);
            if let Some(bytes) = store.read(from(range.start)..from(range.end)) {
                self.copied.push((range, bytes.into_owned()));
            }
            if self.copied_bytes() - start >= COPIED_BYTES_PER_STEP {
                return;
            }
        }
    }

    fn read(&self, range: &Range<usize>) -> Option<Cow<'_, [u8]>> {
        let copied = self.copied.iter().find(|(known, _)| known == range);
        copied
            .map(|(_, bytes)| bytes.as_slice())
            .or_else(|| self.sounds.head.get(range.clone()))
            .map(Cow::Borrowed)
    }

    pub fn run(self) -> SequenceResult {
        let mut job = self;
        loop {
            match job.step() {
                SequenceStep::Working(next) => job = next,
                SequenceStep::Ready(result) => return result,
            }
        }
    }

    pub fn step(mut self) -> SequenceStep {
        let extraction = self.extraction.take();
        let index = &self.sounds.index;
        let read = |range: Range<usize>| self.read(&range);
        let extraction = match extraction {
            None => SequenceExtraction::start(index, self.id, read),
            Some(extraction) if extraction.is_complete() => {
                return SequenceStep::Ready(self.done(extraction.finish()));
            }
            Some(mut extraction) => {
                extraction.add_next_wave(index, read);
                Ok(extraction)
            }
        };
        match extraction {
            Ok(extraction) => SequenceStep::Working(Self {
                extraction: Some(extraction),
                ..self
            }),
            Err(err) => SequenceStep::Ready(self.done(Err(err))),
        }
    }

    fn done(&self, prepared: Result<PreparedSequence, ExtractError>) -> SequenceResult {
        SequenceResult {
            ticket: self.ticket,
            id: self.id,
            prepared: prepared.map_err(|err| err.to_string()),
        }
    }

    pub const fn ticket(&self) -> SequenceTicket {
        SequenceTicket {
            ticket: self.ticket,
            id: self.id,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SequenceTicket {
    ticket: u32,
    id: usize,
}

impl SequenceTicket {
    pub fn refused(self, reason: impl Into<String>) -> SequenceResult {
        SequenceResult {
            ticket: self.ticket,
            id: self.id,
            prepared: Err(reason.into()),
        }
    }
}

#[derive(Debug)]
pub struct SequenceResult {
    ticket: u32,
    id: usize,
    prepared: Result<PreparedSequence, String>,
}

#[derive(Debug, Default)]
pub(super) struct Music {
    pub(super) shown: Option<usize>,
    played: Option<usize>,
    ticket: u32,
    job: Option<SequenceJob>,
}

impl Music {
    pub(super) const fn is_pending(&self) -> bool {
        self.job.is_some()
    }

    pub(super) fn forget(&mut self) {
        *self = Self {
            ticket: self.ticket.wrapping_add(1),
            ..Self::default()
        };
    }
}

impl Session {
    pub fn sequences(&self) -> &[(usize, String)] {
        &self.rom.sequences
    }

    pub const fn sequence_index(&self) -> Option<usize> {
        self.music.shown
    }

    pub fn select_sequence(&mut self, index: usize) -> bool {
        let sounds = self.rom.sounds.as_ref();
        let Some((&(id, _), sounds)) = self.rom.sequences.get(index).zip(sounds) else {
            return false;
        };
        self.music.shown = Some(index);
        self.music.ticket = self.music.ticket.wrapping_add(1);
        self.music.job = Some(SequenceJob {
            ticket: self.music.ticket,
            id,
            wanted: sounds.files_of(id),
            copied: Vec::new(),
            extraction: None,
            sounds: Arc::clone(sounds),
        });
        true
    }

    pub fn progress_sequence(&mut self) -> Option<SequenceJob> {
        let store = self.rom.store.as_ref()?;
        let job = self.music.job.as_mut()?;
        job.copy_some(store);
        self.music.job.take_if(|job| job.wanted.is_empty())
    }

    pub const fn is_awaited(&self, ticket: SequenceTicket) -> bool {
        ticket.ticket == self.music.ticket
    }

    pub fn finish_sequence(&mut self, result: SequenceResult) {
        if result.ticket != self.music.ticket {
            return;
        }
        match result.prepared {
            Ok(sequence) => {
                self.music.played = self.music.shown;
                self.audio_outbox.push(AudioCommand::StopAll);
                self.audio_outbox
                    .push(AudioCommand::Play(Arc::new(sequence)));
            }
            Err(reason) => {
                self.music.shown = self.music.played;
                self.log
                    .push(format!("sequence {} rejected: {reason}", result.id));
            }
        }
    }
}
