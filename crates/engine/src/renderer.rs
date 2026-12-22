use playdqmj1_gfx::{
    DrawStats, DsPipeline, FilterMode, GpuContext, GpuModel, GpuTimer, MaskImage, Mat4,
    OverlayPipeline, OverlayVertex, SceneUniforms, WindowSurface, wgpu,
};

use crate::layout::ViewportRect;
use crate::model_catalog::LoadedModel;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneParams {
    pub clear: [f64; 4],
    pub fog_color: [f32; 4],
    pub fog_params: [f32; 4],
    pub light_dir: [f32; 4],
}

pub const TOOL_SCENE: SceneParams = SceneParams {
    clear: [0.0, 0.0, 0.0, 1.0],
    fog_color: [0.0, 0.0, 0.0, 1.0],
    fog_params: [0.0, 1.0, 0.0, 0.0],
    light_dir: [0.45, 0.85, 0.55, 0.0],
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenView {
    pub viewport: ViewportRect,
    pub view_projection: Mat4,
}

#[derive(Debug, Clone, Copy)]
pub struct WindowFrame<'a> {
    pub views: &'a [ScreenView],
    pub params: &'a SceneParams,
    pub overlay: &'a [OverlayVertex],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingState {
    Measured,
    Pending,
    Unsupported,
}

impl TimingState {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Measured => "timestamp_query",
            Self::Pending => "pending",
            Self::Unsupported => "unsupported",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameStats {
    pub scene: Option<DrawStats>,
    pub overlay_triangles: Option<u32>,
}

impl FrameStats {
    #[must_use]
    pub fn merged(self, other: Self) -> Self {
        let add = |a: Option<u32>, b: Option<u32>| match (a, b) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or(0) + b.unwrap_or(0)),
        };
        let scene = match (self.scene, other.scene) {
            (None, None) => None,
            (a, b) => {
                let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
                Some(DrawStats {
                    draw_calls: a.draw_calls + b.draw_calls,
                    triangles: a.triangles + b.triangles,
                })
            }
        };
        Self {
            scene,
            overlay_triangles: add(self.overlay_triangles, other.overlay_triangles),
        }
    }
}

#[derive(Debug)]
pub struct Renderer {
    pub ctx: GpuContext,
    pipeline: DsPipeline,
    overlay: OverlayPipeline,
    model: Option<GpuModel>,
    timer: Option<GpuTimer>,
}

impl Renderer {
    pub fn new(ctx: GpuContext, format: wgpu::TextureFormat, atlas: &MaskImage) -> Self {
        let pipeline = DsPipeline::new(&ctx.device, format);
        let overlay = OverlayPipeline::new(&ctx, format, atlas);
        let timer = GpuTimer::new(&ctx.device, &ctx.queue);
        Self {
            ctx,
            pipeline,
            overlay,
            model: None,
            timer,
        }
    }

    pub const fn format(&self) -> wgpu::TextureFormat {
        self.pipeline.format
    }

    pub fn set_model(&mut self, model: Option<&LoadedModel>, filter: FilterMode) {
        self.model = model.and_then(|loaded| {
            GpuModel::upload(
                &self.ctx,
                &mut self.pipeline,
                &loaded.mesh,
                &loaded.textures.images,
                filter,
            )
        });
    }

    pub fn render(
        &mut self,
        surface: &mut WindowSurface,
        frame: &WindowFrame<'_>,
        timed: bool,
    ) -> Option<FrameStats> {
        if timed && let Some(timer) = self.timer.as_mut() {
            timer.collect();
        }
        let swapchain_frame = surface.take_frame()?;
        self.overlay
            .prepare(&self.ctx, frame.overlay, surface.size());
        let target = swapchain_frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                format: Some(surface.format()),
                ..wgpu::TextureViewDescriptor::default()
            });
        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ds_frame"),
            });
        let stats = self.encode(&mut encoder, &target, surface, frame, timed);
        if timed && let Some(timer) = self.timer.as_ref() {
            timer.resolve(&mut encoder);
        }
        self.ctx.queue.submit(core::iter::once(encoder.finish()));
        swapchain_frame.present(&self.ctx.queue);
        Some(stats)
    }

    fn begin_pass<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        surface: &WindowSurface,
        clear: [f64; 4],
        timed: bool,
    ) -> wgpu::RenderPass<'e> {
        let [r, g, b, a] = clear;
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ds_screens"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &surface.depth().view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            occlusion_query_set: None,
            timestamp_writes: self
                .timer
                .as_ref()
                .filter(|_| timed)
                .and_then(GpuTimer::pass_writes),
            multiview_mask: None,
        })
    }

    fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        surface: &WindowSurface,
        frame: &WindowFrame<'_>,
        timed: bool,
    ) -> FrameStats {
        let mut pass = self.begin_pass(encoder, target, surface, frame.params.clear, timed);
        let scene = self
            .model
            .as_ref()
            .map(|model| self.draw_views(&mut pass, model, frame));
        let (width, height) = surface.size();
        pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
        pass.set_scissor_rect(0, 0, width, height);
        let overlay = self.overlay.draw(&mut pass);
        FrameStats {
            scene,
            overlay_triangles: Some(overlay),
        }
    }

    fn draw_views(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        model: &GpuModel,
        frame: &WindowFrame<'_>,
    ) -> DrawStats {
        let mut stats = DrawStats::default();
        for (slot, view) in frame.views.iter().enumerate() {
            let uniforms = SceneUniforms {
                mvp: view.view_projection.to_cols_array_2d(),
                fog_color: frame.params.fog_color,
                fog_params: frame.params.fog_params,
                light_dir: frame.params.light_dir,
            };
            let Some(bind_group) = self.pipeline.write_view(&self.ctx.queue, slot, &uniforms)
            else {
                continue;
            };
            let rect = view.viewport;
            pass.set_viewport(
                rect.x as f32,
                rect.y as f32,
                rect.width as f32,
                rect.height as f32,
                0.0,
                1.0,
            );
            pass.set_scissor_rect(rect.x, rect.y, rect.width, rect.height);
            let drawn = model.draw(pass, &self.pipeline, bind_group);
            stats.draw_calls += drawn.draw_calls;
            stats.triangles += drawn.triangles;
        }
        stats
    }

    pub fn gpu_ms(&self) -> Option<f32> {
        self.timer.as_ref().and_then(GpuTimer::last_ms)
    }

    pub fn timing_state(&self) -> TimingState {
        match self.timer.as_ref() {
            None => TimingState::Unsupported,
            Some(timer) if timer.last_ms().is_some() => TimingState::Measured,
            Some(_) => TimingState::Pending,
        }
    }

    pub fn memory(&self, surfaces: &[&WindowSurface]) -> (u32, u64) {
        let model_buffers = self.model.as_ref().map_or(0, GpuModel::buffer_bytes);
        let model_textures = self.model.as_ref().map_or(0, |m| m.texture_bytes);
        let timer = self.timer.as_ref().map_or(0, GpuTimer::allocated_bytes);
        let depth: u64 = surfaces.iter().map(|s| s.depth().bytes).sum();
        let textures = self.model.as_ref().map_or(0, |m| m.texture_count) + surfaces.len() as u32;
        let overlay = self.overlay.buffer_bytes() + self.overlay.atlas_bytes;
        (
            textures + 1,
            model_buffers
                + model_textures
                + timer
                + depth
                + overlay
                + self.pipeline.uniform_bytes(),
        )
    }
}
