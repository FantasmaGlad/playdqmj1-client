use playdqmj1_gfx::{
    Camera, DrawStats, DsPipeline, FilterMode, GpuContext, GpuDraw, GpuModel, GpuTimer, MaskImage,
    Mat4, ModelCache, ModelId, OverlayLayer, OverlayPipeline, OverlayQuad, PaletteBuffer, PassEnds,
    PresentPipeline, SceneTarget, SceneUniforms, SwapchainFrame, TimingState, WindowSurface,
    supports_multisampling, wgpu,
};

use crate::layout::{ScreenLayout, ViewportRect, Window};
use crate::model_catalog::LoadedModel;
use crate::output::{OutputLimits, OutputMode, ScenePass, ScreenView, scene_passes};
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
    pub mode: OutputMode,
    pub overlay: &'a [OverlayQuad],
}

#[derive(Debug)]
pub struct EncodedFrame {
    encoder: wgpu::CommandEncoder,
    targets: Vec<SwapchainFrame>,
}

#[derive(Debug)]
struct Target {
    scene: SceneTarget,
    picture: Option<wgpu::BindGroup>,
}

#[derive(Debug)]
pub struct Renderer {
    pub ctx: GpuContext,
    pipeline: DsPipeline,
    overlay: OverlayPipeline,
    layers: [OverlayLayer; 2],
    present: PresentPipeline,
    targets: [[Option<Target>; 2]; 2],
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
            present: PresentPipeline::new(&ctx.device, format),
            targets: [const { [const { None }; 2] }; 2],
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

