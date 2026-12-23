use core::fmt;

use playdqmj1_engine::diagnostics::{
    DebugSnapshot, EventLog, FpsStats, Measure, ONE_PERCENT_SAMPLES, POINT_ONE_PERCENT_SAMPLES,
    Reading, Shown, Words, kilobits, mebibytes,
};
use playdqmj1_engine::{FrameRate, Scale};

use crate::figures::Hundredths;
use crate::painter::{Painter, Rect, pixels};
use crate::palette::{MUTED, PANEL, TEXT};
use crate::text_flow::{TextFlow, wrapped};

pub const MARGIN: i32 = 6;
const LOG_LINES: usize = 6;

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
    let (columns, rows) = space;
    let mut write = |part: Part, line: usize, room: usize| {
        let origin = (margin, margin + pixels(line) * line_height);
        let mut flow = TextFlow::new(painter, scratch, origin, (columns, room));
        match part {
            Part::Measures => measures(&mut flow, snapshot),
            Part::Cut(lines) => cut(&mut flow, lines),
            Part::Events => events(&mut flow, snapshot, (log, columns)),
        }
        flow.needed()
    };
    let last = write(Part::Events, 0, 0).min(rows);
    let (needed, room) = (write(Part::Measures, 0, 0), rows - last);
    let first = if needed <= room {
        write(Part::Measures, 0, needed)
    } else {
        let kept = room.saturating_sub(1);
        write(Part::Measures, 0, kept);
        write(Part::Cut(needed - kept), kept, room - kept);
        room
    };
    write(Part::Events, first, last);
    let panel = Rect {
        x: 0,
        y: 0,
        width,
        height: pixels(first + last) * line_height + margin * 2,
    };
    painter.place(background, panel);
}

#[derive(Debug, Clone, Copy)]
enum Part {
    Measures,
    Cut(usize),
    Events,
}

fn measures(flow: &mut TextFlow<'_>, snapshot: &DebugSnapshot) {
    timing(flow, snapshot);
    rendering(flow, snapshot);
    content(flow, snapshot);
    audio(flow, snapshot);
}

fn cut(flow: &mut TextFlow<'_>, lines: usize) {
    flow.line()
        .item(TEXT, format_args!("{lines} more lines in a larger window"));
}

fn events(flow: &mut TextFlow<'_>, snapshot: &DebugSnapshot, (log, columns): (&EventLog, usize)) {
    refused(flow, snapshot);
    let rows = |line: &str| wrapped(line, columns).count();
    let mut room = LOG_LINES;
    let fitting = log.lines().rev().take_while(|line| {
        let left = room.checked_sub(rows(line));
        room = left.unwrap_or(0);
        left.is_some()
    });
    let shown = fitting.count().max(1);
    let first = log.len().saturating_sub(shown);
    for line in log.lines().skip(first) {
        for row in wrapped(line, columns).take(LOG_LINES) {
            flow.line().item(MUTED, format_args!("{row}"));
        }
    }
}

fn timing(flow: &mut TextFlow<'_>, s: &DebugSnapshot) {
    flow.line()
        .item(
            TEXT,
            format_args!("PlayDQMJ1 {} ({})", s.version, s.platform.target),
        )
        .item(TEXT, format_args!("frame {}", Shown(&s.measured_frame)))
        .item(TEXT, format_args!("pauses {}", s.frame_pauses));
    flow.line()
        .item(TEXT, format_args!("F3+P graphs"))
        .item(TEXT, format_args!("F3+C copy as JSON"))
        .item(TEXT, format_args!("F3+D clear the log"));
    match &s.fps {
        Ok(fps) => frame_rate(flow.line(), fps),
        Err(cause) => {
            flow.line()
                .item(TEXT, format_args!("FPS n/a ({})", Words(cause)));
        }
    }
    let scope = Words(s.platform.cpu_scope);
    flow.line()
        .item(TEXT, format_args!("CPU {} ({scope})", time(s.cpu_ms)))
        .item(TEXT, format_args!("acquire {}", time(s.acquire_wait_ms)))
        .item(TEXT, format_args!("present {}", time(s.present_wait_ms)))
        .item(TEXT, format_args!("GPU {}", time(s.platform.gpu_ms())))
        .item(TEXT, format_args!("drawn {}", Shown(&s.picture)))
        .item(TEXT, format_args!("DS frames {}", s.ds_frames))
        .item(TEXT, format_args!("dropped {}", s.ds_frames_dropped));
}

