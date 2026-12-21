mod snapshot;

pub use snapshot::PlatformReport;

use core::fmt;

use playdqmj1_audio::{AudioCommand, AudioQuality, PlayerReport};
use playdqmj1_core::formats::audio::Sdat;
use playdqmj1_core::nds::NdsError;
use playdqmj1_core::nds::region::Region;
use playdqmj1_gfx::FilterMode;

use crate::clock::{DsClock, FrameSteps};
use crate::diagnostics::{
    CostTable, EventLog, FrameTimeRing, JsonObject, sha256_prefix, sha256_prefix_from_hex,
};
use crate::model_catalog::{CatalogScan, LoadedModel, ModelCatalog, ModelEntry, SceneError};
use crate::renderer::FrameStats;
use crate::rom_store::{RomSource, RomStore};
use crate::settings::{QualityPreset, SettingChange, Settings};
use crate::tool_scene::Orbit;

const MIN_SEQUENCE_BYTES: usize = 64;
const NANOS_PER_MS: f64 = 1_000_000.0;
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
    pub log: EventLog,
    pub ring: FrameTimeRing,
    pub costs: CostTable,
    scene_revision: u32,
    steps: FrameSteps,
    pub frame_index: u64,
    pub last_cpu_ms: f32,
    pub last_frame: FrameStats,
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
            audio_outbox: vec![AudioCommand::SetQuality(audio_quality(
                Settings::default().quality,
            ))],
            audio_report: None,
            log: EventLog::default(),
            ring: FrameTimeRing::new(),
            costs: CostTable::default(),
            scene_revision: 0,
            steps: FrameSteps::default(),
            frame_index: 0,
            last_cpu_ms: 0.0,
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
        let (sequences, sdat) = playable_sequences(&store);
        self.rom.sequences = sequences;
        let files = store.entries().len();
        self.rom.store = Some(store);
        if let Some(sdat) = sdat {
            self.audio_outbox.push(AudioCommand::LoadSdat(sdat));
        }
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

    pub const fn model_index(&self) -> Option<usize> {
        self.model_index
    }

    pub const fn sequence_index(&self) -> Option<usize> {
        self.sequence_index
    }

    pub fn drain_audio_commands(&mut self) -> Vec<AudioCommand> {
        core::mem::take(&mut self.audio_outbox)
    }

    pub fn next_audio_command(&mut self) -> Option<AudioCommand> {
        (!self.audio_outbox.is_empty()).then(|| self.audio_outbox.remove(0))
    }

    pub const fn report_audio(&mut self, report: PlayerReport, underruns: Option<u32>) {
        self.audio_report = Some(report);
        self.audio_underruns = underruns;
    }

    pub const fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn apply(&mut self, change: SettingChange) {
        let filter = self.filter();
        self.settings.apply(change);
        if let SettingChange::Quality(preset) = change {
            self.audio_outbox
                .push(AudioCommand::SetQuality(audio_quality(preset)));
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
        self.frame_index = self.frame_index.saturating_add(1);
        self.last_cpu_ms = cpu_ms;
        self.ring.push(dt_ms);
        self.progress_loading(SCAN_BYTES_PER_FRAME);
        let elapsed_ns = (f64::from(dt_ms.max(0.0)) * NANOS_PER_MS) as u64;
        self.steps = self.clock.advance(elapsed_ns);
        self.orbit.step(self.steps.steps);
        self.steps
    }

    pub const fn alpha(&self) -> f32 {
        self.steps.alpha
    }

    pub fn record_frame(&mut self, stats: FrameStats, gpu_ms: Option<f32>) {
        self.last_frame = stats;
        self.costs.record(&self.settings, self.last_cpu_ms, gpu_ms);
    }

    pub(crate) fn rom_state(&self) -> (&str, &str, usize, usize) {
        let files = self.rom.store.as_ref().map_or(0, |s| s.entries().len());
        let indexed = self.rom.scan.as_ref().map_or(files, CatalogScan::scanned);
        (self.rom.region, &self.rom.sha256_prefix, files, indexed)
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

fn playable_sequences(store: &RomStore) -> (Vec<(usize, String)>, Option<Vec<u8>>) {
    let path = store.index().profile().sdat_path;
    let Some(Ok(raw)) = store.file_by_path(path) else {
        return (Vec::new(), None);
    };
    let Ok(sdat) = Sdat::parse(&raw) else {
        return (Vec::new(), None);
    };
    let symbols = sdat.sequence_symbols();
    let sequences = sdat
        .sequences()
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
        .collect();
    (sequences, Some(raw.into_owned()))
}