    pub fn limits(&self) -> OutputLimits {
        OutputLimits {
            multisampling: supports_multisampling(&self.ctx.adapter, self.format()),
            max_texture_size: self.ctx.device.limits().max_texture_dimension_2d,
        }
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
        let mut encoder = self.ctx.device.create_command_encoder(&descriptor);
        if filter == FilterMode::Detailed {
            let ids = scene.instances.iter().map(|instance| instance.model);
            self.models
                .upscale_textures(&self.ctx, &mut self.pipeline, &mut encoder, ids);
        }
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
        let window = frame.window.index();
        self.layers[window].prepare(&self.ctx, frame.overlay, surface.size());
        let cameras = frame.scene.cameras;
        let passes = scene_passes(frame.mode, surface.size(), frame.layout, cameras);
        for (index, pass) in passes.iter().enumerate() {
            self.ensure_target(window, index, pass.as_ref());
        }
        let target = swapchain_frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                format: Some(surface.format()),
                ..wgpu::TextureViewDescriptor::default()
            });
        let span = self.timer.next_span();
        let stats = self.encode(&mut encoded.encoder, &target, &passes, frame, span);
        encoded.targets.push(swapchain_frame);
        Some(stats)
    }

    fn ensure_target(&mut self, window: usize, index: usize, pass: Option<&ScenePass>) {
        let slot = &mut self.targets[window][index];
        let Some(pass) = pass else {
            *slot = None;
            return;
        };
        if slot.as_ref().is_some_and(|t| t.scene.spec == pass.spec) {
            return;
        }
        let device = &self.ctx.device;
        self.pipeline.prepare(device, pass.spec.samples);
        let scene = SceneTarget::new(device, self.pipeline.format, pass.spec);
        let picture = scene.picture().zip(pass.place);
        *slot = Some(Target {
            picture: picture.map(|(view, (_, scaling))| self.present.bind(device, view, scaling)),
            scene,
        });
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

    fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        surface: &wgpu::TextureView,
        passes: &[Option<ScenePass>; 2],
        frame: &WindowFrame<'_>,
        span: Option<usize>,
    ) -> FrameStats {
        let targets = &self.targets[frame.window.index()];
        let drawn = || {
            let pairs = passes.iter().zip(targets);
            pairs.filter_map(|(pass, target)| Some((pass.as_ref()?, target.as_ref()?)))
        };
        let direct = drawn().any(|(pass, _)| pass.place.is_none());
        let finish = !direct || !frame.overlay.is_empty();
        let last = drawn().count();
        let mut stats = FrameStats {
            scene: None,
            overlay_triangles: Some(0),
        };
        for (index, (pass, target)) in drawn().enumerate() {
            let ends = PassEnds {
                first: index == 0,
                last: !finish && index + 1 == last,
            };
            let writes = span.and_then(|span| self.timer.pass_writes(span, ends));
            self.draw_scene(encoder, surface, (pass, target), frame, writes, &mut stats);
        }
        if finish {
            let ends = PassEnds {
                first: last == 0,
                last: true,
            };
            let writes = span.and_then(|span| self.timer.pass_writes(span, ends));
            let mut pass = finish_pass(encoder, surface, direct, writes);
            for (scene, target) in drawn() {
                if let (Some((rect, _)), Some(picture)) = (scene.place, &target.picture) {
                    set_viewport(&mut pass, rect);
                    self.present.draw(&mut pass, picture);
                }
            }
            let layer = &self.layers[frame.window.index()];
            stats.overlay_triangles = Some(layer.draw(&mut pass, &self.overlay));
        }
        stats
    }

    fn draw_scene(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        surface: &wgpu::TextureView,
        (scene_pass, target): (&ScenePass, &Target),
        frame: &WindowFrame<'_>,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
        stats: &mut FrameStats,
    ) {
        let [r, g, b] = frame.scene.params.clear;
        let (view, resolve_target) = target.scene.attachments(surface);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ds_scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                    store: if resolve_target.is_some() {
                        wgpu::StoreOp::Discard
                    } else {
                        wgpu::StoreOp::Store
                    },
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: target.scene.depth(),
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            occlusion_query_set: None,
            timestamp_writes,
            multiview_mask: None,
        });
        let first_slot = frame.window.index() * VIEWS_PER_WINDOW;
        for view in scene_pass.views.iter().flatten() {
            let samples = scene_pass.spec.samples;
            self.draw_screen(&mut pass, first_slot, view, frame.scene, samples, stats);
        }
    }

    fn draw_screen(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        first_slot: usize,
        view: &ScreenView,
        scene: &Scene,
        samples: u32,
        stats: &mut FrameStats,
    ) {
        let uniforms = view_uniforms(&view.camera, view.rect, &scene.params);
        let slot = first_slot + view.index;
        let Some(group) = self.pipeline.write_view(&self.ctx.queue, slot, &uniforms) else {
            return;
        };
        set_viewport(pass, view.rect);
        pass.set_bind_group(0, group, &[]);
        self.draw_instances(pass, scene, samples, &mut stats.scene);
    }

    fn draw_instances(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        scene: &Scene,
        samples: u32,
        stats: &mut Option<DrawStats>,
    ) {
        let models = || {
            let instances = scene.instances.iter().enumerate();
            instances
                .filter_map(|(index, instance)| Some((index, self.models.get(instance.model)?)))
        };
        for (index, model) in models() {
            let stats = stats.get_or_insert_default();
            self.draw_model(pass, (index, model), &model.opaque, samples, stats);
        }
        for (index, model) in models() {
            let stats = stats.get_or_insert_default();
            self.draw_model(pass, (index, model), &model.translucent, samples, stats);
        }
    }

    fn draw_model(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        (instance, model): (usize, &GpuModel),
        draws: &[GpuDraw],
        samples: u32,
        stats: &mut DrawStats,
    ) {
        if draws.is_empty() {
            return;
        }
        model.bind_geometry(pass);
        self.palettes.bind(pass, 2, instance);
        for draw in draws {
            let (Some(pipeline), Some(material)) = (
                self.pipeline.pipeline(draw.key, samples),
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

    pub fn memory(&self) -> (u32, u64) {
        let targets = || self.targets.iter().flatten().flatten();
        let attachments: u32 = targets().map(|t| t.scene.texture_count()).sum();
        let layers: u64 = self.layers.iter().map(OverlayLayer::buffer_bytes).sum();
        let textures = self.models.texture_count() + attachments as usize + 1;
        (
            u32::try_from(textures).unwrap_or(u32::MAX),
            self.models.bytes()
                + self.palettes.bytes()
                + self.timer.allocated_bytes()
                + targets().map(|t| t.scene.bytes()).sum::<u64>()
                + layers
                + self.overlay.atlas_bytes
                + self.pipeline.uniform_bytes(),
        )
    }
}

fn finish_pass<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    surface: &wgpu::TextureView,
    keep: bool,
    timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("present"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: surface,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: if keep {
                    wgpu::LoadOp::Load
                } else {
                    wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                },
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        occlusion_query_set: None,
        timestamp_writes,
        multiview_mask: None,
    })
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
