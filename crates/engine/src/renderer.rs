use playdqmj1_gfx::{
    Camera, DrawStats, DsPipeline, FilterMode, GpuContext, GpuDraw, GpuModel, GpuTimer, MaskImage,
    Mat4, ModelCache, ModelId, OverlayLayer, OverlayPipeline, OverlayQuad, PaletteBuffer, PassEnds,
    SceneUniforms, SwapchainFrame, TimingState, WindowSurface, wgpu,
};

use crate::layout::{ScreenLayout, ViewportRect, Window};
use crate::model_catalog::LoadedModel;
use crate::scene::{Scene, SceneParams};

const VIEWS_PER_WINDOW: usize = 2;

pub const fn timing_id(state: TimingState) -> &'static str {
    match state {
        TimingState::Measured => "timestamp_query",
        TimingState::Idle | TimingState::Pending => "pending",
        TimingState::Failed | TimingState::Unsupported => "unsupported",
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

#[derive(Debug, Clone, Copy)]
pub struct WindowFrame<'a> {
    pub window: Window,
    pub scene: &'a Scene,
    pub layout: ScreenLayout,
    pub overlay: &'a [OverlayQuad],
}

#[derive(Debug)]
pub struct EncodedFrame {
    encoder: wgpu::CommandEncoder,
    targets: Vec<SwapchainFrame>,
}

#[derive(Debug)]
pub struct Renderer {
    pub ctx: GpuContext,
    pipeline: DsPipeline,
    overlay: OverlayPipeline,
    layers: [OverlayLayer; 2],
    models: ModelCache,
    palettes: PaletteBuffer,
    matrices: Vec<Mat4>,
    timer: GpuTimer,
}

impl Renderer {
    pub fn new(ctx: GpuContext, format: wgpu::TextureFormat, atlas: &MaskImage) -> Self {
        let overlay = OverlayPipeline::new(&ctx, format, atlas);
        Self {
            pipeline: DsPipeline::new(&ctx.device, format),
            layers: [overlay.layer(&ctx.device), overlay.layer(&ctx.device)],
            overlay,
            models: ModelCache::new(&ctx),
            palettes: PaletteBuffer::default(),
            matrices: Vec::new(),
            timer: GpuTimer::new(&ctx.device, &ctx.queue),
            ctx,
        }
    }

    pub const fn format(&self) -> wgpu::TextureFormat {
        self.pipeline.format
    }

    pub const fn timer(&self) -> &GpuTimer {
        &self.timer
    }

    pub const fn models(&self) -> &ModelCache {
        &self.models
    }

    pub fn insert_model(&mut self, id: ModelId, model: &LoadedModel) {
        self.models
            .insert(&self.ctx, id, &model.mesh, &model.textures.images);
    }

    pub fn begin(
        &mut self,
        scene: &Scene,
        filter: FilterMode,
        timed: bool,
        missing: &mut Vec<ModelId>,
    ) -> EncodedFrame {
        self.timer.begin_frame(timed);
        self.models.begin_frame();
        self.palettes
            .reserve(&self.ctx, &self.pipeline, scene.instances.len());
        for (index, instance) in scene.instances.iter().enumerate() {
            let id = instance.model;
            if !self.models.touch(&self.ctx, &mut self.pipeline, id, filter) {
                missing.push(id);
                continue;
            }
            if let Some(model) = self.models.get(id) {
                self.matrices.clear();
                let pose = instance.pose.as_deref().unwrap_or_default();
                model
                    .skeleton
                    .palette(pose, instance.transform, &mut self.matrices);
                self.palettes.write(&self.ctx.queue, index, &self.matrices);
            }
        }
        let descriptor = wgpu::CommandEncoderDescriptor {
            label: Some("ds_frame"),
        };
        EncodedFrame {
            encoder: self.ctx.device.create_command_encoder(&descriptor),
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
        self.layers[frame.window.index()].prepare(&self.ctx, frame.overlay, surface.size());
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
        clear: [f64; 3],
        span: Option<usize>,
    ) -> wgpu::RenderPass<'e> {
        let [r, g, b] = clear;
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ds_screens"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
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
        let mut pass = self.begin_pass(encoder, target, surface, frame.scene.params.clear, span);
        let scene = self.draw_screens(&mut pass, frame);
        let (width, height) = surface.size();
        set_viewport(
            &mut pass,
            ViewportRect {
                x: 0,
                y: 0,
                width,
                height,
            },
        );
        let overlay = self.layers[frame.window.index()].draw(&mut pass, &self.overlay);
        FrameStats {
            scene,
            overlay_triangles: Some(overlay),
        }
    }

