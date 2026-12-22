use core::fmt;

use playdqmj1_gfx::{
    AdapterChoice, GpuContext, MaskImage, OverlayVertex, SurfaceCounters, Swapchain, WindowSurface,
};

use crate::diagnostics::{GpuMemoryStats, GpuReport};
use crate::layout::{Window, screen_layout};
use crate::renderer::{FrameStats, Renderer, ScreenView, TOOL_SCENE, WindowFrame};
use crate::session::Session;
use crate::settings::{DisplayMode, VsyncMode};
use crate::windows::{SurfaceSource, WindowSlot, WindowState};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayConfig {
    pub adapter: AdapterChoice,
    pub unlocked: bool,
}

#[derive(Debug)]
pub struct Display {
    pub renderer: Renderer,
    main: WindowSlot,
    secondary: WindowSlot,
    views: Vec<ScreenView>,
    unlocked: bool,
    scene_revision: Option<u32>,
    events: Vec<String>,
}

impl Display {
    pub async fn create(
        source: SurfaceSource,
        size: (u32, u32),
        config: DisplayConfig,
        atlas: &MaskImage,
    ) -> Result<Self, DisplayError> {
        let instance = GpuContext::new_instance();
        let swapchain = source.open(&instance)?;
        let request =
            GpuContext::request_adapter(instance, swapchain.window_surface(), config.adapter);
        let ctx = request
            .await
            .map_err(|err| DisplayError::Context(err.to_string()))?;
        let surface = configure(&ctx, swapchain, size, config.unlocked)?;
        let renderer = Renderer::new(ctx, surface.format(), atlas);
        let mut main = WindowSlot::default();
        main.attach(source, size, surface);
        Ok(Self {
            renderer,
            main,
            secondary: WindowSlot::default(),
            views: Vec::with_capacity(2),
            unlocked: config.unlocked,
            scene_revision: None,
            events: Vec::new(),
        })
    }

    pub fn attach(
        &mut self,
        window: Window,
        source: SurfaceSource,
        size: (u32, u32),
    ) -> Result<(), DisplayError> {
        let surface = open_surface(&self.renderer, &source, size, self.unlocked)?;
        self.slot_mut(window).attach(source, size, surface);
        Ok(())
    }

    pub fn detach(&mut self, window: Window) {
        self.slot_mut(window).detach();
    }

    pub fn window_state(&self, window: Window) -> WindowState {
        self.slot(window).state()
    }

    pub fn size(&self, window: Window) -> Option<(u32, u32)> {
        self.slot(window).size()
    }

    pub fn resize(&mut self, window: Window, width: u32, height: u32) {
        let slot = match window {
            Window::Main => &mut self.main,
            Window::Secondary => &mut self.secondary,
        };
        slot.resize(&self.renderer.ctx, width, height);
    }

    pub fn set_unlocked(&mut self, unlocked: bool) {
        self.unlocked = unlocked;
        let ctx = &self.renderer.ctx;
        for slot in [&mut self.main, &mut self.secondary] {
            if let Some(surface) = slot.surface_mut() {
                surface.set_unlocked(ctx, unlocked);
            }
        }
    }

    pub fn sync(&mut self, session: &Session) {
        let settings = session.settings();
        let unlocked = settings.vsync == VsyncMode::Unlocked;
        if unlocked != self.unlocked {
            self.set_unlocked(unlocked);
        }
        if settings.display != DisplayMode::DualWindow {
            self.secondary.detach();
        }
        let revision = session.scene_revision();
        if self.scene_revision != Some(revision) {
            self.renderer.set_model(session.model(), session.filter());
            self.scene_revision = Some(revision);
        }
    }

    pub fn acquire(&mut self, elapsed_ms: f32) {
        let (renderer, unlocked) = (&self.renderer, self.unlocked);
        for (window, slot) in [
            (Window::Main, &mut self.main),
            (Window::Secondary, &mut self.secondary),
        ] {
            slot.repair(window, elapsed_ms, &mut self.events, |source, size| {
                open_surface(renderer, source, size, unlocked)
            });
            slot.acquire(&renderer.ctx, window, &mut self.events);
        }
    }

    pub fn render(&mut self, session: &Session, overlay: &[OverlayVertex]) -> FrameStats {
        self.sync(session);
        let main = self.render_window(session, Window::Main, overlay);
        let secondary = self.render_window(session, Window::Secondary, &[]);
        main.unwrap_or_default()
            .merged(secondary.unwrap_or_default())
    }

    fn render_window(
        &mut self,
        session: &Session,
        window: Window,
        overlay: &[OverlayVertex],
    ) -> Option<FrameStats> {
        let slot = match window {
            Window::Main => &mut self.main,
            Window::Secondary => &mut self.secondary,
        };
        let surface = slot.surface_mut()?;
        let (width, height) = surface.size();
        let layout = screen_layout(session.settings().display, window, width, height);
        session
            .orbit
            .views(layout, session.alpha(), &mut self.views);
        if self.views.is_empty() && overlay.is_empty() {
            return None;
        }
        let frame = WindowFrame {
            views: &self.views,
            params: &TOOL_SCENE,
            overlay,
        };
        let stats = self
            .renderer
            .render(surface, &frame, window == Window::Main)?;
        slot.presented();
        Some(stats)
    }

    pub fn take_events(&mut self) -> Vec<String> {
        self.renderer.ctx.errors.drain(&mut self.events);
        core::mem::take(&mut self.events)
    }

    pub fn report(&self) -> GpuReport {
        let surfaces: Vec<&WindowSurface> = [self.main.surface(), self.secondary.surface()]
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

    const fn slot(&self, window: Window) -> &WindowSlot {
        match window {
            Window::Main => &self.main,
            Window::Secondary => &self.secondary,
        }
    }

    const fn slot_mut(&mut self, window: Window) -> &mut WindowSlot {
        match window {
            Window::Main => &mut self.main,
            Window::Secondary => &mut self.secondary,
        }
    }
}

fn configure(
    ctx: &GpuContext,
    swapchain: Box<dyn Swapchain>,
    size: (u32, u32),
    unlocked: bool,
) -> Result<WindowSurface, DisplayError> {
    WindowSurface::new(ctx, swapchain, size.0, size.1, unlocked).ok_or(DisplayError::Unsupported(
        "window surface exposes no usable format",
    ))
}

fn open_surface(
    renderer: &Renderer,
    source: &SurfaceSource,
    size: (u32, u32),
    unlocked: bool,
) -> Result<WindowSurface, DisplayError> {
    let ctx = &renderer.ctx;
    let swapchain = source.open(&ctx.instance)?;
    if let Some(surface) = swapchain.window_surface()
        && !ctx.adapter.is_surface_supported(surface)
    {
        return Err(DisplayError::Unsupported(
            "the active adapter cannot present to this window",
        ));
    }
    let surface = configure(ctx, swapchain, size, unlocked)?;
    if surface.format() != renderer.format() {
        return Err(DisplayError::Unsupported(
            "window surface format differs from the main surface",
        ));
    }
    Ok(surface)
}
