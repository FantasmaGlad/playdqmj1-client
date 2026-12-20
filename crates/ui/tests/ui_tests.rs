use playdqmj1_ui::{
    BUILD_VERSION, DebugOverlay, DebugSnapshot, DisplayMode, F3Action, F3Shortcut, FrameTimeRing,
    QualityPreset, VsyncMode, compute_layout,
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

#[test]
fn frame_time_ring_and_snapshot_json_are_valid() {
    let mut ring = FrameTimeRing::new();
    for i in 0..120u16 {
        let ms = if i == 119 { 20.0 } else { 4.166 };
        ring.push(ms);
    }
    let (instant, min_fps, p99_fps) = ring.fps_stats();
    assert!((instant - 50.0).abs() < 0.5);
    assert!((min_fps - 50.0).abs() < 0.5);
    assert!(p99_fps <= 241.0);

    let snap = DebugSnapshot {
        version: BUILD_VERSION.to_owned(),
        target: "wasm32-webgpu",
        rom_region: String::from("AJRP"),
        rom_sha256_prefix: String::from("9c6295eb"),
        instance_id: 0,
        logic_tick: 120,
        rng_seed: 0x1234,
        rng_calls: 5,
        gpu_backend: String::from("WebGpu"),
        gpu_adapter: String::from("GPU \"Test\""),
        fps_instant: instant,
        fps_min: min_fps,
        fps_one_percent_low: p99_fps,
        cpu_ms: 1.25,
        gpu_ms: 0.75,
        draw_calls: 12,
        triangles: 4096,
        active_textures: 4,
        vram_kb: 512,
        width: 1280,
        height: 720,
        dpi_scale: 1.0,
        display_mode: DisplayMode::Adaptive,
        quality_preset: QualityPreset::Ultra,
        vsync_mode: VsyncMode::Unlocked,
        audio_sseq_id: Some(1),
        audio_sbnk_id: Some(1),
        audio_active_channels: 8,
        audio_sample_rate: 48_000,
        audio_underruns: 0,
        map_name: String::from("Infant Isle"),
        world_pos: [1.0, 2.0, 3.0],
        battle_turn: 0,
        heap_mib: 12.5,
        opfs_cached_assets: 10,
        net_rtt_ms: None,
        league: "offline",
        replay_active: false,
        control_bridge: "window.playdqmj1",
    };

    let json = snap.to_json();
    assert!(json.starts_with('{'));
    assert!(json.ends_with('}'));
    assert!(json.contains("\"rom_region\":\"AJRP\""));
    assert!(json.contains("\"quality_preset\":\"Ultra\""));
    assert!(json.contains("\"vsync_mode\":\"VSync Off\""));
    assert!(BUILD_VERSION.starts_with("0.1.0+"));
    assert!(json.contains("\"gpu_adapter\":\"GPU \\\"Test\\\"\""));
    assert!(json.contains("\"net_rtt_ms\":null"));
}
