use core::fmt;

use playdqmj1_gfx::{
    AdapterChoice, AdapterSummary, GpuContext, MaskImage, OverlayVertex, SurfaceCounters,
    Swapchain, TimingState, WindowSurface, present_mode_id,
};

use crate::device::{DeviceRecovery, OpenedDevice, open_device};
use crate::diagnostics::{GpuMemoryStats, GpuReport, Measure, Reading, cause};
use crate::layout::{Window, screen_layout};
use crate::renderer::{
    EncodedFrame, FrameStats, Renderer, ScreenView, TOOL_SCENE, WindowFrame, timing_id,
};
use crate::session::Session;
use crate::settings::{DisplayMode, VsyncMode};
use crate::windows::{SurfaceSource, WindowSlot, WindowState};

pub const FIFO_ONLY: &str = "fifo_only";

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayState {
    Ready,
    DeviceRecovering,
    DeviceAbandoned,
}

impl DisplayState {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::DeviceRecovering => "device_recovering",
            Self::DeviceAbandoned => "device_abandoned",
        }
    }
}

#[derive(Debug)]
pub struct Display {
    renderer: Option<Renderer>,
    device: DeviceRecovery,
    atlas: MaskImage,
    config: DisplayConfig,
    main: WindowSlot,
    secondary: WindowSlot,
    views: Vec<ScreenView>,
    scene_revision: Option<u32>,
    events: Vec<String>,
    acquire_wait_ms: Option<f32>,
    measure_gpu: bool,
}

impl Display {
    pub async fn create(
        source: SurfaceSource,
        size: (u32, u32),
        config: DisplayConfig,
        atlas: &MaskImage,
    ) -> Result<Self, DisplayError> {
        let opened = open_device(source.clone(), config.adapter).await?;
        let surface = configure(&opened.ctx, opened.swapchain, size, config.unlocked)?;
        let renderer = Renderer::new(opened.ctx, surface.format(), atlas);
        let events = surface.format_note().into_iter().collect();
        let mut main = WindowSlot::default();
        main.attach(source, size, surface);
        Ok(Self {
            renderer: Some(renderer),
            device: DeviceRecovery::default(),
            atlas: atlas.clone(),
            config,
            main,
            secondary: WindowSlot::default(),
            views: Vec::with_capacity(2),
            scene_revision: None,
            events,
            acquire_wait_ms: None,
            measure_gpu: false,
        })
    }

    pub const fn state(&self) -> DisplayState {
        if self.renderer.is_some() {
            DisplayState::Ready
        } else if self.device.is_exhausted() {
            DisplayState::DeviceAbandoned
        } else {
            DisplayState::DeviceRecovering
        }
    }

    pub fn adapter(&self) -> Option<&AdapterSummary> {
        self.context().map(|ctx| &ctx.summary)
    }

    pub fn context(&self) -> Option<&GpuContext> {
        self.renderer.as_ref().map(|renderer| &renderer.ctx)
    }

