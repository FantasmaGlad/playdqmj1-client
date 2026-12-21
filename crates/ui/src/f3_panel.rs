use playdqmj1_engine::diagnostics::{
    DebugSnapshot, EventLog, ONE_PERCENT_SAMPLES, POINT_ONE_PERCENT_SAMPLES,
};

use crate::painter::{Painter, Rect, pixels};
use crate::palette::{MUTED, PANEL, TEXT};

const MARGIN: i32 = 6;
const LOG_LINES: usize = 6;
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
                "FPS {} | min {:.0} | 1% {} | 0.1% {} | jitter {} ({} frames)",
                f.instant
                    .map_or_else(|| String::from(NA), |fps| format!("{fps:.0}")),
                f.min,
                low_text(f.one_percent_low, ONE_PERCENT_SAMPLES),
                low_text(f.point_one_percent_low, POINT_ONE_PERCENT_SAMPLES),
                f.jitter_ms
                    .map_or_else(|| String::from(NA), |ms| format!("{ms:.2} ms")),
                f.samples
            )
        },
    )
}

fn low_text(fps: Option<f32>, required: usize) -> String {
    fps.map_or_else(
        || format!("{NA} (under {required} frames)"),
        |fps| format!("{fps:.0}"),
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

pub fn draw_panel(painter: &mut Painter, lines: &[String], log: &EventLog) {
    let line_height = painter.line_height();
    let log_count = log.len().min(LOG_LINES);
    let skip = log.len() - log_count;
    let columns = lines
        .iter()
        .map(String::as_str)
        .chain(log.lines().skip(skip))
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);
    let rows = pixels(lines.len() + log_count);
    let height = rows * line_height + MARGIN * 2;
    painter.rect(
        Rect {
            x: 0,
            y: 0,
            width: pixels(columns) * painter.advance() + MARGIN * 2,
            height,
        },
        PANEL,
    );
    let mut y = MARGIN;
    let texts = lines.iter().map(|line| (line.as_str(), TEXT));
    for (line, color) in texts.chain(log.lines().skip(skip).map(|line| (line, MUTED))) {
        painter.print((MARGIN, y), columns, color, format_args!("{line}"));
        y += line_height;
    }
}
