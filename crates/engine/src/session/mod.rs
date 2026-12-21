mod audio;
mod snapshot;

pub use snapshot::PlatformReport;

use audio::{RateWindow, playable_sequences};

use core::fmt;

use playdqmj1_audio::{AudioCommand, AudioQuality, PlayerReport};
use playdqmj1_core::nds::NdsError;
use playdqmj1_core::nds::region::Region;
use playdqmj1_gfx::FilterMode;

use crate::clock::{DsClock, FrameSteps};
use crate::diagnostics::{
    CostTable, EventLog, FrameTimes, History, JsonObject, Metric, Reading, Readings, RomStats,
    cause, sha256_prefix, sha256_prefix_from_hex,
};
use crate::model_catalog::{CatalogScan, LoadedModel, ModelCatalog, ModelEntry, SceneError};
use crate::renderer::FrameStats;
use crate::rom_store::{RomSource, RomStore};
use crate::settings::{QualityPreset, SettingChange, Settings};
use crate::tool_scene::Orbit;

const NANOS_PER_MS: f64 = 1_000_000.0;
pub const PAUSE_MS: f32 = 1_000.0;
const DIGEST_PENDING: &str = "pending";
const SCAN_BYTES_PER_FRAME: usize = 4 << 20;

#[derive(Debug)]
pub enum SessionError {
    Rom(NdsError),
    NoRom,
    Scene(SceneError),
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rom(err) => write!(f, "rom rejected: {err}"),
            Self::NoRom => f.write_str("no rom loaded"),
            Self::Scene(err) => write!(f, "{err}"),
        }
    }
}

impl core::error::Error for SessionError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RomSummary {
    pub region: &'static str,
    pub game_code: String,
    pub files: usize,
    pub sequences: usize,
}

impl RomSummary {
    pub fn to_json(&self) -> String {
        JsonObject::new()
            .string("region", self.region)
            .string("game_code", &self.game_code)
            .number("files", self.files)
            .number("sequences", self.sequences)
            .finish()
    }
}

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

#[derive(Debug, Default)]
struct RomState {
    store: Option<RomStore>,
    catalog: ModelCatalog,
    scan: Option<CatalogScan>,
    generation: u32,
    region: &'static str,
    game_code: String,
    sha256_prefix: String,
    sequences: Vec<(usize, String)>,
    play_pending: bool,
}

#[derive(Debug)]
pub struct Session {
    pub instance_id: u8,
    rom: RomState,
    model: Option<LoadedModel>,
    model_summary: Option<ModelSummary>,
    model_index: Option<usize>,
    sequence_index: Option<usize>,
    settings: Settings,
    pub clock: DsClock,
    pub orbit: Orbit,
    audio_outbox: Vec<AudioCommand>,
    audio_report: Option<PlayerReport>,
    audio_rates: RateWindow,
    pub log: EventLog,
    pub frame_times: FrameTimes,
    pub costs: CostTable,
    pub history: History,
    pub readings: Readings,
    pub pauses: u32,
    scene_revision: u32,
    steps: FrameSteps,
    pub frame_index: u64,
    pub last_cpu_ms: f32,
    rendered: FrameStats,
    last_frame: FrameStats,
    pub audio_underruns: Option<u32>,
}

impl Session {
    pub fn new(instance_id: u8) -> Self {
        Self {
            instance_id,
            rom: RomState {
                region: "unloaded",
                ..RomState::default()
            },
            model: None,
            model_summary: None,
            model_index: None,
            sequence_index: None,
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
            costs: CostTable::default(),
            history: History::default(),
            readings: Readings::default(),
            pauses: 0,
            scene_revision: 0,
            steps: FrameSteps::default(),
            frame_index: 0,
            last_cpu_ms: 0.0,
            rendered: FrameStats::default(),
            last_frame: FrameStats::default(),
            audio_underruns: None,
        }
    }

    pub fn load_rom(&mut self, source: Box<dyn RomSource>) -> Result<RomSummary, SessionError> {
        let store = RomStore::open(source).map_err(SessionError::Rom)?;
        self.rom.region = region_id(store.index().profile().region);
        store
            .index()
            .header()
            .game_code_str()
            .clone_into(&mut self.rom.game_code);
        self.rom.generation = self.rom.generation.wrapping_add(1);
        self.rom.sha256_prefix = String::from(DIGEST_PENDING);
        self.rom.catalog = ModelCatalog::default();
        self.rom.scan = Some(CatalogScan::default());
        self.rom.sequences = playable_sequences(&store);
        self.rom.play_pending = !self.rom.sequences.is_empty();
        let files = store.entries().len();
        self.rom.store = Some(store);
        self.sequence_index = None;
        self.select_sequence(0);
        self.model = None;
        self.model_summary = None;
        self.model_index = None;
        self.scene_revision = self.scene_revision.wrapping_add(1);
        Ok(RomSummary {
            region: self.rom.region,
            game_code: self.rom.game_code.clone(),
            files,
            sequences: self.rom.sequences.len(),
        })
    }

    pub fn progress_loading(&mut self, byte_budget: usize) -> bool {
        let (Some(store), Some(scan)) = (self.rom.store.as_ref(), self.rom.scan.as_mut()) else {
            return self.rom.store.is_some();
        };
        if !scan.step(store, byte_budget) {
            return false;
        }
        if let Some(scan) = self.rom.scan.take() {
            self.rom.catalog = scan.finish();
        }
        if !self.rom.catalog.models().is_empty()
            && let Err(err) = self.select_model(0)
        {
            self.log.push(err.to_string());
        }
        true
    }

