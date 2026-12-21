use playdqmj1_engine::diagnostics::{
    DebugSnapshot, MEMORY_NOT_SAMPLED, ONE_PERCENT_SAMPLES, cause,
};
use playdqmj1_engine::{PlatformReport, Session, VsyncMode};
use playdqmj1_gfx::MaskImage;
use playdqmj1_gfx::overlay::OverlayQuad;

use crate::chart::Charts;
use crate::chart::layout::ChartsLayout;
use crate::debug_f3::DebugFlags;
use crate::f3_panel::draw_panel;
use crate::font::FontAtlas;
use crate::menu::{EscMenu, MenuView};
use crate::menu_layout::MenuLayout;
use crate::painter::{Painter, pixels};

pub const REFRESH_MS: f32 = 200.0;
const CHART_STEP_BUCKETS: u64 = 2;
const SCALE_ROWS: u32 = 540;
const SCALE_WIDTH: u32 = 500;
const MIB: f32 = 1_048_576.0;

#[derive(Debug, Clone, Copy)]
struct SurfaceLayout {
    size: (u32, u32),
    charts: ChartsLayout,
    menu: MenuLayout,
}

impl SurfaceLayout {
    fn for_surface(size: (u32, u32)) -> Self {
        let scale = (size.1 / SCALE_ROWS).min(size.0 / SCALE_WIDTH);
        Self {
            size,
            charts: ChartsLayout::for_surface(size, pixels(scale).max(1)),
            menu: MenuLayout::for_surface(size),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct OverlayState<'a> {
    pub flags: DebugFlags,
    pub menu: &'a EscMenu,
    pub size: (u32, u32),
    pub elapsed_ms: f32,
}

#[derive(Debug)]
pub struct Overlay {
    painter: Painter,
    scratch: String,
    charts: Charts,
    layout: Option<SurfaceLayout>,
    stale: bool,
    since_refresh_ms: f32,
    text_quads: usize,
    charts_head: u64,
    display_period_ms: Option<f32>,
    cpu_scope: &'static str,
}

impl Overlay {
    pub fn new() -> Self {
        Self {
            painter: Painter::new(FontAtlas::embedded()),
            scratch: String::new(),
            charts: Charts::default(),
            layout: None,
            stale: true,
            since_refresh_ms: 0.0,
            text_quads: 0,
            charts_head: 0,
            display_period_ms: None,
            cpu_scope: "",
        }
    }

    pub const fn atlas(&self) -> &MaskImage {
        self.painter.atlas().image()
    }

    pub fn quads(&self) -> &[OverlayQuad] {
        self.painter.quads()
    }

    pub const fn invalidate(&mut self) {
        self.stale = true;
    }

    pub fn prepare(
        &mut self,
        session: &mut Session,
        state: OverlayState<'_>,
        platform: impl FnOnce() -> PlatformReport,
    ) {
        if !state.flags.visible && !state.menu.open {
            self.close(session);
            return;
        }
        let layout = self.layout_for(state.size);
        self.since_refresh_ms += state.elapsed_ms;
        let refresh = self.stale || self.since_refresh_ms >= REFRESH_MS;
        let graphs = state.flags.visible && state.flags.show_graphs;
        if refresh {
            self.stale = false;
            self.since_refresh_ms = 0.0;
            self.refresh_text(session, state.flags, &layout, platform());
        } else if !graphs || session.history.head() - self.charts_head < CHART_STEP_BUCKETS {
            return;
        }
        self.painter.truncate(self.text_quads);
        if graphs {
            self.charts_head = session.history.head();
            let period = self.display_period_ms;
            self.charts
                .draw(&mut self.painter, &session.history, period, &layout.charts);
        }
        if state.menu.open {
            let view = menu_view(session, self.cpu_scope);
            state.menu.draw(&mut self.painter, view, &layout.menu);
        }
    }

    fn close(&mut self, session: &mut Session) {
        self.painter.truncate(0);
        self.stale = true;
        session.readings.module_memory_mib = MEMORY_NOT_SAMPLED;
        session.readings.gpu_memory_mib = MEMORY_NOT_SAMPLED;
    }

    fn refresh_text(
        &mut self,
        session: &mut Session,
        flags: DebugFlags,
        layout: &SurfaceLayout,
        report: PlatformReport,
    ) {
        self.painter.truncate(0);
        self.cpu_scope = report.cpu_scope;
        sample_memory(session, &report);
        if flags.visible {
            let snapshot = session.snapshot(report);
            self.display_period_ms = display_period(&snapshot);
            self.painter.scale = layout.charts.scale;
            let height = if flags.show_graphs {
                layout.charts.top
            } else {
                pixels(layout.size.1)
            };
            draw_panel(
                &mut self.painter,
                &mut self.scratch,
                &snapshot,
                &session.log,
                (layout.charts.width, height),
            );
        }
        self.text_quads = self.painter.quads().len();
    }

    fn layout_for(&mut self, size: (u32, u32)) -> SurfaceLayout {
        match self.layout {
            Some(layout) if layout.size == size => layout,
            _ => {
                let layout = SurfaceLayout::for_surface(size);
                self.layout = Some(layout);
                self.stale = true;
                layout
            }
        }
    }
}

impl Default for Overlay {
    fn default() -> Self {
        Self::new()
    }
}

fn menu_view<'a>(session: &'a Session, cpu_scope: &'static str) -> MenuView<'a> {
    MenuView {
        settings: *session.settings(),
        costs: &session.costs,
        cpu_scope,
        model: session.model_summary().map(|m| m.label.as_str()),
        music: session
            .sequence_index()
            .and_then(|index| session.sequences().get(index))
            .map(|(_, name)| name.as_str()),
    }
}

fn sample_memory(session: &mut Session, report: &PlatformReport) {
    let mebibytes = |bytes: u64| bytes as f32 / MIB;
    let gpu = report.gpu.as_ref().map(|gpu| gpu.memory.allocated_bytes);
    session.readings.module_memory_mib = report.module_memory().map(mebibytes);
    session.readings.gpu_memory_mib = gpu.map(mebibytes).ok_or(cause::NO_SURFACE);
}

fn display_period(snapshot: &DebugSnapshot) -> Option<f32> {
    let stats = snapshot.fps.ok()?;
    let locked = snapshot.vsync_mode == VsyncMode::Auto.id();
    (locked && stats.samples >= ONE_PERCENT_SAMPLES).then_some(stats.median_ms)
}
