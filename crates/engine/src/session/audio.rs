use core::ops::Range;
use std::sync::Arc;

use playdqmj1_audio::{
    AudioCommand, ExtractError, OutputReport, OutputState, PlayerReport, PreparedSequence,
    extract_sequence,
};
use playdqmj1_core::formats::audio::{SDAT_HEADER_LEN, SdatIndex};

use super::Session;
use crate::rom_store::RomStore;

const MIN_SEQUENCE_BYTES: usize = 64;

impl Session {
    pub fn sequences(&self) -> &[(usize, String)] {
        &self.rom.sequences
    }

    pub fn select_sequence(&mut self, index: usize) -> bool {
        if index >= self.rom.sequences.len() {
            return false;
        }
        self.sequence_index = Some(index);
        self.rom.sdat_pending = true;
        true
    }

    pub const fn sequence_index(&self) -> Option<usize> {
        self.sequence_index
    }

    pub fn drain_audio_commands(&mut self) -> Vec<AudioCommand> {
        core::iter::from_fn(|| self.next_audio_command()).collect()
    }

    pub fn next_audio_command(&mut self) -> Option<AudioCommand> {
        if self.audio_outbox.is_empty() {
            return self.take_play();
        }
        Some(self.audio_outbox.remove(0))
    }

    pub const fn take_sdat_range(&mut self) -> Option<Range<usize>> {
        None
    }

    fn take_play(&mut self) -> Option<AudioCommand> {
        if !core::mem::take(&mut self.rom.sdat_pending) {
            return None;
        }
        let &(id, _) = self.rom.sequences.get(self.sequence_index?)?;
        let store = self.rom.store.as_ref()?;
        match SoundArchive::open(store).and_then(|archive| archive.sequence(id)) {
            Ok(sequence) => Some(AudioCommand::Play(Arc::new(sequence))),
            Err(err) => {
                self.log.push(format!("sequence {id} rejected: {err}"));
                None
            }
        }
    }

    pub fn report_audio(&mut self, report: PlayerReport, underruns: Option<u32>) {
        self.log_output_change(self.audio_output(), report.output);
        self.audio_report = Some(report);
        self.audio_underruns = underruns;
    }

    pub fn audio_output(&self) -> OutputReport {
        self.audio_report
            .map_or_else(OutputReport::default, |report| report.output)
    }

    fn log_output_change(&mut self, before: OutputReport, now: OutputReport) {
        if before.state != now.state {
            match (before.state, now.state) {
                (_, OutputState::Down(fault)) => {
                    self.log.push(format!("audio output down: {}", fault.id()));
                }
                (OutputState::Down(_), OutputState::Live) => {
                    self.log.push("audio output restored");
                }
                _ => {}
            }
        }
        if let Some(notice) = now.notice.filter(|_| before.notice != now.notice) {
            self.log.push(format!("audio output: {}", notice.id()));
        }
    }
}

struct SoundArchive<'s> {
    store: &'s RomStore,
    start: usize,
    index: SdatIndex,
}

impl<'s> SoundArchive<'s> {
    fn open(store: &'s RomStore) -> Result<Self, ExtractError> {
        let path = store.index().profile().sdat_path;
        let archive = store.file_range_by_path(path).unwrap_or_default();
        let head = |len: usize| {
            let end = archive.end.min(archive.start.saturating_add(len));
            store.read(archive.start..end).unwrap_or_default()
        };
        let head_len = SdatIndex::head_len(&head(SDAT_HEADER_LEN)).map_err(ExtractError::Format)?;
        let index =
            SdatIndex::parse(&head(head_len), archive.len()).map_err(ExtractError::Format)?;
        Ok(Self {
            store,
            start: archive.start,
            index,
        })
    }

    fn sequence(&self, id: usize) -> Result<PreparedSequence, ExtractError> {
        extract_sequence(&self.index, id, |range| {
            self.store
                .read(self.start + range.start..self.start + range.end)
        })
    }
}

pub(super) fn playable_sequences(store: &RomStore) -> Vec<(usize, String)> {
    let Ok(SoundArchive { index: sounds, .. }) = SoundArchive::open(store) else {
        return Vec::new();
    };
    let symbols = sounds.sequence_symbols();
    sounds
        .sequences()
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let info = entry.as_ref()?;
            let file = sounds.file_range(info.file_id).ok()?;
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

#[cfg(test)]
mod tests {
    use playdqmj1_audio::{OutputFault, OutputNotice};

    use super::*;

    #[test]
    fn output_changes_are_logged_once_and_a_lost_output_drops_its_measures() {
        let mut session = Session::new(0);
        assert_eq!(session.audio_output(), OutputReport::default());
        let live = PlayerReport {
            output: OutputReport::without_measures(OutputState::Live),
            ..PlayerReport::default()
        };
        let mut rerouted = live;
        rerouted.output.notice = Some(OutputNotice::Rerouted);
        let mut down = live;
        down.output.state = OutputState::Down(OutputFault::DeviceUnavailable);
        for report in [live, live, rerouted, rerouted, down, down, live] {
            session.report_audio(report, Some(0));
            assert_eq!(session.audio_output(), report.output);
        }
        let lines: Vec<&str> = session.log.lines().collect();
        assert_eq!(
            lines,
            [
                "audio output: output_rerouted",
                "audio output down: device_unavailable",
                "audio output restored",
            ]
        );
    }
}
