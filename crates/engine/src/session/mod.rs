mod audio;
mod music;
mod preferences;
mod rom;
mod snapshot;

pub use music::{SequenceJob, SequenceResult, SequenceStep, SequenceTicket};
pub use preferences::{MAX_PREFERENCES_BYTES, preference_pairs};
pub use rom::{RomProgress, RomStage, RomSummary};

use audio::RateWindow;
use music::Music;
use rom::{RomState, fault};

use core::fmt;

use playdqmj1_audio::{AudioCommand, AudioQuality, PlayerReport};
use playdqmj1_core::nds::NdsError;

use crate::clock::{DsClock, FrameSteps};
use crate::diagnostics::{
    Costs, EventLog, FramePeriods, FrameTimes, History, JsonObject, Metric, MissedRefreshes,
    Reading, Readings, WINDOW_MS, cause, measured_ms,
};
use crate::model_catalog::{LoadedModel, ModelEntry, SceneError};
use crate::renderer::FrameStats;
use crate::resolution::ResolutionReport;
use crate::rom_store::RomSizeError;
use crate::settings::{QualityPreset, SettingChange, Settings};
use crate::tool_scene::Orbit;

const NANOS_PER_MS: f64 = 1_000_000.0;
pub const PAUSE_MS: f32 = 1_000.0;
const SCAN_BYTES_PER_FRAME: usize = 24 << 20;

#[derive(Debug)]
pub enum SessionError {
    Size(RomSizeError),
    Rom(NdsError),
    NoRom,
    Scene(SceneError),
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Size(err) => write!(f, "{err}"),
            Self::Rom(err) => write!(f, "{}: {err}", fault(err)),
            Self::NoRom => f.write_str("no rom loaded"),
            Self::Scene(err) => write!(f, "{err}"),
        }
    }
}

impl core::error::Error for SessionError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSummary {
    pub label: String,
    pub triangles: u32,
    pub textures: u32,
}

impl ModelSummary {
    fn of(model: &LoadedModel) -> Self {
        Self {
            label: model.label.clone(),
            triangles: u32::try_from(model.mesh.indices.len() / 3).unwrap_or(u32::MAX),
            textures: u32::try_from(model.textures.images.iter().flatten().count())
                .unwrap_or(u32::MAX),
        }
    }

