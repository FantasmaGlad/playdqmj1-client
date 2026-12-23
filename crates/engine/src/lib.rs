pub mod auto_resolution;
pub mod cadence;
pub mod clock;
pub mod comparison;
pub mod contract;
pub mod device;
pub mod diagnostics;
pub mod display;
pub mod format;
pub mod input;
pub mod layout;
pub mod model_catalog;
pub mod output;
mod patience;
pub mod recovery;
pub mod redraws;
pub mod renderer;
pub mod resolution;
pub mod rom_store;
pub mod scene;
pub mod screen_rate;
pub mod session;
pub mod settings;
pub mod stable_rate;
pub mod stopwatch;
pub mod tool_scene;
pub mod windows;

pub use auto_resolution::{AutoResolution, FrameLoad, target_ms};
pub use cadence::{Cadence, FrameLimit, FrameRate};
pub use clock::{DsClock, FrameSteps};
pub use comparison::{Comparison, SAMPLES_PER_VALUE};
pub use diagnostics::PlatformReport;
pub use display::{Display, DisplayConfig, DisplayError, DisplayState, FIFO_ONLY, Pace};
pub use format::{PictureFormat, Ratio};
pub use input::{Key, KeyPress};
pub use layout::{ScreenLayout, ViewportRect, Window, screen_layout};
pub use model_catalog::{
    AssetLocation, CatalogRefusal, CatalogScan, LoadedModel, MAX_CATALOG_ENTRIES, ModelCatalog,
    ModelEntry, SceneError,
};
pub use output::{
    DrawnPicture, OutputLimits, OutputMode, effective_quality, output_mode, samples_of,
};
pub use recovery::Recovery;
pub use redraws::Redraws;
pub use renderer::{Asked, FrameStats, Refusal, Renderer, WindowFrame, timing_id};
pub use resolution::{Refusals, Resolution, ResolutionReport, Scale};
pub use rom_store::{RomSource, RomStore};
pub use scene::{Cameras, Fog, Instance, Light, Overlays, Scene, SceneParams};
pub use screen_rate::{ScreenRate, longest_work_ms};
pub use session::{
    ModelSummary, RenderedFrame, RomProgress, RomStage, RomSummary, SequenceJob, SequenceResult,
    SequenceStep, SequenceTicket, Session, SessionError,
};
pub use settings::{
    DisplayMode, QualityPreset, SettingChange, SettingKind, Settings, ValueId, VsyncMode,
};
pub use stable_rate::StableRate;
pub use stopwatch::Stopwatch;
pub use tool_scene::{Orbit, ToolScene};
pub use windows::{SurfaceSource, WindowState};

pub use playdqmj1_audio::MasterVolume;

pub const BUILD_VERSION: &str = env!("PLAYDQMJ1_BUILD_VERSION");
