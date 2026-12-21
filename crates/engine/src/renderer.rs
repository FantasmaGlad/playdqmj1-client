use playdqmj1_gfx::{
    DrawStats, DsPipeline, FilterMode, GpuContext, GpuModel, GpuTimer, Mat4, SceneUniforms,
    SurfaceError, WindowSurface, wgpu,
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

#[derive(Debug)]
pub struct Renderer {
    pub ctx: GpuContext,
    pipeline: DsPipeline,
    model: Option<GpuModel>,
    timer: Option<GpuTimer>,
}

impl Renderer {
    pub fn new(ctx: GpuContext, format: wgpu::TextureFormat) -> Self {
        let pipeline = DsPipeline::new(&ctx.device, format);
        let timer = GpuTimer::new(&ctx.device, &ctx.queue);
        Self {
            ctx,
            pipeline,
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
        views: &[ScreenView],
        params: &SceneParams,
        timed: bool,
    ) -> Result<Option<DrawStats>, SurfaceError> {
        if timed && let Some(timer) = self.timer.as_mut() {
            timer.collect();
        }
        let Some(frame) = surface.acquire(&self.ctx)? else {
            return Ok(None);
        };
        let target = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ds_frame"),
            });
        let stats = self.encode(&mut encoder, &target, surface, views, params, timed);
        if timed && let Some(timer) = self.timer.as_ref() {
            timer.resolve(&mut encoder);
        }
        self.ctx.queue.submit(core::iter::once(encoder.finish()));
        self.ctx.queue.present(frame);
        Ok(Some(stats))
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
        views: &[ScreenView],
        params: &SceneParams,
        timed: bool,
    ) -> DrawStats {
        let mut pass = self.begin_pass(encoder, target, surface, params.clear, timed);
        let mut stats = DrawStats::default();
        let Some(model) = self.model.as_ref() else {
            return stats;
        };
        for (slot, view) in views.iter().enumerate() {
            let uniforms = SceneUniforms {
                mvp: view.view_projection.to_cols_array_2d(),
                fog_color: params.fog_color,
                fog_params: params.fog_params,
                light_dir: params.light_dir,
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
            let drawn = model.draw(&mut pass, &self.pipeline, bind_group);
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
        (
            textures,
            model_buffers + model_textures + timer + depth + self.pipeline.uniform_bytes(),
        )
    }
}
