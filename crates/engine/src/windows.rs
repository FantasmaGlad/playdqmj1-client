use core::fmt;
use std::rc::Rc;

use playdqmj1_gfx::{GpuContext, Swapchain, WindowSurface, wgpu};

use crate::display::DisplayError;
use crate::layout::Window;
use crate::recovery::Recovery;

type OpenSwapchain = dyn Fn(&wgpu::Instance) -> Result<Box<dyn Swapchain>, String>;

#[derive(Clone)]
pub struct SurfaceSource(Rc<OpenSwapchain>);

impl fmt::Debug for SurfaceSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SurfaceSource")
    }
}

impl SurfaceSource {
    pub fn new(
        open: impl Fn(&wgpu::Instance) -> Result<Box<dyn Swapchain>, String> + 'static,
    ) -> Self {
        Self(Rc::new(open))
    }

    pub fn open(&self, instance: &wgpu::Instance) -> Result<Box<dyn Swapchain>, DisplayError> {
        (self.0)(instance).map_err(DisplayError::Surface)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowState {
    Detached,
    Ready,
    Recovering,
    Abandoned,
}

#[derive(Debug)]
struct Attached {
    source: SurfaceSource,
    size: (u32, u32),
    surface: Option<WindowSurface>,
    recovery: Recovery,
}

#[derive(Debug, Default)]
pub struct WindowSlot(Option<Attached>);

impl WindowSlot {
    pub fn attach(&mut self, source: SurfaceSource, size: (u32, u32), surface: WindowSurface) {
        self.0 = Some(Attached {
            source,
            size,
            surface: Some(surface),
            recovery: Recovery::default(),
        });
    }

    pub fn detach(&mut self) {
        self.0 = None;
    }

    pub fn state(&self) -> WindowState {
        match &self.0 {
            None => WindowState::Detached,
            Some(attached) if attached.surface.is_some() => WindowState::Ready,
            Some(attached) if attached.recovery.is_exhausted() => WindowState::Abandoned,
            Some(_) => WindowState::Recovering,
        }
    }

    pub fn size(&self) -> Option<(u32, u32)> {
        self.0.as_ref().map(|attached| attached.size)
    }

    pub fn surface(&self) -> Option<&WindowSurface> {
        self.0.as_ref()?.surface.as_ref()
    }

    pub fn surface_mut(&mut self) -> Option<&mut WindowSurface> {
        self.0.as_mut()?.surface.as_mut()
    }

    pub fn resize(&mut self, ctx: &GpuContext, width: u32, height: u32) {
        let Some(attached) = self.0.as_mut() else {
            return;
        };
        attached.size = (width, height);
        match attached.surface.as_mut() {
            Some(surface) => surface.resize(ctx, width, height),
            None if attached.recovery.is_exhausted() => attached.recovery.reset(),
            None => {}
        }
    }

    pub fn acquire(&mut self, ctx: &GpuContext, window: Window, events: &mut Vec<String>) {
        let Some(attached) = self.0.as_mut() else {
            return;
        };
        if let Some(surface) = attached.surface.as_mut()
            && let Err(err) = surface.acquire(ctx)
        {
            attached.surface = None;
            attached.fail(window, &err.to_string(), events);
        }
    }

    pub fn presented(&mut self) {
        if let Some(attached) = self.0.as_mut() {
            attached.recovery.reset();
        }
    }

    pub fn repair(
        &mut self,
        window: Window,
        elapsed_ms: f32,
        events: &mut Vec<String>,
        open: impl FnOnce(&SurfaceSource, (u32, u32)) -> Result<WindowSurface, DisplayError>,
    ) {
        let Some(attached) = self.0.as_mut() else {
            return;
        };
        if attached.surface.is_some() || !attached.recovery.due(elapsed_ms) {
            return;
        }
        match open(&attached.source, attached.size) {
            Ok(surface) => attached.surface = Some(surface),
            Err(err) => attached.fail(window, &err.to_string(), events),
        }
    }
}

impl Attached {
    fn fail(&mut self, window: Window, cause: &str, events: &mut Vec<String>) {
        self.recovery.fail();
        let name = window.id();
        let next = if self.recovery.is_exhausted() {
            "abandoned until it is resized"
        } else {
            "retrying"
        };
        events.push(format!("{name} window: {cause}, {next}"));
    }
}