    pub fn to_json(&self) -> String {
        JsonObject::new()
            .string("model", &self.label)
            .number("triangles", self.triangles)
            .number("textures", self.textures)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderedFrame {
    pub stats: FrameStats,
    pub gpu_ms: Reading,
    pub acquire_ms: Reading,
}

impl Default for RenderedFrame {
    fn default() -> Self {
        Self {
            stats: FrameStats::default(),
            gpu_ms: Err(cause::NO_FRAME),
            acquire_ms: Err(cause::NO_FRAME),
        }
    }
}

#[derive(Debug)]
pub struct Session {
    pub instance_id: u8,
    rom: RomState,
    model: Option<LoadedModel>,
    model_summary: Option<ModelSummary>,
    model_index: Option<usize>,
    music: Music,
    settings: Settings,
    pub clock: DsClock,
    pub orbit: Orbit,
    audio_outbox: Vec<AudioCommand>,
    audio_report: Option<PlayerReport>,
    audio_rates: RateWindow,
    pub log: EventLog,
    pub frame_times: FrameTimes,
    pub costs: Costs,
    pub resolution: ResolutionReport,
    pub periods: FramePeriods,
    pub history: History,
    pub readings: Readings,
    pub pauses: u32,
    refreshes: MissedRefreshes,
    steps: FrameSteps,
    pub frame_index: u64,
    elapsed_ms: f32,
    pub cpu_ms: Reading,
    pub present_wait_ms: Reading,
    rendered: RenderedFrame,
    last_frame: RenderedFrame,
    pub audio_underruns: Option<u32>,
}

impl Session {
    pub fn new(instance_id: u8) -> Self {
        Self {
            instance_id,
            rom: RomState::default(),
            model: None,
            model_summary: None,
            model_index: None,
            music: Music::default(),
            settings: Settings::default(),
            clock: DsClock::default(),
            orbit: Orbit::default(),
            audio_outbox: vec![
                AudioCommand::SetQuality(audio_quality(Settings::default().quality)),
                AudioCommand::SetMasterVolume(Settings::default().volume),
            ],
            audio_report: None,
            audio_rates: RateWindow::default(),
            log: EventLog::default(),
            frame_times: FrameTimes::default(),
            costs: Costs::default(),
            resolution: ResolutionReport::default(),
            periods: FramePeriods::default(),
            history: History::default(),
            readings: Readings::default(),
            pauses: 0,
            refreshes: MissedRefreshes::default(),
            steps: FrameSteps::default(),
            frame_index: 0,
            elapsed_ms: 0.0,
            cpu_ms: Err(cause::NO_FRAME),
            present_wait_ms: Err(cause::NO_FRAME),
            rendered: RenderedFrame::default(),
            last_frame: RenderedFrame::default(),
            audio_underruns: None,
        }
    }

    pub fn progress_loading(&mut self, byte_budget: usize) -> bool {
        let (Some(store), Some(scan)) = (self.rom.store.as_ref(), self.rom.scan.as_mut()) else {
            return self.rom.store.is_some();
        };
        if !scan.step(store, byte_budget) {
            return false;
        }
        let files = store.entries().len();
        if let Some(scan) = self.rom.scan.take() {
            self.rom.catalog = scan.finish();
            for (refusal, count) in self.rom.catalog.refusals() {
                self.log
                    .push(format!("{count} entries of the ROM left out: {refusal}"));
            }
        }
        if self.rom.catalog.models().is_empty() {
            if files > 0 {
                self.log
                    .push(format!("no model to show in this ROM, files read: {files}"));
            }
        } else if let Err(err) = self.select_model(0) {
            self.log.push(err.to_string());
        }
        true
    }

    pub fn finish_loading(&mut self) -> bool {
        self.progress_loading(usize::MAX)
    }

    pub fn models(&self) -> &[ModelEntry] {
        self.rom.catalog.models()
    }

    pub fn select_model(&mut self, index: usize) -> Result<ModelSummary, SessionError> {
        let store = self.rom.store.as_ref().ok_or(SessionError::NoRom)?;
        let loaded = self
            .rom
            .catalog
            .load(store, index)
            .map_err(SessionError::Scene)?;
        self.orbit.frame(&loaded);
        let summary = ModelSummary::of(&loaded);
        self.model = Some(loaded);
        self.model_summary = Some(summary.clone());
        self.model_index = Some(index);
        Ok(summary)
    }

    pub const fn model(&self) -> Option<&LoadedModel> {
        self.model.as_ref()
    }

    pub const fn model_summary(&self) -> Option<&ModelSummary> {
        self.model_summary.as_ref()
    }

    pub const fn model_index(&self) -> Option<usize> {
        self.model_index
    }

    pub const fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn apply(&mut self, change: SettingChange) {
        self.settings.apply(change);
        match change {
            SettingChange::Quality(preset) => self
                .audio_outbox
                .push(AudioCommand::SetQuality(audio_quality(preset))),
            SettingChange::Volume(volume) => {
                self.audio_outbox
                    .push(AudioCommand::SetMasterVolume(volume));
            }
            SettingChange::Display(_)
            | SettingChange::Format(_)
            | SettingChange::Resolution(_)
            | SettingChange::Vsync(_)
            | SettingChange::Limit(_) => {}
        }
    }

    pub fn advance(&mut self, dt_ms: f32, cpu_ms: f32) -> FrameSteps {
        let first = self.frame_index == 0;
        self.frame_index = self.frame_index.saturating_add(1);
        if !first {
            self.cpu_ms = measured_ms(cpu_ms);
        }
        self.last_frame = self.rendered;
        self.progress_loading(SCAN_BYTES_PER_FRAME);
        self.elapsed_ms = bounded_ms(dt_ms);
        let elapsed_ns = (f64::from(self.elapsed_ms) * NANOS_PER_MS) as u64;
        if !first {
            self.history.advance(elapsed_ns);
        }
        if self.elapsed_ms >= PAUSE_MS {
            self.pauses = self.pauses.saturating_add(u32::from(!first));
            self.frame_times.pause(self.elapsed_ms);
            self.refreshes = MissedRefreshes::default();
            self.steps = self.clock.advance(0);
            return self.steps;
        }
        let dropped = self.clock.dropped;
        self.steps = self.clock.advance(elapsed_ns);
        self.orbit.step(self.steps.steps);
        if !first {
            self.record_history(measured_ms(dt_ms), self.clock.dropped - dropped);
        }
        self.steps
    }

    fn record_history(&mut self, period: Reading, dropped: u64) {
        let is_presented = self.last_frame.stats.overlay_triangles.is_some();
        self.frame_times.present(self.elapsed_ms, is_presented);
        match period {
            Ok(ms) => self.frame_times.push(ms),
            Err(cause) => self.frame_times.miss(cause),
        }
        let readings = self.readings;
        let missed = match (period, readings.refresh_hz) {
            (Ok(ms), Ok(hz)) => self.refreshes.follow(ms, hz),
            _ => 0,
        };
        let history = &mut self.history;
        history.record(Metric::FramePeriod, period);
        history.record(Metric::Cpu, self.cpu_ms);
        history.record(Metric::Gpu, readings.gpu_ms);
        history.record(Metric::AudioLoad, readings.audio_load_percent);
        history.record(Metric::AudioRate, readings.audio_rate_kbit_s);
        history.record(Metric::ModuleMemory, readings.module_memory_mib);
        history.record(Metric::GpuMemory, readings.gpu_memory_mib);
        history.count(Metric::DroppedFrames, dropped);
        history.count(Metric::MissedRefreshes, missed);
    }

    pub const fn elapsed_ms(&self) -> f32 {
        self.elapsed_ms
    }

    pub fn alpha(&self) -> f32 {
        if self.settings.limit == crate::cadence::FrameLimit::DsNative {
            return 1.0;
        }
        self.steps.alpha
    }

    pub const fn frame_presented(&self) -> bool {
        self.rendered.stats.overlay_triangles.is_some()
    }

    pub fn record_frame(&mut self, frame: RenderedFrame) {
        self.readings.gpu_ms = frame.gpu_ms.and_then(measured_ms);
        self.rendered = RenderedFrame {
            acquire_ms: frame.acquire_ms.and_then(measured_ms),
            ..frame
        };
    }

    pub(crate) fn audio_metrics(&self) -> Option<playdqmj1_audio::AudioMetrics> {
        self.audio_report.and_then(|report| report.metrics)
    }
}

const fn bounded_ms(ms: f32) -> f32 {
    if ms.is_nan() {
        0.0
    } else {
        ms.clamp(0.0, WINDOW_MS)
    }
}

const fn audio_quality(preset: QualityPreset) -> AudioQuality {
    match preset {
        QualityPreset::Classic => AudioQuality::Classic,
        QualityPreset::High => AudioQuality::High,
        QualityPreset::Ultra => AudioQuality::Ultra,
    }
}