fn frame_rate(flow: &mut TextFlow<'_>, fps: &FpsStats) {
    flow.item(TEXT, format_args!("FPS {:.0}", Shown(&fps.mean)))
        .item(TEXT, format_args!("min {:.0}", fps.min));
    tail_low(flow, "1%", fps.one_percent_low, ONE_PERCENT_SAMPLES);
    tail_low(
        flow,
        "0.1%",
        fps.point_one_percent_low,
        POINT_ONE_PERCENT_SAMPLES,
    );
    flow.item(TEXT, format_args!("jitter {}", time(fps.jitter_ms)))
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
    let refresh = s.platform.refresh_hz().map(Hundredths);
    flow.item(
        TEXT,
        format_args!("mode {}", Shown(&s.platform.present_mode)),
    )
    .item(TEXT, format_args!("refresh {}", Quantity(refresh, " Hz")))
    .item(TEXT, format_args!("skipped {}", Shown(&skipped)))
    .item(TEXT, format_args!("reconfigured {}", Shown(&reconfigured)));
    chosen(flow, s);
}

fn chosen(flow: &mut TextFlow<'_>, s: &DebugSnapshot) {
    let stable = s.resolution.stable.map(FrameRate::per_second);
    flow.line()
        .item(
            TEXT,
            format_args!("Display {}", Words(s.settings.display.id())),
        )
        .item(TEXT, format_args!("quality {}", s.settings.quality.id()))
        .item(
            TEXT,
            format_args!(
                "render {} ({})",
                s.settings.resolution.id(),
                Percent(s.resolution.scale)
            ),
        )
        .item(
            TEXT,
            format_args!("auto target {}", time(s.resolution.target_ms)),
        )
        .item(TEXT, format_args!("vsync {}", s.settings.vsync.id()))
        .item(TEXT, format_args!("limit {}", s.settings.limit.id()))
        .item(TEXT, format_args!("stable {}", Shown(&stable)))
        .item(TEXT, format_args!("format {}", s.settings.format.id()))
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
    let gpu = memory.map(|memory| Hundredths(mebibytes(memory.allocated_bytes)));
    let module = s.platform.module_memory();
    let module = module.map(|bytes| Hundredths(mebibytes(bytes)));
    flow.line()
        .item(TEXT, format_args!("Memory GPU {}", Quantity(gpu, " MiB")))
        .item(TEXT, format_args!("textures {}", Shown(&textures)))
        .item(TEXT, format_args!("module {}", Quantity(module, " MiB")));
}

fn audio(flow: &mut TextFlow<'_>, s: &DebugSnapshot) {
    flow.line()
        .item(
            TEXT,
            format_args!("Audio {}", Words(s.audio_output.state.id())),
        )
        .item(
            TEXT,
            format_args!("volume {}", Quantity(s.audio_volume_percent, "%")),
        );
    let mean = s.mean_load_percent().map(Hundredths);
    let peak = s.peak_load_percent().map(Hundredths);
    match &s.audio_rates {
        Ok(rates) => {
            let source = kilobits(rates.source_bits_per_second);
            let output = kilobits(rates.output_bits_per_second);
            flow.item(TEXT, format_args!("source {source:.0} kbit/s"))
                .item(TEXT, format_args!("output {output:.0} kbit/s"))
        }
        Err(cause) => flow.item(TEXT, format_args!("rate n/a ({})", Words(cause))),
    };
    flow.item(TEXT, format_args!("load {}", Quantity(mean, "%")))
        .item(TEXT, format_args!("peak {}", Quantity(peak, "%")))
        .item(TEXT, format_args!("latency {}", time(s.latency_ms())));
    let Ok(audio) = &s.audio else {
        return;
    };
    flow.line()
        .item(TEXT, format_args!("Seq {}", Shown(&audio.sseq_id)))
        .item(TEXT, format_args!("bank {}", Shown(&audio.sbnk_id)))
        .item(TEXT, format_args!("{} ch", audio.active_channels))
        .item(TEXT, format_args!("{} sequences", audio.sequence_players))
        .item(TEXT, format_args!("{} streams", audio.stream_players))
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
            .item(TEXT, format_args!("missing waves {}", audio.missing_waves))
            .item(TEXT, format_args!("lost notes {}", audio.lost_notes))
            .item(TEXT, format_args!("stolen voices {}", audio.stolen_voices));
    }
}

struct Percent(Measure<Scale>);

impl fmt::Display for Percent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Ok(scale) => f.write_str(scale.label()),
            Err(cause) => write!(f, "{}", Words(cause)),
        }
    }
}

struct Quantity<T>(Measure<T>, &'static str);

fn time(reading: Reading) -> Quantity<Hundredths> {
    Quantity(reading.map(Hundredths), " ms")
}

impl<T: fmt::Display> fmt::Display for Quantity<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(measure, unit) = self;
        write!(
            f,
            "{}{}",
            Shown(measure),
            measure.as_ref().map_or("", |_| *unit)
        )
    }
}
