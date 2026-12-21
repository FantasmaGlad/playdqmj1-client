use std::env;
use std::fs;
use std::process::ExitCode;
use std::time::Instant;

use playdqmj1_audio::{AudioMetrics, AudioQuality, DsSynth};
use playdqmj1_core::formats::audio::Sdat;
use playdqmj1_core::nds::digest::sha256;
use playdqmj1_engine::{
    BUILD_VERSION, DisplayMode, LoadedModel, ModelCatalog, QualityPreset, RomStore, VsyncMode,
};
use playdqmj1_gfx::{AdapterSummary, FilterMode, GpuContext};
use playdqmj1_ui::report::sha256_prefix;
use playdqmj1_ui::{AudioStats, DebugSnapshot};

const USAGE: &str = "usage: playdqmj1-native --rom <rom.nds> [--classic] | --probe-gpu";
const PROBE_SAMPLE_RATE: u32 = 48_000;
const PROBE_FRAMES: usize = 1_024;
const NO_ADAPTER: &str = "none";

fn probe_adapter() -> Option<AdapterSummary> {
    pollster::block_on(GpuContext::request(GpuContext::new_instance(), None))
        .ok()
        .map(|ctx| ctx.summary)
}

fn probe_audio(store: &RomStore, quality: AudioQuality) -> Result<AudioMetrics, String> {
    let mut synth = DsSynth::new(PROBE_SAMPLE_RATE);
    synth.set_quality(quality);
    let path = store.index().profile().sdat_path;
    let raw = store
        .file_by_path(path)
        .ok_or_else(|| format!("{path} missing"))?
        .map_err(|err| err.to_string())?;
    let sdat = Sdat::parse(raw).map_err(|err| err.to_string())?;
    for index in 0..sdat.sequences().len() {
        if synth.load_sdat_sequence(&sdat, index) {
            let mut pcm = vec![0.0f32; PROBE_FRAMES * 2];
            synth.render_interleaved(&mut pcm);
            if synth.metrics().active_channels > 0 {
                break;
            }
        }
    }
    Ok(synth.metrics())
}

struct Probe {
    store: RomStore,
    digest_prefix: String,
    model: LoadedModel,
    audio: AudioMetrics,
    cpu_ms: f32,
}

fn snapshot(probe: &Probe, classic: bool) -> DebugSnapshot {
    let adapter = probe_adapter();
    let (display, quality, filter) = if classic {
        (
            DisplayMode::ClassicDs,
            QualityPreset::Classic,
            FilterMode::NearestDs,
        )
    } else {
        (
            DisplayMode::Adaptive,
            QualityPreset::Ultra,
            FilterMode::LinearSmooth,
        )
    };
    let audio = &probe.audio;
    DebugSnapshot {
        version: BUILD_VERSION.to_owned(),
        target: "native",
        rom_region: format!("{:?}", probe.store.index().profile().region).to_ascii_lowercase(),
        rom_sha256_prefix: probe.digest_prefix.clone(),
        rom_files: u32::try_from(probe.store.entries().len()).unwrap_or(u32::MAX),
        instance_id: 0,
        frame_index: 0,
        gpu_backend: adapter
            .as_ref()
            .map_or_else(|| NO_ADAPTER.to_owned(), |a| a.backend.clone()),
        gpu_adapter: adapter.map_or_else(|| NO_ADAPTER.to_owned(), |a| a.name),
        fps: None,
        cpu_ms: probe.cpu_ms,
        cpu_scope: "rom_probe",
        gpu_ms: None,
        gpu_timing: "no_surface",
        draw_calls: None,
        triangles: None,
        ds_frames: 0,
        ds_frames_dropped: 0,
        surface_skipped: 0,
        surface_reconfigured: 0,
        gpu_memory: None,
        model_path: probe.model.label.clone(),
        model_triangles: (probe.model.mesh.indices.len() / 3) as u32,
        model_textures: probe.model.textures.images.iter().flatten().count() as u32,
        surface: None,
        display_mode: display.id(),
        quality_preset: quality.id(),
        vsync_mode: VsyncMode::Auto.id(),
        texture_filter: filter.as_str(),
        audio: AudioStats {
            sseq_id: audio.active_sseq_id,
            sbnk_id: audio.active_sbnk_id,
            active_channels: audio.active_channels,
            sample_rate: audio.sample_rate,
            output_underruns: None,
            interpolation: audio.quality.interpolation(),
            pan_law: audio.quality.pan_law(),
            modulation: audio.quality.modulation(),
        },
        camera_target: None,
        wasm_memory_bytes: None,
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--probe-gpu") {
        let adapter = probe_adapter();
        let (backend, name) = adapter.map_or((NO_ADAPTER.to_owned(), NO_ADAPTER.to_owned()), |a| {
            (a.backend, a.name)
        });
        println!("gpu_backend={backend}\ngpu_adapter={name}");
        return Ok(());
    }
    let rom_path = args
        .iter()
        .position(|a| a == "--rom")
        .and_then(|idx| args.get(idx + 1))
        .ok_or_else(|| USAGE.to_owned())?;
    let classic = args.iter().any(|a| a == "--classic");
    let bytes = fs::read(rom_path).map_err(|err| format!("read error: {err}"))?;
    let digest_prefix = sha256_prefix(&sha256(&bytes));
    let start = Instant::now();
    let store = RomStore::load(bytes).map_err(|err| format!("nds error: {err}"))?;
    let catalog = ModelCatalog::scan(&store);
    let model = catalog.load(&store, 0).map_err(|err| err.to_string())?;
    let quality = if classic {
        AudioQuality::Classic
    } else {
        AudioQuality::Ultra
    };
    let audio = probe_audio(&store, quality)?;
    let probe = Probe {
        store,
        digest_prefix,
        model,
        audio,
        cpu_ms: start.elapsed().as_secs_f32() * 1000.0,
    };
    println!("{}", snapshot(&probe, classic).to_json());
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}
