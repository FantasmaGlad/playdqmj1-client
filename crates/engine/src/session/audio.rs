use core::ops::Range;

use playdqmj1_audio::{AudioCommand, PlayerReport};
use playdqmj1_core::formats::audio::Sdat;

use super::Session;
use crate::rom_store::RomStore;

const MIN_SEQUENCE_BYTES: usize = 64;

impl Session {
    pub fn sequences(&self) -> &[(usize, String)] {
        &self.rom.sequences
    }

    pub fn select_sequence(&mut self, index: usize) -> bool {
        let Some(&(id, _)) = self.rom.sequences.get(index) else {
            return false;
        };
        self.audio_outbox.push(AudioCommand::Play(id));
        self.sequence_index = Some(index);
        true
    }

    pub const fn sequence_index(&self) -> Option<usize> {
        self.sequence_index
    }

    pub fn drain_audio_commands(&mut self) -> Vec<AudioCommand> {
        let mut commands: Vec<AudioCommand> = self.take_sdat().into_iter().collect();
        commands.append(&mut self.audio_outbox);
        commands
    }

    pub fn next_audio_command(&mut self) -> Option<AudioCommand> {
        self.take_sdat()
            .or_else(|| (!self.audio_outbox.is_empty()).then(|| self.audio_outbox.remove(0)))
    }

    pub fn take_sdat_range(&mut self) -> Option<Range<usize>> {
        if !core::mem::take(&mut self.rom.sdat_pending) {
            return None;
        }
        let store = self.rom.store.as_ref()?;
        store.file_range_by_path(store.index().profile().sdat_path)
    }

    fn take_sdat(&mut self) -> Option<AudioCommand> {
        let range = self.take_sdat_range()?;
        let raw = self.rom.store.as_ref()?.read(range)?;
        Some(AudioCommand::LoadSdat(raw.into_owned()))
    }

    pub const fn report_audio(&mut self, report: PlayerReport, underruns: Option<u32>) {
        self.audio_report = Some(report);
        self.audio_underruns = underruns;
    }
}

pub(super) fn playable_sequences(store: &RomStore) -> Vec<(usize, String)> {
    let path = store.index().profile().sdat_path;
    let Some(Ok(raw)) = store.file_by_path(path) else {
        return Vec::new();
    };
    let Ok(sdat) = Sdat::parse(&raw) else {
        return Vec::new();
    };
    let symbols = sdat.sequence_symbols();
    sdat.sequences()
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let info = entry.as_ref()?;
            let file = sdat.file_data(info.file_id).ok()?;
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
