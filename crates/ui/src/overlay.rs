use playdqmj1_engine::diagnostics::{
    DebugSnapshot, MEMORY_NOT_SAMPLED, ONE_PERCENT_SAMPLES, cause,
};
use playdqmj1_engine::{PlatformReport, RomStage, Session, VsyncMode};
use playdqmj1_gfx::MaskImage;
use playdqmj1_gfx::overlay::OverlayQuad;

use crate::chart::Charts;
use crate::chart::layout::ChartsLayout;
use crate::debug_f3::DebugFlags;
use crate::f3_panel::{MARGIN, draw_panel};
use crate::font::FontAtlas;
use crate::home::{self, HomeView};
use crate::menu::{EscMenu, MenuView};
use crate::menu_layout::MenuLayout;
use crate::painter::{Painter, Rect, pixels};
use crate::palette::{PANEL, TEXT};
use crate::panel_grid::PanelGrid;

pub const REFRESH_MS: f32 = 200.0;
pub const BANNER_MS: f32 = 5_000.0;
const CHART_STEP_BUCKETS: u64 = 2;
const SCALE_ROWS: u32 = 540;
const SCALE_WIDTH: u32 = 500;
const MIB: f32 = 1_048_576.0;

#[derive(Debug, Clone, Copy)]
struct SurfaceLayout {
    size: (u32, u32),
    charts: ChartsLayout,
    menu: MenuLayout,
    home: PanelGrid,
}

impl SurfaceLayout {
    fn for_surface(size: (u32, u32)) -> Self {
        let scale = (size.1 / SCALE_ROWS).min(size.0 / SCALE_WIDTH);
        Self {
            size,
            charts: ChartsLayout::for_surface(size, pixels(scale).max(1)),
            menu: MenuLayout::for_surface(size),
            home: home::layout(size),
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
    log_revision: u64,
    banner_ms: f32,
    home: bool,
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
            log_revision: 0,
            banner_ms: 0.0,
            home: false,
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
        let home = HomeView::is_shown(session, state.menu);
        self.stale |= home != self.home;
        self.home = home;
        let banner = self.follow_log(session, state) && !state.flags.visible;
        let open = state.flags.visible || state.menu.open;
        if !open {
            forget_memory(session);
        }
        if !open && !banner && !home {
            self.painter.truncate(0);
            self.stale = true;
            return;
        }
        let layout = self.layout_for(state.size);
        self.since_refresh_ms += state.elapsed_ms;
        let refresh = self.stale || self.since_refresh_ms >= REFRESH_MS;
        let graphs = state.flags.visible && state.flags.show_graphs;
        if refresh {
            self.stale = false;
            self.since_refresh_ms = 0.0;
            self.painter.truncate(0);
            if home {
                HomeView::of(session).draw(&mut self.painter, &layout.home);
            }
            if banner {
                self.draw_banner(session, &layout);
            }
            if open {
                self.refresh_text(session, state.flags, &layout, platform());
            }
            self.text_quads = self.painter.quads().len();
        } else if !graphs || session.history.head() - self.charts_head < CHART_STEP_BUCKETS {
            return;
        }
        self.painter.truncate(self.text_quads);
        self.draw_live(session, state, graphs, &layout);
    }

    fn draw_live(
        &mut self,
        session: &Session,
        state: OverlayState<'_>,
        graphs: bool,
        layout: &SurfaceLayout,
    ) {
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

    fn follow_log(&mut self, session: &Session, state: OverlayState<'_>) -> bool {
        let shown = self.banner_ms > 0.0;
        self.banner_ms = (self.banner_ms - state.elapsed_ms).max(0.0);
        if session.log.revision() != self.log_revision {
            self.log_revision = session.log.revision();
            self.banner_ms = BANNER_MS;
            self.stale |= !state.flags.visible;
        }
        if let RomStage::Refused(reason) = session.rom_stage()
            && self.home
            && session.log.lines().next_back() == Some(reason)
        {
            self.banner_ms = 0.0;
        }
        let banner = self.banner_ms > 0.0 && !session.log.is_empty();
        self.stale |= banner != shown && !state.flags.visible;
        banner
    }

    fn draw_banner(&mut self, session: &Session, layout: &SurfaceLayout) {
        let Some(message) = session.log.lines().next_back() else {
            return;
        };
        self.painter.scale = layout.charts.scale;
        let margin = MARGIN * layout.charts.scale;
        let panel = Rect {
            x: 0,
            y: 0,
            width: layout.charts.width,
            height: self.painter.line_height() + margin * 2,
        };
        self.painter.rect(panel, PANEL);
        let columns = (panel.width - margin * 2) / self.painter.advance();
        self.painter.print(
            (margin, margin),
            usize::try_from(columns).unwrap_or(0),
            TEXT,
            format_args!("{message}"),
        );
    }

    fn refresh_text(
        &mut self,
        session: &mut Session,
        flags: DebugFlags,
        layout: &SurfaceLayout,
        report: PlatformReport,
    ) {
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
        rom: session.rom_title(),
        model: session.model_summary().map(|m| m.label.as_str()),
        music: session
            .sequence_index()
            .and_then(|index| session.sequences().get(index))
            .map(|(_, name)| name.as_str()),
    }
}

fn forget_memory(session: &mut Session) {
    session.readings.module_memory_mib = MEMORY_NOT_SAMPLED;
    session.readings.gpu_memory_mib = MEMORY_NOT_SAMPLED;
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
