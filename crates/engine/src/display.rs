use core::fmt;

use playdqmj1_gfx::{
    GpuContext, MaskImage, OverlayVertex, SurfaceCounters, SurfaceError, WindowSurface, wgpu,
};

use crate::diagnostics::{GpuMemoryStats, GpuReport};
use crate::layout::{Window, screen_layout};
use crate::renderer::{FrameStats, Renderer, ScreenView, TOOL_SCENE, WindowFrame};
use crate::session::Session;
use crate::settings::{DisplayMode, VsyncMode};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplayError {
    Surface(String),
    Context(String),
    Unsupported(&'static str),
}

impl fmt::Display for DisplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Surface(err) => write!(f, "surface creation failed: {err}"),
            Self::Context(err) => write!(f, "{err}"),
            Self::Unsupported(what) => f.write_str(what),
        }
    }
}

impl core::error::Error for DisplayError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DisplayFrame {
    pub stats: FrameStats,
    pub lost: Option<Window>,
}

#[derive(Debug)]
pub struct Display {
    pub renderer: Renderer,
    main: Option<WindowSurface>,
    secondary: Option<WindowSurface>,
    views: Vec<ScreenView>,
    unlocked: bool,
    scene_revision: Option<u32>,
    events: Vec<String>,
}

impl Display {
    pub async fn create(
        instance: wgpu::Instance,
        surface: wgpu::Surface<'static>,
        size: (u32, u32),
        unlocked: bool,
        atlas: &MaskImage,
    ) -> Result<Self, DisplayError> {
        let ctx = GpuContext::request(instance, Some(&surface))
            .await
            .map_err(|err| DisplayError::Context(err.to_string()))?;
        let main = WindowSurface::new(&ctx, surface, size.0, size.1, unlocked).ok_or(
            DisplayError::Unsupported("surface exposes no usable format"),
        )?;
        let renderer = Renderer::new(ctx, main.format(), atlas);
        Ok(Self {
            renderer,
            main: Some(main),
            secondary: None,
            views: Vec::with_capacity(2),
            unlocked,
            scene_revision: None,
            events: Vec::new(),
        })
    }

    pub fn attach(
        &mut self,
        window: Window,
        surface: wgpu::Surface<'static>,
        size: (u32, u32),
    ) -> Result<(), DisplayError> {
        let ctx = &self.renderer.ctx;
        if !ctx.adapter.is_surface_supported(&surface) {
            return Err(DisplayError::Unsupported(
                "the active adapter cannot present to this window",
            ));
        }
        let attached = WindowSurface::new(ctx, surface, size.0, size.1, self.unlocked).ok_or(
            DisplayError::Unsupported("window surface exposes no usable format"),
        )?;
        if attached.format() != self.renderer.format() {
            return Err(DisplayError::Unsupported(
                "window surface format differs from the main surface",
            ));
        }
        *self.slot(window) = Some(attached);
        Ok(())
    }

    pub fn detach(&mut self, window: Window) {
        *self.slot(window) = None;
    }

    pub const fn has(&self, window: Window) -> bool {
        match window {
            Window::Main => self.main.is_some(),
            Window::Secondary => self.secondary.is_some(),
        }
    }

    pub fn size(&self, window: Window) -> Option<(u32, u32)> {
        match window {
            Window::Main => self.main.as_ref(),
            Window::Secondary => self.secondary.as_ref(),
        }
        .map(WindowSurface::size)
    }

    pub fn resize(&mut self, window: Window, width: u32, height: u32) {
        let ctx = &self.renderer.ctx;
        let slot = match window {
            Window::Main => self.main.as_mut(),
            Window::Secondary => self.secondary.as_mut(),
        };
        if let Some(surface) = slot {
            surface.resize(ctx, width, height);
        }
    }

    pub fn set_unlocked(&mut self, unlocked: bool) {
        self.unlocked = unlocked;
        let ctx = &self.renderer.ctx;
        for surface in [self.main.as_mut(), self.secondary.as_mut()]
            .into_iter()
            .flatten()
        {
            surface.set_unlocked(ctx, unlocked);
        }
    }

    pub fn sync(&mut self, session: &Session) {
        let settings = session.settings();
        let unlocked = settings.vsync == VsyncMode::Unlocked;
        if unlocked != self.unlocked {
            self.set_unlocked(unlocked);
        }
        if settings.display != DisplayMode::DualWindow {
            self.secondary = None;
        }
        let revision = session.scene_revision();
        if self.scene_revision != Some(revision) {
            self.renderer.set_model(session.model(), session.filter());
            self.scene_revision = Some(revision);
        }
    }

    pub fn render(
        &mut self,
        session: &Session,
        overlay: &[OverlayVertex],
    ) -> Result<DisplayFrame, SurfaceError> {
        self.sync(session);
        let mut frame = DisplayFrame::default();
        for (window, overlay) in [(Window::Main, overlay), (Window::Secondary, &[][..])] {
            match self.render_window(session, window, overlay) {
                Ok(stats) => frame.stats = frame.stats.merged(stats.unwrap_or_default()),
                Err(SurfaceError::Lost) => {
                    self.detach(window);
                    frame.lost = Some(window);
                }
                Err(err) => return Err(err),
            }
        }
        Ok(frame)
    }

    fn render_window(
        &mut self,
        session: &Session,
        window: Window,
        overlay: &[OverlayVertex],
    ) -> Result<Option<FrameStats>, SurfaceError> {
        let surface = match window {
            Window::Main => self.main.as_mut(),
            Window::Secondary => self.secondary.as_mut(),
        };
        let Some(surface) = surface else {
            return Ok(None);
        };
        let (width, height) = surface.size();
        let layout = screen_layout(session.settings().display, window, width, height);
        session
            .orbit
            .views(layout, session.alpha(), &mut self.views);
        if self.views.is_empty() && overlay.is_empty() {
            return Ok(None);
        }
        let frame = WindowFrame {
            views: &self.views,
            params: &TOOL_SCENE,
            overlay,
        };
        self.renderer
            .render(surface, &frame, window == Window::Main)
    }

    pub fn take_events(&mut self) -> Vec<String> {
        self.renderer.ctx.errors.drain(&mut self.events);
        core::mem::take(&mut self.events)
    }

    pub fn report(&self) -> GpuReport {
        let surfaces: Vec<&WindowSurface> = [self.main.as_ref(), self.secondary.as_ref()]
            .into_iter()
            .flatten()
            .collect();
        let counters = surfaces
            .iter()
            .fold(SurfaceCounters::default(), |acc, s| SurfaceCounters {
                skipped: acc.skipped + s.counters.skipped,
                reconfigured: acc.reconfigured + s.counters.reconfigured,
            });
        let (textures, allocated_bytes) = self.renderer.memory(&surfaces);
        let summary = &self.renderer.ctx.summary;
        GpuReport {
            backend: summary.backend.clone(),
            adapter: summary.name.clone(),
            gpu_ms: self.renderer.gpu_ms(),
            timing: self.renderer.timing_state().id(),
            memory: GpuMemoryStats {
                textures,
                allocated_bytes,
            },
            counters,
        }
    }

    const fn slot(&mut self, window: Window) -> &mut Option<WindowSurface> {
        match window {
            Window::Main => &mut self.main,
            Window::Secondary => &mut self.secondary,
        }
    }
}
