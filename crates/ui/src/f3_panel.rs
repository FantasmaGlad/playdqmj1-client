use playdqmj1_engine::diagnostics::{
    DebugSnapshot, EventLog, FpsStats, ONE_PERCENT_SAMPLES, POINT_ONE_PERCENT_SAMPLES, Reading,
    Shown, Words,
};

use crate::figures::Hundredths;
use crate::painter::{Painter, Rect, pixels};
use crate::palette::{MUTED, PANEL, TEXT};
use crate::text_flow::TextFlow;

pub const MARGIN: i32 = 6;
const LOG_LINES: usize = 6;
const MIB: f64 = 1_048_576.0;

pub fn draw_panel(
    painter: &mut Painter,
    scratch: &mut String,
    snapshot: &DebugSnapshot,
    log: &EventLog,
    (width, height): (i32, i32),
) {
    let margin = MARGIN * painter.scale;
    let (advance, line_height) = (painter.advance(), painter.line_height());
    let count = |length: i32, unit: i32| usize::try_from((length - margin * 2) / unit).unwrap_or(0);
    let space = (count(width, advance), count(height, line_height));
    let background = painter.quads().len();
    painter.rect(Rect::default(), PANEL);
    let mut flow = TextFlow::new(painter, scratch, (margin, margin), space);
    timing(&mut flow, snapshot);
    rendering(&mut flow, snapshot);
    content(&mut flow, snapshot);
    audio(&mut flow, snapshot);
    refused(&mut flow, snapshot);
    for line in log.lines().skip(log.len().saturating_sub(LOG_LINES)) {
        flow.line().item(MUTED, format_args!("{line}"));
    }
    let panel = Rect {
        x: 0,
        y: 0,
        width,
        height: pixels(flow.lines()) * line_height + margin * 2,
    };
    painter.place(background, panel);
}

fn timing(flow: &mut TextFlow<'_>, s: &DebugSnapshot) {
    flow.line()
        .item(
            TEXT,
            format_args!("PlayDQMJ1 {} ({})", s.version, s.platform.target),
        )
        .item(TEXT, format_args!("frame {}", Shown(&s.measured_frame)))
        .item(TEXT, format_args!("pauses {}", s.frame_pauses));
    match &s.fps {
        Ok(fps) => frame_rate(flow.line(), fps),
        Err(cause) => {
            flow.line()
                .item(TEXT, format_args!("FPS n/a ({})", Words(cause)));
        }
    }
    let scope = Words(s.platform.cpu_scope);
    flow.line()
        .item(
            TEXT,
            format_args!("CPU {} ({scope})", Quantity(&s.cpu_ms, "ms")),
        )
        .item(
            TEXT,
            format_args!("acquire {}", Quantity(&s.acquire_wait_ms, "ms")),
        )
        .item(
            TEXT,
            format_args!("present {}", Quantity(&s.present_wait_ms, "ms")),
        )
        .item(
            TEXT,
            format_args!("GPU {}", Quantity(&s.platform.gpu_ms(), "ms")),
        )
        .item(TEXT, format_args!("DS frames {}", s.ds_frames))
        .item(TEXT, format_args!("dropped {}", s.ds_frames_dropped));
}

fn frame_rate(flow: &mut TextFlow<'_>, fps: &FpsStats) {
    flow.item(TEXT, format_args!("FPS {:.0}", Shown(&fps.instant)))
        .item(TEXT, format_args!("min {:.0}", fps.min));
    tail_low(flow, "1%", fps.one_percent_low, ONE_PERCENT_SAMPLES);
    tail_low(
        flow,
        "0.1%",
        fps.point_one_percent_low,
        POINT_ONE_PERCENT_SAMPLES,
    );
    flow.item(
        TEXT,
        format_args!("jitter {}", Quantity(&fps.jitter_ms, "ms")),
    )
    .item(TEXT, format_args!("{} frames", fps.samples));
}

fn tail_low(flow: &mut TextFlow<'_>, name: &str, low: Option<f32>, required: usize) {
    match low {
        Some(fps) => flow.item(TEXT, format_args!("{name} {fps:.0}")),
        None => flow.item(TEXT, format_args!("{name} n/a (under {required} frames)")),
    };
}

fn rendering(flow: &mut TextFlow<'_>, s: &DebugSnapshot) {
    let gpu = s.platform.gpu();
    let backend = gpu.map(|gpu| gpu.backend.as_str());
    let adapter = gpu.and_then(|gpu| gpu.adapter());
    flow.line()
        .item(TEXT, format_args!("GPU {}", Shown(&backend)))
        .item(TEXT, format_args!("{}", Shown(&adapter)));
    flow.line()
        .item(TEXT, format_args!("Draws {}", Shown(&s.draw_calls)))
        .item(TEXT, format_args!("tris {}", Shown(&s.triangles)))
        .item(
            TEXT,
            format_args!("overlay tris {}", Shown(&s.overlay_triangles)),
        );
    match s.platform.surface() {
        Ok(v) => flow.line().item(
            TEXT,
            format_args!("Surface {}x{} @{:.2}", v.width, v.height, v.dpi_scale),
        ),
        Err(cause) => flow
            .line()
            .item(TEXT, format_args!("Surface n/a ({})", Words(cause))),
    };
    let skipped = gpu.map(|gpu| gpu.counters.skipped);
    let reconfigured = gpu.map(|gpu| gpu.counters.reconfigured);
    let refresh = s.platform.refresh_hz();
    flow.item(
        TEXT,
        format_args!("mode {}", Shown(&s.platform.present_mode)),
    )
    .item(TEXT, format_args!("refresh {}", Quantity(&refresh, "Hz")))
    .item(TEXT, format_args!("skipped {}", Shown(&skipped)))
    .item(TEXT, format_args!("reconfigured {}", Shown(&reconfigured)));
    flow.line()
        .item(
            TEXT,
            format_args!("Display {}", Words(s.settings.display.id())),
        )
        .item(TEXT, format_args!("quality {}", s.settings.quality.id()))
        .item(TEXT, format_args!("vsync {}", s.settings.vsync.id()))
        .item(TEXT, format_args!("filter {}", s.texture_filter));
}

