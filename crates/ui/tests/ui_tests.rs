use playdqmj1_ui::{
    AudioStats, BUILD_VERSION, DebugOverlay, DebugSnapshot, DisplayMode, DrawStats, F3Action,
    F3Shortcut, FpsStats, FrameTimeRing, GpuMemoryStats, GpuTimingState, QualityPreset,
    SurfaceStats, VsyncMode, compute_layout,
};

#[test]
fn display_mode_layouts_cover_adaptive_classic_and_split() -> Result<(), String> {
    let adaptive = compute_layout(DisplayMode::Adaptive, 1920, 1080);
    assert_eq!(adaptive.primary.width, 1920);
    assert_eq!(adaptive.primary.height, 1080);
    assert!(adaptive.secondary.is_none());

    let classic = compute_layout(DisplayMode::ClassicDs, 1280, 960);
    assert_eq!(classic.primary.width, 512);
    assert_eq!(classic.primary.height, 384);
    let bottom = classic
        .secondary
        .ok_or_else(|| "missing classic secondary".to_owned())?;
    assert_eq!(bottom.width, 512);
    assert_eq!(bottom.height, 384);
    assert_eq!(bottom.y, classic.primary.y + classic.primary.height);

    let split = compute_layout(DisplayMode::SplitScreen, 1280, 720);
    assert_eq!(split.primary.width, 640);
    let right = split
        .secondary
        .ok_or_else(|| "missing split secondary".to_owned())?;
    assert_eq!(right.x, 640);
    assert_eq!(right.width, 640);
    Ok(())
}

#[test]
fn f3_shortcuts_toggle_all_debug_flags_and_clear_log() -> Result<(), String> {
    let mut overlay = DebugOverlay::new();
    overlay.push_log(String::from("boot"));
    assert_eq!(overlay.log_lines.len(), 1);

    let combos = [
        ("F3", F3Action::StateChanged),
        ("F3+P", F3Action::StateChanged),
        ("F3+G", F3Action::StateChanged),
        ("F3+B", F3Action::StateChanged),
        ("F3+R", F3Action::StateChanged),
        ("F3+C", F3Action::CopyJson),
        ("F3+D", F3Action::ClearedLog),
    ];
    for (combo, expected) in combos {
        let shortcut =
            F3Shortcut::from_combo(combo).ok_or_else(|| format!("unknown combo {combo}"))?;
        assert_eq!(overlay.handle_shortcut(shortcut), expected);
    }

    assert!(overlay.flags.visible);
    assert!(overlay.flags.show_graphs);
    assert!(overlay.flags.show_grid);
    assert!(overlay.flags.show_hitboxes);
    assert!(overlay.flags.show_replay);
    assert_eq!(overlay.log_lines.len(), 0);
    Ok(())
}

fn measured_snapshot(fps: Option<FpsStats>) -> DebugSnapshot {
    DebugSnapshot {
        version: BUILD_VERSION.to_owned(),
        target: "wasm32",
        rom_region: String::from("AJRP"),
        rom_sha256_prefix: String::from("9c6295eb"),
        rom_files: 2_048,
        instance_id: 0,
        frame_index: 120,
        gpu_backend: String::from("BrowserWebGpu"),
        gpu_adapter: String::from("GPU \"Test\""),
        fps,
        cpu_ms: 1.25,
        cpu_scope: "tick_frame call",
        gpu_ms: Some(0.75),
        gpu_timing: GpuTimingState::Measured,
        draw: Some(DrawStats {
            draw_calls: 1,
            triangles: 4_096,
        }),
        gpu_memory: Some(GpuMemoryStats {
            textures: 3,
            allocated_bytes: 3_686_512,
        }),
        model_path: String::from("data/model.nsbmd"),
        model_triangles: 4_096,
        model_textures: 4,
        surface: Some(SurfaceStats {
            width: 1280,
            height: 720,
            dpi_scale: 1.0,
        }),
        display_mode: DisplayMode::Adaptive,
        quality_preset: QualityPreset::Ultra,
        vsync_mode: VsyncMode::Unlocked,
        texture_filter: "linear",
        audio: AudioStats {
            sseq_id: Some(1),
            sbnk_id: Some(1),
            active_channels: 8,
            sample_rate: 48_000,
            output_underruns: Some(2),
            interpolation: "4-point cubic",
            pan_law: "equal-power",
            modulation: true,
        },
        camera_target: Some([1.0, 2.0, 3.0]),
        wasm_memory_bytes: Some(33_554_432),
    }
}

#[test]
fn frame_time_ring_and_snapshot_json_are_valid() -> Result<(), String> {
    let mut ring = FrameTimeRing::new();
    for i in 0..120u16 {
        let ms = if i == 119 { 20.0 } else { 4.166 };
        ring.push(ms);
    }
    let stats = ring
        .fps_stats()
        .ok_or_else(|| String::from("a filled ring must report fps"))?;
    assert!((stats.instant - 50.0).abs() < 0.5);
    assert!((stats.min - 50.0).abs() < 0.5);
    assert!(stats.one_percent_low <= 241.0);

    let json = measured_snapshot(Some(stats)).to_json();
    assert!(json.starts_with('{'));
    assert!(json.ends_with('}'));
    assert!(BUILD_VERSION.starts_with("0.1.0+"));
    for expected in [
        "\"rom_region\":\"AJRP\"",
        "\"quality_preset\":\"Ultra\"",
        "\"vsync_mode\":\"VSync Off\"",
        "\"gpu_adapter\":\"GPU \\\"Test\\\"\"",
        "\"gpu_ms\":0.750",
        "\"gpu_timing\":\"timestamp-query\"",
        "\"draw_calls\":1",
        "\"gpu_allocated_bytes\":3686512",
        "\"audio_underruns\":2",
        "\"texture_filter\":\"linear\"",
        "\"audio_interpolation\":\"4-point cubic\"",
        "\"audio_modulation\":true",
        "\"wasm_memory_bytes\":33554432",
        "\"camera_target\":[1.000,2.000,3.000]",
    ] {
        assert!(json.contains(expected), "{expected} missing from {json}");
    }
    Ok(())
}

#[test]
fn empty_frame_ring_reports_no_fps() {
    assert_eq!(FrameTimeRing::new().fps_stats(), None);
}

#[test]
fn missing_measurements_serialize_as_null_with_their_cause() {
    let mut snap = measured_snapshot(None);
    snap.gpu_ms = None;
    snap.gpu_timing = GpuTimingState::Unsupported;
    snap.draw = None;
    snap.gpu_memory = None;
    snap.surface = None;
    snap.audio.output_underruns = None;
    snap.wasm_memory_bytes = None;
    snap.camera_target = None;
    let json = snap.to_json();
    for expected in [
        "\"fps_instant\":null",
        "\"gpu_ms\":null",
        "\"gpu_timing\":\"unsupported by adapter\"",
        "\"draw_calls\":null",
        "\"triangles\":null",
        "\"gpu_allocated_bytes\":null",
        "\"width\":null",
        "\"audio_underruns\":null",
        "\"wasm_memory_bytes\":null",
        "\"camera_target\":null",
    ] {
        assert!(json.contains(expected), "{expected} missing from {json}");
    }
    for removed in [
        "rng_seed",
        "rng_calls",
        "battle_turn",
        "league",
        "replay_active",
        "net_rtt_ms",
        "heap_mib",
        "opfs_cached_assets",
        "control_bridge",
    ] {
        assert!(!json.contains(removed), "{removed} has no producer");
    }
}
