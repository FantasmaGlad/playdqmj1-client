use playdqmj1_audio::AudioPlayer;
use playdqmj1_engine::contract::copy_snapshot_json;
use playdqmj1_engine::diagnostics::{
    GpuMemoryStats, GpuReading, GpuReport, Reading, SurfaceStats, cause,
};
use playdqmj1_engine::{FrameStats, PlatformReport, RenderedFrame, Session};
use playdqmj1_gfx::{DrawStats, SurfaceCounters};

use crate::schema::assert_valid;
use crate::snapshot::assert_gaps_match_nulls;

pub const fn probe_report() -> PlatformReport {
    PlatformReport::new("native", "rom_probe")
}

pub fn presented_report() -> PlatformReport {
    PlatformReport {
        target: "wasm32",
        cpu_scope: "tick_frame",
        gpu: Some(GpuReport {
            backend: String::from("webgpu"),
            adapter: String::new(),
            gpu_ms: None,
            timing: "pending",
            memory: GpuMemoryStats::default(),
            counters: SurfaceCounters::default(),
        }),
        present_mode: Ok("fifo"),
        unlocked_mode: Ok("mailbox"),
        surface: Some(SurfaceStats {
            width: 1280,
            height: 720,
            dpi_scale: 1.0,
        }),
        refresh_mhz: None,
        memory_bytes: Some(1 << 20),
    }
}

#[test]
fn unloaded_session_snapshot_and_copy_event_match_the_schema() -> Result<(), String> {
    let mut session = Session::new(0);
    session.advance(16.0, 0.5);
    let snapshot = session.snapshot(probe_report()).to_json();
    assert!(assert_gaps_match_nulls(&snapshot)? > 0);
    assert_valid("ui_event", &copy_snapshot_json(&snapshot))?;
    assert!(assert_valid("debug_snapshot", "{\"version\":\"x\"}").is_err());
    Ok(())
}

#[test]
fn one_snapshot_groups_the_measures_of_one_frame() -> Result<(), String> {
    let mut session = Session::new(0);
    let stats = |draw_calls| FrameStats {
        scene: Some(DrawStats {
            draw_calls,
            triangles: draw_calls * 10,
        }),
        overlay_triangles: Some(draw_calls),
        picture: None,
    };
    let frame = |draw_calls, ms: Reading, acquire_ms| RenderedFrame {
        stats: stats(draw_calls),
        gpu: GpuReading { ms, sample: 0 },
        acquire_ms: Ok(acquire_ms),
    };
    session.advance(0.0, 0.0);
    let first = session.snapshot(presented_report());
    assert_eq!(first.cpu_ms, Err(cause::NO_FRAME));
    assert_eq!(first.draw_calls, Err(cause::NO_FRAME));
    assert_eq!(first.acquire_wait_ms, Err(cause::NO_FRAME));
    session.record_frame(frame(1, Err(cause::PENDING), 7.0));
    session.advance(16.0, 1.5);
    session.record_frame(frame(2, Ok(0.5), 9.0));
    let second = session.snapshot(presented_report());
    assert_eq!(second.frame_index, 2);
    assert_eq!(second.measured_frame, Ok(1));
    assert_eq!((second.cpu_ms, second.draw_calls), (Ok(1.5), Ok(1)));
    assert_eq!(second.acquire_wait_ms, Ok(7.0));
    let gpu = &second.platform;
    assert_eq!(gpu.gpu_ms(), Err(cause::PENDING));
    assert_eq!(
        gpu.gpu().and_then(GpuReport::adapter),
        Err(cause::NOT_EXPOSED)
    );
    assert_eq!(second.model, Err(cause::NO_MODEL));
    assert_eq!(second.rom, Err(cause::NO_ROM));
    assert_gaps_match_nulls(&second.to_json())?;
    Ok(())
}

#[test]
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn real_eur_rom_session_reports_match_the_schema() -> Result<(), String> {
    let rom_path = std::env::var_os("PLAYDQMJ1_ROM_EUR")
        .ok_or_else(|| "PLAYDQMJ1_ROM_EUR is not set".to_owned())?;
    let bytes = std::fs::read(&rom_path).map_err(|e| format!("{}: {e}", rom_path.display()))?;
    let mut session = Session::new(0);
    let summary = session
        .load_rom(Box::new(bytes))
        .map_err(|e| e.to_string())?;
    assert_valid("rom_summary", &summary.to_json())?;
    assert_eq!(summary.region, "eur");
    assert!(!session.is_rom_ready());
    let indexing = session.snapshot(probe_report()).to_json();
    assert_gaps_match_nulls(&indexing)?;
    let pending = "{\"field\":\"rom_sha256_prefix\",\"cause\":\"pending\"}";
    assert!(indexing.contains(pending), "{indexing}");
    assert!(session.finish_loading());
    assert_eq!(session.models().len(), 1_069);
    assert_eq!(session.model_index(), Some(0));
    let model = session.select_model(1).map_err(|e| e.to_string())?;
    assert_valid("model_summary", &model.to_json())?;
    let mut player = AudioPlayer::new(48_000);
    for command in session.drain_audio_commands() {
        player.apply(command);
    }
    let mut pcm = vec![0.0f32; 2_048];
    player.render(&mut pcm);
    let report = player.report();
    assert_eq!(report.rejected_commands, 0);
    session.report_audio(report, Some(0));
    let counters = session.snapshot(probe_report());
    assert!(counters.rom.is_ok_and(|rom| rom.rejected_blobs.is_ok()));
    assert_eq!(counters.audio_rejected_commands, Ok(0));
    session.advance(16.7, 1.0);
    let snapshot = session.snapshot(probe_report());
    assert!(snapshot.audio.is_ok_and(|a| a.sseq_id.is_ok()));
    assert_gaps_match_nulls(&snapshot.to_json())?;
    assert_gaps_match_nulls(&session.snapshot(presented_report()).to_json())?;
    Ok(())
}