    pub fn finish_loading(&mut self) -> bool {
        self.progress_loading(usize::MAX)
    }

    pub const fn is_rom_ready(&self) -> bool {
        self.rom.store.is_some() && self.rom.scan.is_none()
    }

    pub const fn rom_generation(&self) -> u32 {
        self.rom.generation
    }

    pub fn set_rom_sha256_hex(&mut self, generation: u32, hex: &str) -> bool {
        if generation != self.rom.generation {
            return false;
        }
        let Some(prefix) = sha256_prefix_from_hex(hex) else {
            return false;
        };
        self.rom.sha256_prefix = prefix;
        true
    }

    pub fn set_rom_digest(&mut self, digest: &[u8; 32]) {
        self.rom.sha256_prefix = sha256_prefix(digest);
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
        self.scene_revision = self.scene_revision.wrapping_add(1);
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
        let filter = self.filter();
        self.settings.apply(change);
        match change {
            SettingChange::Quality(preset) => self
                .audio_outbox
                .push(AudioCommand::SetQuality(audio_quality(preset))),
            SettingChange::Volume(volume) => {
                self.audio_outbox
                    .push(AudioCommand::SetMasterVolume(volume));
            }
            SettingChange::Display(_) | SettingChange::Vsync(_) => {}
        }
        if self.filter() != filter {
            self.scene_revision = self.scene_revision.wrapping_add(1);
        }
    }

    pub const fn scene_revision(&self) -> u32 {
        self.scene_revision
    }

    pub const fn filter(&self) -> FilterMode {
        if self.settings.ds_native() {
            FilterMode::NearestDs
        } else {
            FilterMode::LinearSmooth
        }
    }

    pub fn advance(&mut self, dt_ms: f32, cpu_ms: f32) -> FrameSteps {
        let first = self.frame_index == 0;
        self.frame_index = self.frame_index.saturating_add(1);
        self.last_cpu_ms = cpu_ms;
        self.last_frame = self.rendered;
        self.progress_loading(SCAN_BYTES_PER_FRAME);
        let elapsed_ns = (f64::from(dt_ms.max(0.0)) * NANOS_PER_MS) as u64;
        if !first {
            self.history.advance(elapsed_ns);
        }
        if dt_ms >= PAUSE_MS {
            self.pauses = self.pauses.saturating_add(u32::from(!first));
            self.frame_times.pause(dt_ms);
            self.steps = self.clock.advance(0);
            return self.steps;
        }
        let dropped = self.clock.dropped;
        self.steps = self.clock.advance(elapsed_ns);
        self.orbit.step(self.steps.steps);
        if !first {
            self.record_history(dt_ms, self.clock.dropped - dropped);
        }
        self.steps
    }

    fn record_history(&mut self, dt_ms: f32, dropped: u64) {
        self.frame_times.push(dt_ms);
        let readings = self.readings;
        let history = &mut self.history;
        history.record(Metric::FramePeriod, Ok(dt_ms));
        history.record(Metric::Cpu, Ok(self.last_cpu_ms));
        history.record(Metric::Gpu, readings.gpu_ms);
        history.record(Metric::AudioLoad, readings.audio_load_percent);
        history.record(Metric::AudioRate, readings.audio_rate_kbit_s);
        history.record(Metric::ModuleMemory, readings.module_memory_mib);
        history.record(Metric::GpuMemory, readings.gpu_memory_mib);
        history.count(Metric::DroppedFrames, dropped);
    }

    pub const fn alpha(&self) -> f32 {
        self.steps.alpha
    }

    pub const fn record_frame(&mut self, stats: FrameStats, gpu_ms: Reading) {
        self.rendered = stats;
        self.readings.gpu_ms = gpu_ms;
    }

    pub const fn is_loading(&self) -> bool {
        self.rom.scan.is_some()
    }

    pub(crate) fn rom_stats(&self) -> Option<RomStats> {
        let files = self.rom.store.as_ref()?.entries().len();
        let indexed = self.rom.scan.as_ref().map_or(files, CatalogScan::scanned);
        Some(RomStats {
            sha256_prefix: self.rom.sha256_prefix.clone(),
            files: u32::try_from(files).unwrap_or(u32::MAX),
            indexed_files: u32::try_from(indexed).unwrap_or(u32::MAX),
            rejected_blobs: if self.is_loading() {
                Err(cause::PENDING)
            } else {
                Ok(self.rom.catalog.rejected_blobs)
            },
        })
    }

    pub(crate) fn audio_metrics(&self) -> Option<playdqmj1_audio::AudioMetrics> {
        self.audio_report.and_then(|report| report.metrics)
    }
}

const fn region_id(region: Region) -> &'static str {
    match region {
        Region::Eur => "eur",
        Region::Usa => "usa",
        Region::Jpn => "jpn",
    }
}

const fn audio_quality(preset: QualityPreset) -> AudioQuality {
    match preset {
        QualityPreset::Classic => AudioQuality::Classic,
        QualityPreset::High => AudioQuality::High,
        QualityPreset::Ultra => AudioQuality::Ultra,
    }
}
