use playdqmj1_engine::{
    DisplayMode, Orbit, Renderer, ScreenView, TOOL_SCENE, Window, screen_layout,
};
use playdqmj1_gfx::{DrawStats, GpuContext, SurfaceError, WindowSurface, wgpu};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplayError {
    Surface(String),
    Context(String),
    Unsupported(&'static str),
}

impl core::fmt::Display for DisplayError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Surface(err) => write!(f, "surface creation failed: {err}"),
            Self::Context(err) => write!(f, "{err}"),
            Self::Unsupported(what) => write!(f, "{what}"),
        }
    }
}

#[derive(Debug)]
pub struct Display {
    pub renderer: Renderer,
    pub main: Option<WindowSurface>,
    pub secondary: Option<WindowSurface>,
    views: Vec<ScreenView>,
    canvas: web_sys::HtmlCanvasElement,
    unlocked: bool,
}

impl Display {
    pub async fn create(
        canvas: web_sys::HtmlCanvasElement,
        width: u32,
        height: u32,
        unlocked: bool,
    ) -> Result<Self, DisplayError> {
        let instance = GpuContext::new_instance();
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|err| DisplayError::Surface(err.to_string()))?;
        let ctx = GpuContext::request(instance, Some(&surface))
            .await
            .map_err(|err| DisplayError::Context(err.to_string()))?;
        let main = WindowSurface::new(&ctx, surface, width, height, unlocked).ok_or(
            DisplayError::Unsupported("surface exposes no usable format"),
        )?;
        let renderer = Renderer::new(ctx, main.format());
        Ok(Self {
            renderer,
            main: Some(main),
            secondary: None,
            views: Vec::with_capacity(2),
            canvas,
            unlocked,
        })
    }

    pub fn attach_secondary(
        &mut self,
        canvas: &web_sys::HtmlCanvasElement,
        unlocked: bool,
    ) -> Result<(), DisplayError> {
        let ctx = &self.renderer.ctx;
        let surface = ctx
            .instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|err| DisplayError::Surface(err.to_string()))?;
        if !ctx.adapter.is_surface_supported(&surface) {
            return Err(DisplayError::Unsupported(
                "the active adapter cannot present to a second canvas",
            ));
        }
        let secondary = WindowSurface::new(ctx, surface, canvas.width(), canvas.height(), unlocked)
            .ok_or(DisplayError::Unsupported(
                "secondary surface exposes no usable format",
            ))?;
        if secondary.format() != self.renderer.format() {
            return Err(DisplayError::Unsupported(
                "secondary surface format differs from the main surface",
            ));
        }
        self.secondary = Some(secondary);
        Ok(())
    }

    pub fn resize_main(&mut self, width: u32, height: u32) {
        if let Some(surface) = self.main.as_mut() {
            surface.resize(&self.renderer.ctx, width, height);
        }
    }

    pub fn resize_secondary(&mut self, width: u32, height: u32) {
        if let Some(surface) = self.secondary.as_mut() {
            surface.resize(&self.renderer.ctx, width, height);
        }
    }

    pub fn set_unlocked(&mut self, unlocked: bool) {
        self.unlocked = unlocked;
        for surface in [self.main.as_mut(), self.secondary.as_mut()]
            .into_iter()
            .flatten()
        {
            surface.set_unlocked(&self.renderer.ctx, unlocked);
        }
    }

    pub fn render(
        &mut self,
        mode: DisplayMode,
        orbit: &Orbit,
        alpha: f32,
    ) -> Result<Option<DrawStats>, SurfaceError> {
        let input = FrameInput { mode, orbit, alpha };
        let main = render_window(
            &mut self.renderer,
            &mut self.main,
            &mut self.views,
            input,
            Window::Main,
        );
        let main = self.recover(main, Window::Main)?;
        let secondary = render_window(
            &mut self.renderer,
            &mut self.secondary,
            &mut self.views,
            input,
            Window::Secondary,
        );
        let secondary = self.recover(secondary, Window::Secondary)?;
        Ok(match (main, secondary) {
            (None, None) => None,
            (a, b) => {
                let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
                Some(DrawStats {
                    draw_calls: a.draw_calls + b.draw_calls,
                    triangles: a.triangles + b.triangles,
                })
            }
        })
    }

    fn recover(
        &mut self,
        result: Result<Option<DrawStats>, SurfaceError>,
        window: Window,
    ) -> Result<Option<DrawStats>, SurfaceError> {
        match result {
            Err(SurfaceError::Lost) => {
                match window {
                    Window::Main => self.recreate_main(),
                    Window::Secondary => self.secondary = None,
                }
                Err(SurfaceError::Lost)
            }
            other => other,
        }
    }

    fn recreate_main(&mut self) {
        let Some(old) = self.main.take() else {
            return;
        };
        let (width, height) = old.size();
        drop(old);
        let ctx = &self.renderer.ctx;
        let surface = ctx
            .instance
            .create_surface(wgpu::SurfaceTarget::Canvas(self.canvas.clone()));
        self.main = surface
            .ok()
            .and_then(|surface| WindowSurface::new(ctx, surface, width, height, self.unlocked));
    }

    pub fn surfaces(&self) -> Vec<&WindowSurface> {
        [self.main.as_ref(), self.secondary.as_ref()]
            .into_iter()
            .flatten()
            .collect()
    }
}

#[derive(Debug, Clone, Copy)]
struct FrameInput<'a> {
    mode: DisplayMode,
    orbit: &'a Orbit,
    alpha: f32,
}

fn render_window(
    renderer: &mut Renderer,
    surface: &mut Option<WindowSurface>,
    views: &mut Vec<ScreenView>,
    input: FrameInput<'_>,
    window: Window,
) -> Result<Option<DrawStats>, SurfaceError> {
    let Some(surface) = surface.as_mut() else {
        return Ok(None);
    };
    let (width, height) = surface.size();
    let layout = screen_layout(input.mode, window, width, height);
    input.orbit.views(layout, input.alpha, views);
    if views.is_empty() {
        return Ok(None);
    }
    renderer.render(surface, views, &TOOL_SCENE, window == Window::Main)
}
