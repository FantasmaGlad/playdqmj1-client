use core::cell::Cell;
use core::fmt;
use std::rc::Rc;

use playdqmj1_gfx::{GpuContext, Swapchain, SystemDisplay, WindowSurface, wgpu};

use crate::display::DisplayError;
use crate::layout::Window;
use crate::recovery::Recovery;

const REPLACEABLE_ATTEMPTS: u32 = 6;

type OpenSwapchain = dyn Fn(&wgpu::Instance) -> Result<Box<dyn Swapchain>, String>;

#[derive(Clone)]
pub struct SurfaceSource {
    open: Rc<OpenSwapchain>,
    display: Option<Rc<dyn Fn() -> SystemDisplay>>,
    restored: Option<Rc<Cell<bool>>>,
    backends: wgpu::Backends,
    is_replaceable: bool,
}

impl fmt::Debug for SurfaceSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SurfaceSource")
    }
}

impl SurfaceSource {
    pub fn new(
        open: impl Fn(&wgpu::Instance) -> Result<Box<dyn Swapchain>, String> + 'static,
    ) -> Self {
        Self {
            open: Rc::new(open),
            display: None,
            restored: None,
            backends: wgpu::Backends::all(),
            is_replaceable: false,
        }
    }

    #[must_use]
    pub fn on_display(self, display: impl wgpu::wgt::WgpuHasDisplayHandle + Clone) -> Self {
        Self {
            display: Some(Rc::new(move || Box::new(display.clone()))),
            ..self
        }
    }

    #[must_use]
    pub fn restored_by(self, signal: Rc<Cell<bool>>) -> Self {
        Self {
            restored: Some(signal),
            ..self
        }
    }

    #[must_use]
    pub fn on_backends(self, backends: wgpu::Backends) -> Self {
        Self { backends, ..self }
    }

    #[must_use]
    pub fn replaceable(self) -> Self {
        Self {
            is_replaceable: true,
            ..self
        }
    }

    pub const fn backends(&self) -> wgpu::Backends {
        self.backends
    }

    pub(crate) fn recovery(&self) -> Recovery {
        if self.is_replaceable {
            Recovery::limited(REPLACEABLE_ATTEMPTS)
        } else {
            Recovery::default()
        }
    }

    pub fn display(&self) -> Option<SystemDisplay> {
        self.display.as_ref().map(|display| display())
    }

    pub fn open(&self, instance: &wgpu::Instance) -> Result<Box<dyn Swapchain>, DisplayError> {
        (self.open)(instance).map_err(DisplayError::Surface)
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
    failure: String,
}

#[derive(Debug, Default)]
pub struct WindowSlot(Option<Attached>);

impl WindowSlot {
    pub fn attach(&mut self, source: SurfaceSource, size: (u32, u32), surface: WindowSurface) {
        self.0 = Some(Attached {
            recovery: source.recovery(),
            source,
            size,
            surface: Some(surface),
            failure: String::new(),
        });
    }

    pub fn replace(&mut self, source: SurfaceSource) {
        if let Some(attached) = self.0.as_mut() {
            attached.recovery = source.recovery();
            attached.source = source;
        }
    }

    pub fn is_replaceable(&self) -> bool {
        self.source().is_some_and(|source| source.is_replaceable)
    }

    pub fn detach(&mut self) {
        self.0 = None;
    }

    pub fn suspend(&mut self) {
        if let Some(attached) = self.0.as_mut() {
            attached.surface = None;
        }
    }

    pub fn restore(&mut self, surface: WindowSurface) {
        if let Some(attached) = self.0.as_mut() {
            attached.surface = Some(surface);
        }
    }

    pub fn source(&self) -> Option<&SurfaceSource> {
        self.0.as_ref().map(|attached| &attached.source)
    }

    pub fn state(&self) -> WindowState {
        match &self.0 {
            None => WindowState::Detached,
            Some(attached) if attached.surface.is_some() => WindowState::Ready,
            Some(attached) if attached.recovery.is_exhausted() => WindowState::Abandoned,
            Some(_) => WindowState::Recovering,
        }
    }

    pub fn failure(&self) -> Option<&str> {
        self.0.as_ref().map(|attached| attached.failure.as_str())
    }

    pub const fn size(&self) -> Option<(u32, u32)> {
        match &self.0 {
            Some(attached) => Some(attached.size),
            None => None,
        }
    }

    pub fn surface(&self) -> Option<&WindowSurface> {
        self.0.as_ref()?.surface.as_ref()
    }

    pub fn surface_mut(&mut self) -> Option<&mut WindowSurface> {
        self.0.as_mut()?.surface.as_mut()
    }

    pub fn resize(&mut self, ctx: Option<&GpuContext>, width: u32, height: u32) {
        let Some(attached) = self.0.as_mut() else {
            return;
        };
        attached.size = (width, height);
        if let (Some(surface), Some(ctx)) = (attached.surface.as_mut(), ctx) {
            surface.resize(ctx, width, height);
        } else if attached.recovery.is_exhausted() {
            attached.recovery.reset();
        }
    }

    pub fn take_restored(&mut self) -> bool {
        let Some(attached) = self.0.as_mut() else {
            return false;
        };
        let signal = attached.source.restored.as_ref();
        let restored = signal.is_some_and(|signal| signal.take());
        if restored {
            attached.recovery.reset();
        }
        restored
    }

    pub fn acquire(
        &mut self,
        ctx: &GpuContext,
        window: Window,
        elapsed_ms: f32,
        events: &mut Vec<String>,
    ) {
        let Some(attached) = self.0.as_mut() else {
            return;
        };
        attached.recovery.last(elapsed_ms);
        if let Some(surface) = attached.surface.as_mut()
            && let Err(err) = surface.acquire(ctx, elapsed_ms)
        {
            attached.surface = None;
            attached.fail(window, &err.to_string(), events);
        }
    }

    pub fn presented(&mut self) {
        if let Some(attached) = self.0.as_mut() {
            attached.recovery.show();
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
            Ok(surface) => {
                events.extend(surface.format_note());
                attached.surface = Some(surface);
            }
            Err(err) => attached.fail(window, &err.to_string(), events),
        }
    }
}

impl Attached {
    fn fail(&mut self, window: Window, cause: &str, events: &mut Vec<String>) {
        self.recovery.fail();
        self.failure = format!("{} window: {cause}", window.id());
        let next = if self.recovery.is_exhausted() {
            "abandoned"
        } else {
            "retrying"
        };
        events.push(format!("{}, {next}", self.failure));
    }
}
