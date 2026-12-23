use playdqmj1_engine::diagnostics::{NOT_SAMPLED, cause, mebibytes};
use playdqmj1_engine::{PlatformReport, RomStage, Session};
use playdqmj1_gfx::MaskImage;
use playdqmj1_gfx::overlay::OverlayQuad;

use crate::chart::Charts;
use crate::chart::layout::ChartsLayout;
use crate::chart::reference::FrameReference;
use crate::debug_f3::DebugFlags;
use crate::f3_panel::{MARGIN, draw_panel};
use crate::font::FontAtlas;
use crate::home::{self, HomeHost, HomeView};
use crate::menu::{EscMenu, MenuView};
use crate::menu_layout::{MenuLayout, least_target};
use crate::menu_pointer::MenuTarget;
use crate::menu_word::MenuWord;
use crate::painter::{Painter, Rect, pixels};
use crate::palette::{PANEL, TEXT};
use crate::panel_grid::{PanelGrid, ROWS_PER_SCALE};

pub const REFRESH_MS: f32 = 200.0;
pub const BANNER_MS: f32 = 5_000.0;
const CHART_STEP_BUCKETS: u64 = 2;
const SCALE_WIDTH: u32 = 500;

#[derive(Debug, Clone, Copy)]
struct SurfaceLayout {
    size: (u32, u32),
    target: i32,
    charts: ChartsLayout,
    menu: MenuLayout,
    home: PanelGrid,
    word: MenuWord,
}

impl SurfaceLayout {
    fn for_surface(size: (u32, u32), target: i32) -> Self {
        let scale = (size.1 / ROWS_PER_SCALE).min(size.0 / SCALE_WIDTH);
        let scale = pixels(scale).max(1);
        let charts = ChartsLayout::for_surface(size, scale);
        Self {
            size,
            target,
            charts,
            menu: MenuLayout::with_targets(size, target),
            home: home::layout(size),
            word: MenuWord::for_surface(size, target, charts.width, scale),
        }
    }

    fn panel_height(&self, graphs: bool) -> i32 {
        if graphs {
            self.charts.top
        } else {
            pixels(self.size.1)
        }
    }

    fn word_zone(&self, graphs: bool, home: bool) -> Rect {
        let floor = self.panel_height(graphs);
        let panel = self.home.panel;
        if home && !self.word.is_clear_of(panel, floor) {
            return self.word.above(floor.min(panel.y));
        }
        self.word.above(floor)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct OverlayState<'a> {
    pub flags: DebugFlags,
    pub menu: &'a EscMenu,
    pub host: HomeHost,
    pub takes_drops: bool,
    pub size: (u32, u32),
    pub dpi_scale: f32,
    pub elapsed_ms: f32,
    pub shows_word: bool,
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
    period: Option<FrameReference>,
    unlocked_gap: Option<&'static str>,
    log_revision: u64,
    banner_ms: f32,
    home: bool,
    word: Option<Rect>,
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
            period: None,
            unlocked_gap: None,
            log_revision: 0,
            banner_ms: 0.0,
            home: false,
            word: None,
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
        let home = HomeView::is_shown(session, state.menu, state.host);
        self.stale |= home != self.home;
        self.home = home;
        let banner = self.follow_log(session, state) && !state.flags.visible;
        let open = state.flags.visible || state.menu.open;
        if !open {
            forget_platform(session);
        }
        let is_empty = state.size.0 == 0 || state.size.1 == 0;
        if is_empty || !(open || banner || home || state.shows_word) {
            self.painter.truncate(0);
            self.stale = true;
            self.word = None;
            return;
        }
        let layout = self.layout_for(state.size, state.dpi_scale);
        let graphs = state.flags.visible && state.flags.show_graphs;
        self.stale |= state.shows_word != self.word.is_some();
        self.since_refresh_ms += state.elapsed_ms;
        let refresh = self.stale || self.since_refresh_ms >= REFRESH_MS;
        if refresh {
            self.stale = false;
            self.since_refresh_ms = 0.0;
            self.painter.truncate(0);
            self.word = state.shows_word.then(|| layout.word_zone(graphs, home));
            if home {
                HomeView::of(session, state.takes_drops).draw(&mut self.painter, &layout.home);
            }
            if banner {
                self.draw_banner(session, &layout);
            }
            if open {
                self.refresh_text(session, state.flags, &layout, platform());
            }
            if let Some(zone) = self.word {
                layout.word.draw(&mut self.painter, zone);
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
            self.charts.draw(
                &mut self.painter,
                &session.history,
                self.period,
                &layout.charts,
            );
        }
        if state.menu.open {
            let view = self.menu_view(session);
            state.menu.draw(&mut self.painter, view, &layout.menu);
        }
    }

    fn menu_view<'a>(&self, session: &'a Session) -> MenuView<'a> {
        MenuView {
            settings: *session.settings(),
            costs: &session.costs,
            periods: &session.periods,
            resolution: &session.resolution,
            rate: session.frame_times.mean_rate(),
            picture: session.drawn_picture().ok(),
            unlocked_gap: self.unlocked_gap,
            rom: session.rom_title(),
            model: session.model_summary().map(|m| m.label.as_str()),
            music: session
                .sequence_index()
                .and_then(|index| session.sequences().get(index))
                .map(|(_, name)| name.as_str()),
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
            && (self.home || state.host == HomeHost::Page)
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
        self.unlocked_gap = report.unlocked_mode.err();
        sample_platform(session, &report);
        if flags.visible {
            let snapshot = session.snapshot(report);
            self.period = FrameReference::of(&snapshot);
            self.painter.scale = layout.charts.scale;
            let height = layout.panel_height(flags.show_graphs);
            let height = self
                .word
                .map_or(height, |zone| layout.word.text_height(zone, height));
            draw_panel(
                &mut self.painter,
                &mut self.scratch,
                &snapshot,
                &session.log,
                (layout.charts.width, height),
            );
        }
    }

    pub const fn word(&self) -> Option<Rect> {
        self.word
    }

    pub fn menu_target(&self, session: &Session, menu: &EscMenu) -> Option<MenuTarget> {
        let layout = self.menu_layout().filter(|_| menu.open)?;
        let (target, _) = menu.aimed(self.menu_view(session), layout)?;
        Some(target)
    }

    pub fn menu_layout(&self) -> Option<&MenuLayout> {
        self.layout.as_ref().map(|layout| &layout.menu)
    }

    fn layout_for(&mut self, size: (u32, u32), dpi_scale: f32) -> SurfaceLayout {
        let target = least_target(dpi_scale);
        match self.layout {
            Some(layout) if (layout.size, layout.target) == (size, target) => layout,
            _ => {
                let layout = SurfaceLayout::for_surface(size, target);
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

const fn forget_platform(session: &mut Session) {
    session.readings.module_memory_mib = NOT_SAMPLED;
    session.readings.gpu_memory_mib = NOT_SAMPLED;
    session.readings.refresh_hz = NOT_SAMPLED;
}

fn sample_platform(session: &mut Session, report: &PlatformReport) {
    let gpu = report.gpu.as_ref().map(|gpu| gpu.memory.allocated_bytes);
    session.readings.module_memory_mib = report.module_memory().map(mebibytes);
    session.readings.gpu_memory_mib = gpu.map(mebibytes).ok_or(cause::NO_SURFACE);
    session.readings.refresh_hz = report.refresh_hz();
}