    fn draw_screens(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &WindowFrame<'_>,
    ) -> Option<DrawStats> {
        let (scene, layout) = (frame.scene, frame.layout);
        let first_slot = frame.window.index() * VIEWS_PER_WINDOW;
        let mut stats = None;
        for (screen, (rect, camera)) in [
            (layout.top, scene.cameras.top),
            (layout.bottom, scene.cameras.bottom),
        ]
        .into_iter()
        .enumerate()
        {
            let (Some(rect), Some(camera)) = (rect, camera) else {
                continue;
            };
            let uniforms = view_uniforms(&camera, rect, &scene.params);
            let slot = first_slot + screen;
            let Some(view) = self.pipeline.write_view(&self.ctx.queue, slot, &uniforms) else {
                continue;
            };
            set_viewport(pass, rect);
            pass.set_bind_group(0, view, &[]);
            self.draw_instances(pass, scene, &mut stats);
        }
        stats
    }

    fn draw_instances(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        scene: &Scene,
        stats: &mut Option<DrawStats>,
    ) {
        let models = || {
            let instances = scene.instances.iter().enumerate();
            instances
                .filter_map(|(index, instance)| Some((index, self.models.get(instance.model)?)))
        };
        for (index, model) in models() {
            let stats = stats.get_or_insert_default();
            self.draw_model(pass, index, model, &model.opaque, stats);
        }
        for (index, model) in models() {
            let stats = stats.get_or_insert_default();
            self.draw_model(pass, index, model, &model.translucent, stats);
        }
    }

    fn draw_model(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        instance: usize,
        model: &GpuModel,
        draws: &[GpuDraw],
        stats: &mut DrawStats,
    ) {
        if draws.is_empty() {
            return;
        }
        model.bind_geometry(pass);
        self.palettes.bind(pass, 2, instance);
        for draw in draws {
            let (Some(pipeline), Some(material)) = (
                self.pipeline.pipeline(draw.key),
                model.material_group(draw.material),
            ) else {
                continue;
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(1, material, &[]);
            pass.draw_indexed(draw.indices.clone(), 0, 0..1);
            stats.draw_calls += 1;
            stats.triangles += (draw.indices.end - draw.indices.start) / 3;
        }
    }

    pub fn memory(&self, surfaces: &[&WindowSurface]) -> (u32, u64) {
        let depth: u64 = surfaces.iter().map(|s| s.depth().bytes).sum();
        let layers: u64 = self.layers.iter().map(OverlayLayer::buffer_bytes).sum();
        let textures = self.models.texture_count() + surfaces.len() + 1;
        (
            u32::try_from(textures).unwrap_or(u32::MAX),
            self.models.bytes()
                + self.palettes.bytes()
                + self.timer.allocated_bytes()
                + depth
                + layers
                + self.overlay.atlas_bytes
                + self.pipeline.uniform_bytes(),
        )
    }
}

fn set_viewport(pass: &mut wgpu::RenderPass<'_>, rect: ViewportRect) {
    pass.set_viewport(
        rect.x as f32,
        rect.y as f32,
        rect.width as f32,
        rect.height as f32,
        0.0,
        1.0,
    );
    pass.set_scissor_rect(rect.x, rect.y, rect.width, rect.height);
}

fn view_uniforms(camera: &Camera, rect: ViewportRect, params: &SceneParams) -> SceneUniforms {
    let view_projection = camera.view_projection(rect.width, rect.height);
    let toward_viewer = (camera.eye - camera.target).normalize();
    let directions = params.lights.map(|light| light.toward.normalize());
    let extend = |[x, y, z]: [f32; 3]| [x, y, z, 0.0];
    SceneUniforms {
        view_projection: view_projection.to_cols_array_2d(),
        fog_color: params.fog.map_or([0.0; 4], |fog| extend(fog.color)),
        fog_params: params
            .fog
            .map_or([0.0; 4], |fog| [fog.start, fog.end, 1.0, 0.0]),
        light_direction: directions.map(|toward| extend(toward.to_array())),
        light_half: directions.map(|toward| extend((toward + toward_viewer).scale(0.5).to_array())),
        light_color: params.lights.map(|light| extend(light.color)),
    }
}
