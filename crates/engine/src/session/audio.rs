use core::ops::Range;

use playdqmj1_audio::{AudioCommand, OutputReport, OutputState, PlayerReport};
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
