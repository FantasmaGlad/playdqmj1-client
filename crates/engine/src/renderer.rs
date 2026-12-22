use playdqmj1_gfx::{
    DrawStats, DsPipeline, FilterMode, GpuContext, GpuModel, GpuTimer, MaskImage, Mat4,
    OverlayPipeline, OverlayVertex, PassEnds, SceneUniforms, SwapchainFrame, TimingState, Vec3,
    WindowSurface, wgpu,
};

use crate::layout::ViewportRect;
use crate::model_catalog::LoadedModel;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneParams {
    pub clear: [f64; 4],
    pub fog_color: [f32; 4],
    pub fog_params: [f32; 4],
    pub lights: [Light; 4],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub toward: Vec3,
    pub color: [f32; 3],
}

impl Light {
    pub const OFF: Self = Self {
        toward: Vec3::ZERO,
        color: [0.0; 3],
    };
}

pub const TOOL_SCENE: SceneParams = SceneParams {
    clear: [0.0, 0.0, 0.0, 1.0],
    fog_color: [0.0, 0.0, 0.0, 1.0],
    fog_params: [0.0, 1.0, 0.0, 0.0],
    lights: [
        Light {
            toward: Vec3::new(0.45, 0.85, 0.55),
            color: [1.0; 3],
        },
        Light::OFF,
        Light::OFF,
        Light::OFF,
    ],
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenView {
    pub viewport: ViewportRect,
    pub view_projection: Mat4,
    pub toward_viewer: Vec3,
}

#[derive(Debug, Clone, Copy)]
pub struct WindowFrame<'a> {
    pub views: &'a [ScreenView],
    pub params: &'a SceneParams,
    pub first_slot: usize,
    pub overlay: &'a [OverlayVertex],
}

pub const fn timing_id(state: TimingState) -> &'static str {
    match state {
        TimingState::Measured => "timestamp_query",
        TimingState::Idle | TimingState::Pending => "pending",
        TimingState::Failed | TimingState::Unsupported => "unsupported",
    }
}

#[derive(Debug)]
pub struct EncodedFrame {
    encoder: wgpu::CommandEncoder,
    targets: Vec<SwapchainFrame>,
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
    timer: GpuTimer,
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

    pub fn begin(&mut self, timed: bool) -> EncodedFrame {
        self.timer.begin_frame(timed);
        let encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ds_frame"),
            });
        EncodedFrame {
            encoder,
            targets: Vec::new(),
        }
    }

    pub fn draw(
        &mut self,
        encoded: &mut EncodedFrame,
        surface: &mut WindowSurface,
        frame: &WindowFrame<'_>,
    ) -> Option<FrameStats> {
        let swapchain_frame = surface.take_frame()?;
        self.overlay
            .prepare(&self.ctx, frame.overlay, surface.size());
        let target = swapchain_frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                format: Some(surface.format()),
                ..wgpu::TextureViewDescriptor::default()
            });
        let span = self.timer.next_span();
        let stats = self.encode(&mut encoded.encoder, &target, surface, frame, span);
        encoded.targets.push(swapchain_frame);
        Some(stats)
    }

    pub fn submit(&mut self, mut encoded: EncodedFrame) {
        if encoded.targets.is_empty() {
            return;
        }
        self.timer.resolve(&mut encoded.encoder);
        self.ctx
            .queue
            .submit(core::iter::once(encoded.encoder.finish()));
        for target in encoded.targets {
            target.present(&self.ctx.queue);
        }
    }

    fn begin_pass<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        surface: &WindowSurface,
        clear: [f64; 4],
        span: Option<usize>,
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
            timestamp_writes: span.and_then(|span| self.timer.pass_writes(span, PassEnds::ONLY)),
            multiview_mask: None,
        })
    }

    fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        surface: &WindowSurface,
        frame: &WindowFrame<'_>,
        span: Option<usize>,
    ) -> FrameStats {
        let mut pass = self.begin_pass(encoder, target, surface, frame.params.clear, span);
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
            let uniforms = view_uniforms(view, frame.params);
            let Some(bind_group) =
                self.pipeline
                    .write_view(&self.ctx.queue, frame.first_slot + slot, &uniforms)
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

    pub const fn timer(&self) -> &GpuTimer {
        &self.timer
    }

    pub fn memory(&self, surfaces: &[&WindowSurface]) -> (u32, u64) {
        let model_buffers = self.model.as_ref().map_or(0, GpuModel::buffer_bytes);
        let model_textures = self.model.as_ref().map_or(0, |m| m.texture_bytes);
        let timer = self.timer.allocated_bytes();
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

fn view_uniforms(view: &ScreenView, params: &SceneParams) -> SceneUniforms {
    let directions = params.lights.map(|light| light.toward.normalize());
    let extend = |[x, y, z]: [f32; 3]| [x, y, z, 0.0];
    SceneUniforms {
        view_projection: view.view_projection.to_cols_array_2d(),
        fog_color: params.fog_color,
        fog_params: params.fog_params,
        light_direction: directions.map(|toward| extend(toward.to_array())),
        light_half: directions
            .map(|toward| extend((toward + view.toward_viewer).scale(0.5).to_array())),
        light_color: params.lights.map(|light| extend(light.color)),
    }
}
