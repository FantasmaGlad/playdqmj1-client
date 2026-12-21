use playdqmj1_engine::diagnostics::{DebugSnapshot, EventLog, FrameTimeRing};

use crate::painter::{Painter, Rect, Rgba};

const TEXT: Rgba = [0xF0, 0xF0, 0xF0, 0xFF];
const MUTED: Rgba = [0xA8, 0xB0, 0xB8, 0xFF];
const PANEL: Rgba = [0x00, 0x00, 0x00, 0xB0];
const GRAPH_BAR: Rgba = [0x50, 0xD0, 0x70, 0xFF];
const GRAPH_SLOW: Rgba = [0xE0, 0x60, 0x40, 0xFF];
const MARGIN: f32 = 6.0;
const LOG_LINES: usize = 6;
const GRAPH_HEIGHT: f32 = 48.0;
const GRAPH_SAMPLES: usize = 240;
const GRAPH_FULL_SCALE_MS: f32 = 33.3;
const SLOW_FRAME_MS: f32 = 16.7;
const MIB: f64 = 1_048_576.0;
const NA: &str = "n/a";

pub fn snapshot_lines(s: &DebugSnapshot) -> Vec<String> {
    let mut lines = vec![
        format!("PlayDQMJ1 {} ({})", s.version, s.target),
        format!(
            "GPU {} | {}",
            s.gpu_backend,
            if s.gpu_adapter.is_empty() {
                "n/a (adapter name not exposed)"
            } else {
                &s.gpu_adapter
            }
        ),
        fps_line(s),
        timing_line(s),
        format!(
            "Draws {} | Tris {} | Overlay tris {}",
            opt(s.draw_calls),
            opt(s.triangles),
            opt(s.overlay_triangles)
        ),
        format!(
            "DS frames {} | dropped {}",
            s.ds_frames, s.ds_frames_dropped
        ),
        surface_line(s),
        format!(
            "ROM {} | sha256 {} | {} files | indexed {}",
            s.rom_region, s.rom_sha256_prefix, s.rom_files, s.rom_indexed_files
        ),
        model_line(s),
        format!(
            "Display {} | Quality {} | VSync {} | Filter {}",
            s.display_mode, s.quality_preset, s.vsync_mode, s.texture_filter
        ),
        audio_line(s),
    ];
    if let Some(memory) = s.gpu_memory {
        lines.push(format!(
            "GPU memory {} textures | {:.2} MiB",
            memory.textures,
            memory.allocated_bytes as f64 / MIB
        ));
    }
    lines.push(match s.wasm_memory_bytes {
        Some(bytes) => format!("Module memory {:.1} MiB", bytes as f64 / MIB),
        None => format!("Module memory {NA} (native target)"),
    });
    lines
}

fn model_line(s: &DebugSnapshot) -> String {
    let path = if s.model_path.is_empty() {
        NA
    } else {
        &s.model_path
    };
    format!(
        "Model {path} | {} tris | {} textures",
        s.model_triangles, s.model_textures
    )
}

fn opt(value: Option<u32>) -> String {
    value.map_or_else(|| String::from(NA), |v| v.to_string())
}

fn fps_line(s: &DebugSnapshot) -> String {
    s.fps.map_or_else(
        || format!("FPS {NA} (no frame measured)"),
        |f| {
            format!(
                "FPS {:.0} | min {:.0} | 1% {:.0} | 0.1% {:.0} | jitter {:.2} ms ({} frames)",
                f.instant,
                f.min,
                f.one_percent_low,
                f.point_one_percent_low,
                f.jitter_ms,
                f.samples
            )
        },
    )
}

fn timing_line(s: &DebugSnapshot) -> String {
    let gpu = s.gpu_ms.map_or_else(
        || format!("GPU {NA} ({})", s.gpu_timing),
        |ms| format!("GPU {ms:.2} ms"),
    );
    format!("CPU {:.2} ms ({}) | {gpu}", s.cpu_ms, s.cpu_scope)
}

fn surface_line(s: &DebugSnapshot) -> String {
    let size = s.surface.map_or_else(
        || String::from(NA),
        |v| format!("{}x{} @{:.2}", v.width, v.height, v.dpi_scale),
    );
    format!(
        "Surface {size} | skipped {} | reconfigured {}",
        s.surface_skipped, s.surface_reconfigured
    )
}

fn audio_line(s: &DebugSnapshot) -> String {
    let Some(a) = s.audio.as_ref() else {
        return format!("Audio {NA} (no output reported)");
    };
    format!(
        "Audio seq {} | bank {} | {} ch | {} Hz | {} | {} | underruns {}",
        a.sseq_id
            .map_or_else(|| String::from(NA), |v| v.to_string()),
        a.sbnk_id
            .map_or_else(|| String::from(NA), |v| v.to_string()),
        a.active_channels,
        a.sample_rate,
        a.interpolation,
        a.pan_law,
        a.output_underruns
            .map_or_else(|| String::from(NA), |v| v.to_string())
    )
}

pub fn draw_panel(painter: &mut Painter, lines: &[String], log: &EventLog) -> f32 {
    let line_height = painter.line_height();
    let log_count = log.len().min(LOG_LINES);
    let width = lines
        .iter()
        .map(|l| painter.text_width(l))
        .chain(
            log.lines()
                .rev()
                .take(log_count)
                .map(|l| painter.text_width(l)),
        )
        .fold(0.0, f32::max);
    let rows = lines.len() + log_count;
    let height = rows as f32 * line_height + MARGIN * 2.0;
    painter.rect(
        Rect {
            x: 0.0,
            y: 0.0,
            width: width + MARGIN * 2.0,
            height,
        },
        PANEL,
    );
    let mut y = MARGIN;
    for line in lines {
        painter.text(MARGIN, y, line, TEXT);
        y += line_height;
    }
    let skip = log.len() - log_count;
    for line in log.lines().skip(skip) {
        painter.text(MARGIN, y, line, MUTED);
        y += line_height;
    }
    height
}

pub fn draw_frame_graph(painter: &mut Painter, ring: &FrameTimeRing, top: f32) {
    let samples: Vec<f32> = ring.chronological().collect();
    let recent = &samples[samples.len().saturating_sub(GRAPH_SAMPLES)..];
    let bar = painter.scale.max(1.0);
    let height = GRAPH_HEIGHT * painter.scale;
    painter.rect(
        Rect {
            x: 0.0,
            y: top,
            width: GRAPH_SAMPLES as f32 * bar + MARGIN * 2.0,
            height: height + MARGIN * 2.0,
        },
        PANEL,
    );
    for (i, ms) in recent.iter().enumerate() {
        let h = (ms / GRAPH_FULL_SCALE_MS).min(1.0) * height;
        let color = if *ms > SLOW_FRAME_MS {
            GRAPH_SLOW
        } else {
            GRAPH_BAR
        };
        painter.rect(
            Rect {
                x: MARGIN + i as f32 * bar,
                y: top + MARGIN + height - h,
                width: bar,
                height: h,
            },
            color,
        );
    }
}
