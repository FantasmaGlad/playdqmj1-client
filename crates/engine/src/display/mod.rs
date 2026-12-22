mod comparison;
mod lifecycle;
mod presentation;
mod state;

pub use state::{DisplayConfig, DisplayError, DisplayState, FIFO_ONLY};

use comparison::Comparisons;
use lifecycle::{configure, open_window};

use playdqmj1_gfx::{
    AdapterSummary, FilterMode, GpuContext, MaskImage, ModelId, OverlayQuad, SurfaceCounters,
    SwapchainFrame, TimingState, present_mode_id,
};

use crate::device::{DeviceRecovery, open_device};
use crate::diagnostics::{GpuMemoryStats, GpuReport, Measure, Reading, cause};
use crate::format::PictureFormat;
use crate::layout::{Window, screen_layout};
use crate::model_catalog::LoadedModel;
use crate::output::{OutputLimits, OutputMode, effective_quality, filter_of, output_mode};
use crate::renderer::{EncodedFrame, FrameStats, Renderer, WindowFrame, timing_id};
use crate::scene::{Overlays, Scene};
use crate::settings::{DisplayMode, QualityPreset, Settings, VsyncMode};
use crate::supersampling::Supersampling;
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
    drawn: Vec<SwapchainFrame>,
    present_wait_ms: Option<f32>,
    measure_gpu: bool,
    output: Option<OutputMode>,
    supersampling: Supersampling,
    multisampling_reported: bool,
    drawn_triangles: [Option<u32>; 2],
    comparisons: Comparisons,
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
            drawn: Vec::new(),
            present_wait_ms: None,
            measure_gpu: false,
            output: None,
            supersampling: Supersampling::default(),
            multisampling_reported: false,
            drawn_triangles: [None; 2],
            comparisons: Comparisons::default(),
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
        let surface = open_window(renderer, window, (&source, size), self.config.unlocked)?;
        self.events.extend(surface.format_note());
        self.slot_mut(window).attach(source, size, surface);
        Ok(())
    }

    pub fn detach(&mut self, window: Window) {
        self.slot_mut(window).detach();
        self.drawn_triangles[window.index()] = None;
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
        if self.sizes().into_iter().flatten().all(is_empty) {
            self.stop_comparison();
        }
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
            self.detach(Window::Secondary);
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

    pub fn render(
        &mut self,
        scene: &Scene,
        settings: Settings,
        overlays: Overlays<'_>,
    ) -> FrameStats {
        self.sync(settings);
        if !self.has_frame() {
            self.wait_to_compare();
            return FrameStats::default();
        }
        let Some(mode) = self.choose_output(settings) else {
            return FrameStats::default();
        };
        let quality = effective_quality(settings);
        let filter = filter_of(quality);
        let tried = quality == QualityPreset::Ultra
            && self.supersampling.is_measuring()
            && self.fits_supersampling();
        let timed = self.measure_gpu || tried;
        let mut missing = Vec::new();
        let Some(renderer) = self.renderer.as_mut() else {
            return FrameStats::default();
        };
        let mut encoded = renderer.begin(scene, filter, timed, &mut missing);
        self.report_missing(missing);
        let drawn = [
            (Window::Main, overlays.main),
            (Window::Secondary, overlays.secondary),
        ]
        .map(|(window, overlay)| {
            let drawing = ((settings.display, settings.format), mode, filter);
            let stats = self.draw_window(&mut encoded, scene, drawing, window, overlay);
            (window, stats)
        });
        if let Some(renderer) = self.renderer.as_mut() {
            self.drawn = renderer.submit(encoded);
        }
        let stats = self.count_drawn(drawn);
        self.continue_comparison(scene, settings);
        stats
    }

    fn count_drawn(&mut self, drawn: [(Window, Option<FrameStats>); 2]) -> FrameStats {
        let mut stats = FrameStats::default();
        for (window, drawn) in drawn {
            let Some(drawn) = drawn else { continue };
            self.slot_mut(window).presented();
            self.device.reset();
            self.drawn_triangles[window.index()] = drawn.scene.map(|scene| scene.triangles);
            stats = stats.merged(drawn);
        }
        stats
    }

    const fn sizes(&self) -> [Option<(u32, u32)>; 2] {
        [self.main.size(), self.secondary.size()]
    }

    fn limits(&self) -> Option<OutputLimits> {
        self.renderer.as_ref().map(Renderer::limits)
    }

    fn fits_supersampling(&self) -> bool {
        self.limits()
            .is_some_and(|limits| limits.allow_supersampling(self.sizes()))
    }

    fn supersamples(&self) -> bool {
        self.limits()
            .is_some_and(|limits| self.supersampling.doubles(limits, self.sizes()))
    }

    fn choose_output(&mut self, settings: Settings) -> Option<OutputMode> {
        let renderer = self.renderer.as_ref()?;
        let limits = renderer.limits();
        let quality = effective_quality(settings);
        if quality == QualityPreset::Ultra && self.fits_supersampling() {
            let timer = renderer.timer();
            let load = self.load();
            self.supersampling
                .observe(load, timer.readings(), timer.last_ms());
        }
        if quality == QualityPreset::Ultra && !limits.multisampling && !self.multisampling_reported
        {
            self.multisampling_reported = true;
            let format = renderer.format();
            self.events.push(format!(
                "ultra: no 4x multisampling on {format:?}, one sample per pixel"
            ));
        }
        let mode = output_mode(quality, limits, self.supersamples());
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
        (screens, mode, filter): ((DisplayMode, PictureFormat), OutputMode, FilterMode),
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
            layout: screen_layout(screens, window, (width, height)),
            mode,
            filter,
            overlay,
        };
        self.renderer.as_mut()?.draw(encoded, surface, &frame)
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

const fn is_empty((width, height): (u32, u32)) -> bool {
    width == 0 || height == 0
}
