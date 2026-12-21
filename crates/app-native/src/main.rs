use std::env;
use std::fs;
use std::process::ExitCode;
use std::time::Instant;

use playdqmj1_audio::{AudioMetrics, DsSynth};
use playdqmj1_core::formats::audio::Sdat;
use playdqmj1_core::formats::g3d::nsbca::Nsbca;
use playdqmj1_core::formats::g3d::nsbmd::Nsbmd;
use playdqmj1_core::nds::Rom;
use playdqmj1_core::proto::sha256::sha256;
use playdqmj1_render::{
    AnimClock, Camera, FramePacing, decode_model_mesh, decode_texture, probe_adapter,
};
use playdqmj1_ui::{
    BUILD_VERSION, DebugOverlay, DebugSnapshot, DisplayMode, F3Shortcut, QualityPreset, VsyncMode,
    report::sha256_prefix,
};

struct ModelProbe {
    name: String,
    triangles: u32,
    textures: u32,
    vram_bytes: usize,
}

fn probe_first_model(rom: &Rom<'_>) -> Result<ModelProbe, String> {
    let mut probe = ModelProbe {
        name: String::new(),
        triangles: 0,
        textures: 0,
        vram_bytes: 0,
    };
    for entry in rom.nitrofs().entries() {
        let payload = rom
            .nitrofs()
            .file_by_id(usize::from(entry.file_id))
            .map_err(|err| format!("fat error: {err}"))?;
        if payload.starts_with(b"BMD0")
            && let Ok(bmd) = Nsbmd::parse(payload)
            && let Some(first) = bmd.models().first()
        {
            let mesh = decode_model_mesh(first);
            if !mesh.indices.is_empty() {
                probe.name.clone_from(&entry.path);
                probe.triangles = (mesh.indices.len() / 3) as u32;
                if let Some(tex0) = bmd.textures() {
                    let pal = tex0.palettes().first();
                    for tex in tex0.textures() {
                        if let Some(decoded) = decode_texture(tex0, tex, pal) {
                            probe.textures += 1;
                            probe.vram_bytes += decoded.rgba.len();
                        }
                    }
                }
                break;
            }
        }
    }
    Ok(probe)
}

fn probe_first_anim_frames(rom: &Rom<'_>) -> Result<u16, String> {
    for entry in rom.nitrofs().entries() {
        let payload = rom
            .nitrofs()
            .file_by_id(usize::from(entry.file_id))
            .map_err(|err| format!("fat error: {err}"))?;
        if payload.starts_with(b"BCA0")
            && let Ok(bca) = Nsbca::parse(payload)
            && let Some(anim) = bca.animations().first()
        {
            return Ok(anim.frame_count);
        }
    }
    Ok(30)
}

fn probe_audio(rom: &Rom<'_>) -> AudioMetrics {
    let mut synth = DsSynth::new(48_000);
    if let Some(Ok(sdat_raw)) = rom.nitrofs().file_by_path(rom.profile().sdat_path)
        && let Ok(sdat) = Sdat::parse(sdat_raw)
    {
        for idx in 0..sdat.sequences().len() {
            if synth.load_sdat_sequence(&sdat, idx) {
                let mut pcm = vec![0.0f32; 2048];
                synth.render_interleaved(&mut pcm);
                if synth.metrics().active_channels > 0 {
                    break;
                }
            }
        }
    }
    synth.metrics()
}

fn build_snapshot(
    rom: &Rom<'_>,
    rom_sha256_prefix: String,
    model: ModelProbe,
    audio_m: AudioMetrics,
    classic: bool,
    cpu_ms: f32,
) -> DebugSnapshot {
    let display_mode = if classic {
        DisplayMode::ClassicDs
    } else {
        DisplayMode::Adaptive
    };
    let (gpu_backend, gpu_adapter) = match pollster::block_on(probe_adapter()) {
        Some(a) => (a.backend, a.name),
        None => ("None".to_owned(), "None".to_owned()),
    };
    let mut overlay = DebugOverlay::new();
    let _ = overlay.handle_shortcut(F3Shortcut::ToggleOverlay);
    overlay.ring.push(cpu_ms.max(4.167));
    let (fps_instant, fps_min, fps_1p) = overlay.ring.fps_stats();

    DebugSnapshot {
        version: BUILD_VERSION.to_owned(),
        target: "native",
        rom_region: format!("{:?}", rom.profile().region),
        rom_sha256_prefix,
        instance_id: 0,
        logic_tick: 1,
        rng_seed: 0,
        rng_calls: 0,
        gpu_backend,
        gpu_adapter,
        fps_instant,
        fps_min,
        fps_one_percent_low: fps_1p,
        cpu_ms,
        gpu_ms: 0.0,
        draw_calls: u32::from(model.triangles > 0),
        triangles: model.triangles,
        active_textures: model.textures,
        vram_kb: (model.vram_bytes / 1024) as u32,
        width: if classic { 256 } else { 1280 },
        height: if classic { 384 } else { 720 },
        dpi_scale: 1.0,
        display_mode,
        quality_preset: if classic {
            QualityPreset::Classic
        } else {
            QualityPreset::Ultra
        },
        vsync_mode: VsyncMode::Auto,
        audio_sseq_id: audio_m.active_sseq_id,
        audio_sbnk_id: audio_m.active_sbnk_id,
        audio_active_channels: audio_m.active_channels,
        audio_sample_rate: audio_m.sample_rate,
        audio_underruns: audio_m.underruns,
        map_name: model.name,
        world_pos: [0.0, 0.0, 0.0],
        battle_turn: 0,
        heap_mib: 0.0,
        opfs_cached_assets: 0,
        net_rtt_ms: None,
        league: "Solo",
        replay_active: false,
        control_bridge: "native",
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--probe-gpu") {
        match pollster::block_on(probe_adapter()) {
            Some(info) => println!("gpu_backend={}\ngpu_adapter={}", info.backend, info.name),
            None => println!("gpu_backend=None\ngpu_adapter=None"),
        }
        return Ok(());
    }
    let rom_path = args
        .iter()
        .position(|a| a == "--rom")
        .and_then(|idx| args.get(idx + 1))
        .ok_or_else(|| {
            "usage: playdqmj1-native --rom <rom.nds> [--classic] | --probe-gpu".to_owned()
        })?;
    let classic = args.iter().any(|a| a == "--classic");
    let pacing = if classic {
        FramePacing::ClassicDs30Fps
    } else {
        FramePacing::SmoothInterpolated
    };

    let bytes = fs::read(rom_path).map_err(|err| format!("read error: {err}"))?;
    let rom = Rom::parse(&bytes).map_err(|err| format!("nds error: {err}"))?;
    let start = Instant::now();
    let model = probe_first_model(&rom)?;
    let anim_frames = probe_first_anim_frames(&rom)?;
    let mut clock = AnimClock::new(anim_frames, pacing);
    clock.advance(1.0 / 240.0);
    let _ = Camera::default_viewer().view_projection(1280, 720);
    let audio_m = probe_audio(&rom);
    let cpu_ms = start.elapsed().as_secs_f32() * 1000.0;
    let snapshot = build_snapshot(
        &rom,
        sha256_prefix(&sha256(&bytes)),
        model,
        audio_m,
        classic,
        cpu_ms,
    );

    println!("{}", snapshot.to_json());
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