    pub fn present_mode(&self) -> Measure<&'static str> {
        let surface = self.main.surface().ok_or(cause::NO_SURFACE)?;
        Ok(present_mode_id(surface.present_mode()))
    }

    pub fn unlocked_mode(&self) -> Measure<&'static str> {
        let surface = self.main.surface().ok_or(cause::NO_SURFACE)?;
        surface
            .unlocked_mode()
            .map(present_mode_id)
            .ok_or(FIFO_ONLY)
    }

    pub fn gpu_ms(&self) -> Reading {
        let renderer = self.renderer.as_ref().ok_or(cause::NO_SURFACE)?;
        let timer = renderer.timer();
        timer.last_ms().ok_or(timing_id(timer.state()))
    }

    pub fn gpu_timing(&self) -> Option<TimingState> {
        self.renderer
            .as_ref()
            .map(|renderer| renderer.timer().state())
    }

    pub fn gpu_samples(&self) -> u64 {
        let renderer = self.renderer.as_ref();
        renderer.map_or(0, |renderer| renderer.timer().samples())
    }

    pub const fn measure_gpu(&mut self, wanted: bool) {
        self.measure_gpu = wanted;
    }

    pub fn attach(
        &mut self,
        window: Window,
        source: SurfaceSource,
        size: (u32, u32),
    ) -> Result<(), DisplayError> {
        let renderer = self
            .renderer
            .as_ref()
            .ok_or(DisplayError::Unsupported("the gpu device is lost"))?;
        let surface = open_surface(renderer, &source, size, self.config.unlocked)?;
        self.events.extend(surface.format_note());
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
        if self.device.is_exhausted() {
            self.device.reset();
        }
        let ctx = self.renderer.as_ref().map(|renderer| &renderer.ctx);
        let slot = match window {
            Window::Main => &mut self.main,
            Window::Secondary => &mut self.secondary,
        };
        slot.resize(ctx, width, height);
    }

    pub fn set_unlocked(&mut self, unlocked: bool) {
        self.config.unlocked = unlocked;
        let Some(renderer) = self.renderer.as_ref() else {
            return;
        };
        for slot in [&mut self.main, &mut self.secondary] {
            if let Some(surface) = slot.surface_mut() {
                surface.set_unlocked(&renderer.ctx, unlocked);
            }
        }
    }

    pub fn sync(&mut self, session: &Session) {
        let settings = session.settings();
        let unlocked = settings.vsync == VsyncMode::Unlocked;
        if unlocked != self.config.unlocked {
            self.set_unlocked(unlocked);
        }
        if settings.display != DisplayMode::DualWindow {
            self.secondary.detach();
        }
        let revision = session.scene_revision();
        if self.scene_revision != Some(revision)
            && let Some(renderer) = self.renderer.as_mut()
        {
            renderer.set_model(session.model(), session.filter());
            self.scene_revision = Some(revision);
        }
    }

    pub fn acquire_timed(&mut self, elapsed_ms: f32, now_ms: impl Fn() -> f64) {
        let start = now_ms();
        self.acquire(elapsed_ms);
        self.acquire_wait_ms = Some((now_ms() - start) as f32);
    }

    pub const fn acquire_wait_ms(&self) -> Option<f32> {
        self.acquire_wait_ms
    }

    pub fn has_frame(&self) -> bool {
        [&self.main, &self.secondary]
            .into_iter()
            .filter_map(WindowSlot::surface)
            .any(WindowSurface::has_frame)
    }

    pub fn acquire(&mut self, elapsed_ms: f32) {
        self.watch_device(elapsed_ms);
        let Some(renderer) = self.renderer.as_ref() else {
            return;
        };
        let unlocked = self.config.unlocked;
        for (window, slot) in [
            (Window::Main, &mut self.main),
            (Window::Secondary, &mut self.secondary),
        ] {
            slot.repair(window, elapsed_ms, &mut self.events, |source, size| {
                open_surface(renderer, source, size, unlocked)
            });
            slot.acquire(&renderer.ctx, window, elapsed_ms, &mut self.events);
        }
    }

    fn watch_device(&mut self, elapsed_ms: f32) {
        if self
            .renderer
            .as_ref()
            .is_some_and(|renderer| renderer.ctx.poll_lost())
        {
            self.drop_device();
        }
        if self.renderer.is_some() {
            return;
        }
        let (main, adapter) = (&self.main, self.config.adapter);
        let opened = self.device.progress(elapsed_ms, || {
            let source = main.source()?.clone();
            Some(Box::pin(open_device(source, adapter)))
        });
        match opened.map(|result| result.and_then(|opened| self.install(opened))) {
            None => {}
            Some(Ok(())) => self.events.push(String::from("gpu device restored")),
            Some(Err(err)) => self.fail_device(&err.to_string()),
        }
    }

    fn drop_device(&mut self) {
        self.main.suspend();
        self.secondary.suspend();
        if let Some(renderer) = self.renderer.take() {
            renderer.ctx.errors.drain(&mut self.events);
        }
        self.scene_revision = None;
        self.fail_device("lost");
    }

    fn fail_device(&mut self, cause: &str) {
        self.device.fail();
        let next = if self.device.is_exhausted() {
            "abandoned until a window is resized"
        } else {
            "retrying"
        };
        self.events.push(format!("gpu device: {cause}, {next}"));
    }

    fn install(&mut self, opened: OpenedDevice) -> Result<(), DisplayError> {
        let size = self.main.size().unwrap_or_default();
        let surface = configure(&opened.ctx, opened.swapchain, size, self.config.unlocked)?;
        self.renderer = Some(Renderer::new(opened.ctx, surface.format(), &self.atlas));
        self.events.extend(surface.format_note());
        self.main.restore(surface);
        Ok(())
    }

    pub fn render(&mut self, session: &Session, overlay: &[OverlayVertex]) -> FrameStats {
        self.sync(session);
        let Some(renderer) = self.renderer.as_mut() else {
            return FrameStats::default();
        };
        let mut encoded = renderer.begin(self.measure_gpu);
        let main = self.draw_window(&mut encoded, session, Window::Main, overlay);
        let secondary = self.draw_window(&mut encoded, session, Window::Secondary, &[]);
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.submit(encoded);
        }
        main.unwrap_or_default()
            .merged(secondary.unwrap_or_default())
    }

    fn draw_window(
        &mut self,
        encoded: &mut EncodedFrame,
        session: &Session,
        window: Window,
        overlay: &[OverlayVertex],
    ) -> Option<FrameStats> {
        let (slot, first_slot) = match window {
            Window::Main => (&mut self.main, 0),
            Window::Secondary => (&mut self.secondary, 2),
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
            first_slot,
            overlay,
        };
        let stats = self.renderer.as_mut()?.draw(encoded, surface, &frame)?;
        slot.presented();
        self.device.reset();
        Some(stats)
    }

    pub fn take_events(&mut self) -> Vec<String> {
        if let Some(renderer) = self.renderer.as_ref() {
            renderer.ctx.errors.drain(&mut self.events);
        }
        core::mem::take(&mut self.events)
    }

    pub fn report(&self) -> Option<GpuReport> {
        let renderer = self.renderer.as_ref()?;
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
        let (textures, allocated_bytes) = renderer.memory(&surfaces);
        let summary = &renderer.ctx.summary;
        Some(GpuReport {
            backend: summary.backend.clone(),
            adapter: summary.name.clone(),
            gpu_ms: renderer.timer().last_ms(),
            timing: timing_id(renderer.timer().state()),
            memory: GpuMemoryStats {
                textures,
                allocated_bytes,
            },
            counters,
        })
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
    WindowSurface::new(ctx, swapchain, size.0, size.1, unlocked).map_err(DisplayError::Surface)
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
