use playdqmj1_gfx::{GpuContext, Swapchain, WindowSurface};

use super::{Display, DisplayError, DisplayState};
use crate::device::{DeviceRecovery, OpenedDevice, open_device};
use crate::layout::Window;
use crate::renderer::Renderer;
use crate::windows::SurfaceSource;

impl Display {
    pub fn lose_device(&self, cause: &str) {
        if let Some(ctx) = self.context() {
            ctx.lose(cause);
        }
    }

    pub(super) fn watch_device(&mut self, elapsed_ms: f32) {
        if self.main.take_restored() {
            self.device.retry_now();
        }
        if self
            .renderer
            .as_ref()
            .is_some_and(|renderer| renderer.ctx.poll_lost())
        {
            self.drop_device();
        }
        if self.renderer.is_some() {
            self.device.last(elapsed_ms);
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

    pub fn replace_main(&mut self, source: SurfaceSource) {
        self.close_device();
        self.device = DeviceRecovery::new(source.recovery());
        self.main.replace(source);
        self.events
            .push(String::from("main window: surface replaced"));
    }

    pub fn failure(&self) -> Option<&str> {
        match self.state() {
            DisplayState::Ready | DisplayState::DeviceRecovering => None,
            DisplayState::NeedsSurface | DisplayState::DeviceAbandoned => match self.renderer {
                Some(_) => self.main.failure(),
                None => Some(&self.device_failure),
            },
        }
    }

    fn drop_device(&mut self) {
        self.close_device();
        self.fail_device("lost");
    }

    fn close_device(&mut self) {
        self.main.suspend();
        self.forget_renderer();
        if let Some(renderer) = self.renderer.take() {
            renderer.ctx.errors.drain(&mut self.events);
        }
    }

    fn forget_renderer(&mut self) {
        self.secondary.suspend();
        self.comparisons.reset();
        self.resolution.forget_device();
    }

    pub(super) fn follow_main_format(&mut self) {
        let Some(format) = self.main.surface().map(WindowSurface::format) else {
            return;
        };
        let Some(renderer) = self.renderer.take_if(|r| r.format() != format) else {
            return;
        };
        self.forget_renderer();
        self.events
            .push(format!("main window: picture format is now {format:?}"));
        self.renderer = Some(Renderer::new(renderer.ctx, format, &self.atlas));
    }

    fn fail_device(&mut self, cause: &str) {
        self.device.fail();
        let next = match self.state() {
            DisplayState::NeedsSurface => "waiting for another surface",
            DisplayState::DeviceAbandoned => "abandoned",
            DisplayState::Ready | DisplayState::DeviceRecovering => "retrying",
        };
        self.device_failure = format!("gpu device: {cause}");
        self.events.push(format!("{}, {next}", self.device_failure));
    }

    fn install(&mut self, opened: OpenedDevice) -> Result<(), DisplayError> {
        let size = self.main.size().unwrap_or_default();
        let surface = configure(&opened.ctx, opened.swapchain, size, self.config.unlocked)?;
        self.renderer = Some(Renderer::new(opened.ctx, surface.format(), &self.atlas));
        self.events.extend(surface.format_note());
        self.main.restore(surface);
        Ok(())
    }
}

pub(super) fn configure(
    ctx: &GpuContext,
    swapchain: Box<dyn Swapchain>,
    size: (u32, u32),
    unlocked: bool,
) -> Result<WindowSurface, DisplayError> {
    WindowSurface::new(ctx, swapchain, size.0, size.1, unlocked).map_err(DisplayError::Surface)
}

pub(super) fn open_window(
    renderer: &Renderer,
    window: Window,
    (source, size): (&SurfaceSource, (u32, u32)),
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
    if window == Window::Secondary && surface.format() != renderer.format() {
        return Err(DisplayError::Unsupported(
            "window surface format differs from the main surface",
        ));
    }
    Ok(surface)
}
