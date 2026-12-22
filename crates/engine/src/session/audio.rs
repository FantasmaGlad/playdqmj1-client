use std::sync::Arc;

use playdqmj1_audio::{
    AudioCommand, AudioRates, ExtractError, MeasureGap, OutputReport, OutputState, PlayerReport,
    PreparedSequence, extract_sequence,
};
use playdqmj1_core::formats::audio::{SDAT_HEADER_LEN, SdatIndex};

use super::Session;
use crate::diagnostics::{Measure, cause, kilobits, measured_percent};
use crate::rom_store::RomStore;

const MIN_SEQUENCE_BYTES: usize = 64;
const RATE_WINDOWS_PER_SECOND: u64 = 4;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct RateWindow {
    base: Option<PlayerReport>,
    rates: Option<AudioRates>,
}

impl RateWindow {
    fn follow(&mut self, report: &PlayerReport) {
        let frames = |report: &PlayerReport| report.metrics.map(|m| m.frames_rendered);
        let elapsed = self.base.as_ref().and_then(frames).and_then(|then| {
            let now = frames(report)?;
            now.checked_sub(then)
        });
        let Some(elapsed) = elapsed else {
            *self = Self {
                base: report.metrics.is_some().then_some(*report),
                rates: None,
            };
            return;
        };
        let rate = report.metrics.map_or(0, |m| u64::from(m.sample_rate));
        if elapsed * RATE_WINDOWS_PER_SECOND >= rate {
            self.rates = self.base.and_then(|base| report.rates_since(&base));
            self.base = Some(*report);
        }
    }
}

impl Session {
    pub fn sequences(&self) -> &[(usize, String)] {
        &self.rom.sequences
    }

    pub fn select_sequence(&mut self, index: usize) -> bool {
        if index >= self.rom.sequences.len() {
            return false;
        }
        self.sequence_index = Some(index);
        self.rom.play_pending = true;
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

    fn take_play(&mut self) -> Option<AudioCommand> {
        if !core::mem::take(&mut self.rom.play_pending) {
            return None;
        }
        let &(id, _) = self.rom.sequences.get(self.sequence_index?)?;
        let store = self.rom.store.as_ref()?;
        match SoundArchive::open(store).and_then(|archive| archive.sequence(id)) {
            Ok(sequence) => {
                let play = AudioCommand::Play(Arc::new(sequence));
                self.audio_outbox.push(play);
                Some(AudioCommand::StopAll)
            }
            Err(err) => {
                self.log.push(format!("sequence {id} rejected: {err}"));
                None
            }
        }
    }

    pub fn report_audio(&mut self, report: PlayerReport, underruns: Option<u32>) {
        self.log_output_change(self.audio_output(), report.output);
        self.audio_rates.follow(&report);
        self.audio_report = Some(report);
        self.audio_underruns = underruns;
        self.readings.audio_load_percent = report
            .output
            .load
            .map_err(MeasureGap::id)
            .and_then(|load| measured_percent(load.mean_ppm));
        self.readings.audio_rate_kbit_s = self
            .audio_rates()
            .map(|rates| kilobits(rates.source_bits_per_second));
    }

    pub fn audio_rates(&self) -> Measure<AudioRates> {
        match self.audio_rates.rates {
            Some(rates) => Ok(rates),
            None if self.audio_metrics().is_some() => Err(MeasureGap::FirstWindow.id()),
            None => Err(self.audio_gap()),
        }
    }

    pub fn audio_gap(&self) -> &'static str {
        match self.audio_report.map(|report| report.output.state) {
            Some(OutputState::Closed) => MeasureGap::OutputClosed.id(),
            Some(OutputState::Down(fault)) => fault.id(),
            Some(OutputState::Live) | None => cause::NO_AUDIO_REPORT,
        }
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

pub(super) fn playable_sequences(store: &RomStore) -> Result<Vec<(usize, String)>, ExtractError> {
    let SoundArchive { index: sounds, .. } = SoundArchive::open(store)?;
    let symbols = sounds.sequence_symbols();
    let playable = sounds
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
        .collect();
    Ok(playable)
}

#[cfg(test)]
mod tests {
    use playdqmj1_audio::{AudioPlayer, OutputFault, OutputNotice, SynthesisLoad};

    use super::*;

    fn played(frames_rendered: u64, source_bits: u64) -> PlayerReport {
        let player = AudioPlayer::new(48_000);
        let mut report = player.report();
        report.output = OutputReport {
            load: Ok(SynthesisLoad {
                mean_ppm: 5_000,
                max_ppm: 9_000,
            }),
            ..OutputReport::without_measures(OutputState::Live)
        };
        if let Some(metrics) = report.metrics.as_mut() {
            metrics.frames_rendered = frames_rendered;
            metrics.source_bits = source_bits;
        }
        report
    }

    #[test]
    fn rates_cover_a_quarter_of_a_second_and_name_why_they_are_missing() {
        let mut session = Session::new(0);
        assert_eq!(session.audio_rates(), Err("no_audio_report"));
        session.report_audio(played(1_000, 0), None);
        session.report_audio(played(12_999, 90_000), None);
        assert_eq!(session.audio_rates(), Err("first_window_incomplete"));
        session.report_audio(played(13_000, 100_000), None);
        let expected = AudioRates {
            output_bits_per_second: 3_072_000,
            source_bits_per_second: 400_000,
        };
        assert_eq!(session.audio_rates(), Ok(expected));
        assert_eq!(session.readings.audio_rate_kbit_s, Ok(400.0));
        assert_eq!(session.readings.audio_load_percent, Ok(0.5));
        let mut idle = played(14_000, 100_000);
        idle.output.load = Ok(SynthesisLoad {
            mean_ppm: 0,
            max_ppm: 0,
        });
        session.report_audio(idle, None);
        assert_eq!(session.audio_rates(), Ok(expected));
        let load = session.readings.audio_load_percent;
        assert_eq!(load, Err("below_clock_resolution"));
        session.report_audio(played(500, 0), None);
        assert_eq!(session.audio_rates(), Err("first_window_incomplete"));
        let down = PlayerReport {
            output: OutputReport::without_measures(OutputState::Down(OutputFault::NoDevice)),
            ..PlayerReport::default()
        };
        session.report_audio(down, None);
        assert_eq!(session.audio_rates(), Err("no_default_device"));
        assert_eq!(session.readings.audio_load_percent, Err("output_closed"));
    }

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
