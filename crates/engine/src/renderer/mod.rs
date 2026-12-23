mod passes;
mod rehearsal;
mod targets;

use playdqmj1_gfx::{
    DrawStats, DsPipeline, FilterMode, GpuContext, GpuTimer, MaskImage, ModelCache, ModelId,
    OverlayLayer, OverlayPipeline, OverlayQuad, Palette, PaletteBuffer, PresentPipeline,
    SwapchainFrame, TimingState, WindowSurface, supports_multisampling, wgpu,
};

use self::passes::Picture;
use self::rehearsal::Rehearsal;
pub use self::targets::{Asked, Refusal};
use self::targets::{Creation, Targets};
use crate::layout::{ScreenLayout, Window};
use crate::model_catalog::LoadedModel;
use crate::output::{DrawnPicture, OutputLimits, OutputMode, scene_passes};
use crate::scene::Scene;

const VIEWS_PER_WINDOW: usize = 2;

pub const fn timing_id(state: TimingState) -> &'static str {
    match state {
        TimingState::Measured => "timestamp_query",
        TimingState::Idle | TimingState::Pending => "pending",
        TimingState::Failed => "failed",
        TimingState::Unsupported => "unsupported",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameStats {
    pub scene: Option<DrawStats>,
    pub overlay_triangles: Option<u32>,
    pub picture: Option<DrawnPicture>,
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
            picture: self.picture.or(other.picture),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WindowFrame<'a> {
    pub window: Window,
    pub size: (u32, u32),
    pub scene: &'a Scene,
    pub layout: ScreenLayout,
    pub mode: OutputMode,
    pub filter: FilterMode,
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
    present: PresentPipeline,
    targets: [Targets; 2],
    creations: Vec<Creation>,
    refused: Vec<Refusal>,
    models: ModelCache,
    palettes: PaletteBuffer,
    palette: Palette,
    timer: GpuTimer,
    rehearsal: Option<Rehearsal>,
}

impl Renderer {
    pub fn new(ctx: GpuContext, format: wgpu::TextureFormat, atlas: &MaskImage) -> Self {
        let overlay = OverlayPipeline::new(&ctx, format, atlas);
        Self {
            pipeline: DsPipeline::new(&ctx.device, format),
            layers: [overlay.layer(&ctx.device), overlay.layer(&ctx.device)],
            present: PresentPipeline::new(&ctx.device, format),
            targets: Default::default(),
            creations: Vec::new(),
            refused: Vec::new(),
            overlay,
            models: ModelCache::new(&ctx),
            palettes: PaletteBuffer::default(),
            palette: Palette::default(),
            timer: GpuTimer::new(&ctx.device, &ctx.queue),
            rehearsal: None,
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
                self.palette.clear();
                let pose = instance.pose.as_deref().unwrap_or_default();
                model
                    .skeleton
                    .palette(pose, instance.transform, &mut self.palette);
                self.palettes.write(&self.ctx.queue, index, &self.palette);
            }
        }
        if filter == FilterMode::Detailed {
            let ids = scene.instances.iter().map(|instance| instance.model);
            self.models
                .upscale_textures(&self.ctx, &mut self.pipeline, ids);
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
        let window = frame.window.index();
        self.layers[window].prepare(&self.ctx, frame.overlay, surface.size());
        let cameras = frame.scene.cameras;
        let passes = scene_passes(frame.mode, surface.size(), frame.layout, cameras);
        self.keep_targets(frame, &passes);
        let target = swapchain_frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                format: Some(surface.format()),
                ..wgpu::TextureViewDescriptor::default()
            });
        let span = self.timer.next_span();
        let picture = Picture {
            frame,
            passes: &passes,
            targets: [0, 1].map(|slot| self.targets[window].find(slot, passes[slot].as_ref()?)),
            overlay: Some(&self.layers[window]),
            timer: self.timer.intervals().zip(span),
        };
        let stats = self.encode(&mut encoded.encoder, &target, &picture);
        encoded.targets.push(swapchain_frame);
        Some(stats)
    }

    pub fn submit(&mut self, mut encoded: EncodedFrame) -> Vec<SwapchainFrame> {
        if !encoded.targets.is_empty() {
            self.timer.resolve(&mut encoded.encoder);
            self.ctx
                .queue
                .submit(core::iter::once(encoded.encoder.finish()));
        }
        encoded.targets
    }

    pub fn memory(&self) -> (u32, u64) {
        let attachments: u32 = self.targets.iter().map(Targets::textures).sum();
        let layers: u64 = self.layers.iter().map(OverlayLayer::buffer_bytes).sum();
        let rehearsal = self.rehearsal.as_ref();
        let rehearsed = rehearsal.map_or((0, 0), |r| (r.textures(), r.bytes()));
        let textures = self.models.texture_count() + (attachments + rehearsed.0) as usize + 1;
        (
            u32::try_from(textures).unwrap_or(u32::MAX),
            self.models.bytes()
                + self.palettes.bytes()
                + self.timer.allocated_bytes()
                + self.targets.iter().map(Targets::bytes).sum::<u64>()
                + layers
                + rehearsed.1
                + self.overlay.atlas_bytes
                + self.pipeline.uniform_bytes(),
        )
    }
}
