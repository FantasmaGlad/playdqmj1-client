mod lifecycle;
mod state;

pub use state::{DisplayConfig, DisplayError, DisplayState, FIFO_ONLY};

use lifecycle::{configure, open_surface};

use playdqmj1_gfx::{
    AdapterSummary, FilterMode, GpuContext, MaskImage, ModelId, OverlayQuad, SurfaceCounters,
    TimingState, WindowSurface, present_mode_id,
};

use crate::device::{DeviceRecovery, open_device};
use crate::diagnostics::{GpuMemoryStats, GpuReport, Measure, Reading, cause};
use crate::layout::{Window, screen_layout};
use crate::model_catalog::LoadedModel;
use crate::output::{OutputMode, effective_quality, output_mode};
use crate::renderer::{EncodedFrame, FrameStats, Renderer, WindowFrame, timing_id};
use crate::scene::{Overlays, Scene};
use crate::settings::{DisplayMode, QualityPreset, Settings, VsyncMode};
use crate::supersampling::{Load, Supersampling};
use crate::windows::{SurfaceSource, WindowSlot, WindowState};

#[derive(Debug)]
pub struct Display {
    renderer: Option<Renderer>,
    device: DeviceRecovery,
    atlas: MaskImage,
    config: DisplayConfig,
    main: WindowSlot,
    secondary: WindowSlot,
    missing: Vec<ModelId>,
    events: Vec<String>,
    acquire_wait_ms: Option<f32>,
    measure_gpu: bool,
    output: Option<OutputMode>,
    supersampling: Supersampling,
    multisampling_reported: bool,
    drawn_triangles: Option<u32>,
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
            missing: Vec::new(),
            events,
            acquire_wait_ms: None,
            measure_gpu: false,
            output: None,
            supersampling: Supersampling::default(),
            multisampling_reported: false,
            drawn_triangles: None,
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

    pub const fn output(&self) -> Option<OutputMode> {
        self.output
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

    fn sync(&mut self, settings: Settings) {
        let unlocked = settings.vsync == VsyncMode::Unlocked;
        if unlocked != self.config.unlocked {
            self.set_unlocked(unlocked);
        }
        if settings.display != DisplayMode::DualWindow {
            self.secondary.detach();
        }
    }

    pub fn has_model(&self, id: ModelId) -> bool {
        self.renderer
            .as_ref()
            .is_some_and(|renderer| renderer.models().contains(id))
    }

    pub fn insert_model(&mut self, id: ModelId, model: &LoadedModel) {
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.insert_model(id, model);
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

    pub fn render(
        &mut self,
        scene: &Scene,
        settings: Settings,
        overlays: Overlays<'_>,
    ) -> FrameStats {
        self.sync(settings);
        let Some(mode) = self.choose_output(settings) else {
            return FrameStats::default();
        };
        let filter = match effective_quality(settings) {
            QualityPreset::Classic => FilterMode::NearestDs,
            QualityPreset::High => FilterMode::LinearSmooth,
            QualityPreset::Ultra => FilterMode::Detailed,
        };
        let timed = self.measure_gpu || self.supersampling.is_measuring();
        let mut missing = Vec::new();
        let Some(renderer) = self.renderer.as_mut() else {
            return FrameStats::default();
        };
        let mut encoded = renderer.begin(scene, filter, timed, &mut missing);
        self.report_missing(missing);
        let mut stats = FrameStats::default();
        for (window, overlay) in [
            (Window::Main, overlays.main),
            (Window::Secondary, overlays.secondary),
        ] {
            let drawn = self.draw_window(
                &mut encoded,
                scene,
                (settings.display, mode),
                window,
                overlay,
            );
            stats = stats.merged(drawn.unwrap_or_default());
        }
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.submit(encoded);
        }
        self.drawn_triangles = stats.scene.map(|scene| scene.triangles);
        stats
    }

    fn choose_output(&mut self, settings: Settings) -> Option<OutputMode> {
        let renderer = self.renderer.as_ref()?;
        let limits = renderer.limits();
        let quality = effective_quality(settings);
        let sizes = [self.main.size(), self.secondary.size()];
        let fits = sizes
            .into_iter()
            .flatten()
            .all(|size| limits.allows_supersampling(size));
        if quality == QualityPreset::Ultra && fits {
            let load = Load {
                sizes,
                triangles: self.drawn_triangles,
            };
            let timer = renderer.timer();
            self.supersampling
                .observe(load, timer.samples(), timer.last_ms());
        } else {
            self.supersampling.stop();
        }
        if quality == QualityPreset::Ultra && !limits.multisampling && !self.multisampling_reported
        {
            self.multisampling_reported = true;
            let format = renderer.format();
            self.events.push(format!(
                "ultra: no 4x multisampling on {format:?}, one sample per pixel"
            ));
        }
        let mode = output_mode(quality, limits, self.supersampling.is_on());
        self.output = Some(mode);
        Some(mode)
    }

    fn report_missing(&mut self, missing: Vec<ModelId>) {
        if missing != self.missing {
            self.events.extend(
                missing
                    .iter()
                    .map(|id| format!("model {} of rom {} is not loaded", id.index, id.rom)),
            );
            self.missing = missing;
        }
    }

    fn draw_window(
        &mut self,
        encoded: &mut EncodedFrame,
        scene: &Scene,
        (display, mode): (DisplayMode, OutputMode),
        window: Window,
        overlay: &[OverlayQuad],
    ) -> Option<FrameStats> {
        let slot = match window {
            Window::Main => &mut self.main,
            Window::Secondary => &mut self.secondary,
        };
        let surface = slot.surface_mut()?;
        let (width, height) = surface.size();
        let frame = WindowFrame {
            window,
            size: (width, height),
            scene,
            layout: screen_layout(display, window, width, height),
            mode,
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
        let surfaces = [self.main.surface(), self.secondary.surface()];
        let counters = surfaces
            .into_iter()
            .flatten()
            .fold(SurfaceCounters::default(), |acc, s| SurfaceCounters {
                skipped: acc.skipped + s.counters.skipped,
                reconfigured: acc.reconfigured + s.counters.reconfigured,
            });
        let (textures, allocated_bytes) = renderer.memory();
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