fn content(flow: &mut TextFlow<'_>, s: &DebugSnapshot) {
    flow.line().item(TEXT, format_args!("ROM {}", s.rom_region));
    if let Ok(rom) = &s.rom {
        flow.item(TEXT, format_args!("sha256 {}", Shown(&rom.sha256_prefix)))
            .item(TEXT, format_args!("{} files", rom.files))
            .item(TEXT, format_args!("indexed {}", rom.indexed_files));
    }
    match &s.model {
        Ok(model) => flow
            .line()
            .item(TEXT, format_args!("Model {}", model.path))
            .item(TEXT, format_args!("{} tris", model.triangles))
            .item(TEXT, format_args!("{} textures", model.textures)),
        Err(cause) => flow
            .line()
            .item(TEXT, format_args!("Model n/a ({})", Words(cause))),
    };
    let memory = s.platform.gpu().map(|gpu| gpu.memory);
    let textures = memory.map(|memory| memory.textures);
    let gpu = memory.map(|memory| mebibytes(memory.allocated_bytes));
    let module = s.platform.module_memory().map(mebibytes);
    flow.line()
        .item(TEXT, format_args!("Memory GPU {:.2} MiB", Shown(&gpu)))
        .item(TEXT, format_args!("{} textures", Shown(&textures)))
        .item(TEXT, format_args!("module {:.2} MiB", Shown(&module)));
}

fn audio(flow: &mut TextFlow<'_>, s: &DebugSnapshot) {
    let volume = &s.audio_volume_percent;
    flow.line()
        .item(
            TEXT,
            format_args!("Audio {}", Words(s.audio_output.state.id())),
        )
        .item(TEXT, format_args!("volume {}%", Shown(volume)));
    let mean = s.mean_load_percent().map(Hundredths);
    let peak = s.peak_load_percent().map(Hundredths);
    match &s.audio_rates {
        Ok(rates) => flow
            .item(
                TEXT,
                format_args!("source {} kbit/s", rates.source_bits_per_second / 1_000),
            )
            .item(
                TEXT,
                format_args!("output {} kbit/s", rates.output_bits_per_second / 1_000),
            ),
        Err(cause) => flow.item(TEXT, format_args!("rate n/a ({})", Words(cause))),
    };
    flow.item(TEXT, format_args!("load {}%", Shown(&mean)))
        .item(TEXT, format_args!("peak {}%", Shown(&peak)))
        .item(
            TEXT,
            format_args!("latency {}", Quantity(&s.latency_ms(), "ms")),
        );
    let Ok(audio) = &s.audio else {
        return;
    };
    flow.line()
        .item(TEXT, format_args!("Seq {}", Shown(&audio.sseq_id)))
        .item(TEXT, format_args!("bank {}", Shown(&audio.sbnk_id)))
        .item(TEXT, format_args!("{} ch", audio.active_channels))
        .item(TEXT, format_args!("{} Hz", audio.sample_rate))
        .item(TEXT, format_args!("{}", audio.interpolation))
        .item(TEXT, format_args!("{}", Words(audio.pan_law)))
        .item(
            TEXT,
            format_args!("underruns {}", Shown(&audio.output_underruns)),
        );
}

fn refused(flow: &mut TextFlow<'_>, s: &DebugSnapshot) {
    let blobs = match &s.rom {
        Ok(rom) => rom.rejected_blobs,
        Err(cause) => Err(*cause),
    };
    let commands = s.audio_rejected_commands;
    flow.line()
        .item(TEXT, format_args!("Refused blobs {}", Shown(&blobs)))
        .item(TEXT, format_args!("audio commands {}", Shown(&commands)));
    if let Ok(model) = &s.model {
        flow.item(
            TEXT,
            format_args!("model commands {}", model.ignored_commands),
        )
        .item(TEXT, format_args!("textures {}", model.textures_failed))
        .item(TEXT, format_args!("missing {}", model.textures_missing));
    }
    if let Ok(audio) = &s.audio {
        flow.item(TEXT, format_args!("waves {}", audio.rejected_waves))
            .item(
                TEXT,
                format_args!("instruments {}", audio.rejected_instruments),
            )
            .item(TEXT, format_args!("missed notes {}", audio.missed_notes))
            .item(TEXT, format_args!("missing waves {}", audio.missing_waves));
    }
}

fn mebibytes(bytes: u64) -> f64 {
    bytes as f64 / MIB
}

struct Quantity<'a>(&'a Reading, &'static str);

impl core::fmt::Display for Quantity<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            Ok(value) => write!(f, "{} {}", Hundredths(*value), self.1),
            Err(_) => write!(f, "{}", Shown(self.0)),
        }
    }
}
