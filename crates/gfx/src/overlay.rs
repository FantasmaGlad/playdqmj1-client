use core::ops::Range;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::context::GpuContext;
use crate::pipeline::DEPTH_FORMAT;

pub const OVERLAY_SHADER_WGSL: &str = include_str!("overlay.wgsl");
const MASK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
const SCREEN_UNIFORM_BYTES: u64 = 16;
const MIN_QUAD_CAPACITY: u64 = 256;
const VERTICES_PER_QUAD: u32 = 6;
const TRIANGLES_PER_QUAD: u32 = 2;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Pod, Zeroable)]
pub struct OverlayQuad {
    pub rect: [i16; 4],
    pub texels: [u8; 4],
    pub color: [u8; 4],
}

pub type OverlayVertex = OverlayQuad;

pub fn changed_range(previous: &[OverlayQuad], next: &[OverlayQuad]) -> Option<Range<usize>> {
    let same = previous
        .iter()
        .zip(next)
        .take_while(|(before, after)| before == after)
        .count();
    (same < next.len()).then_some(same..next.len())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaskImage {
    pub width: u32,
    pub height: u32,
    pub coverage: Vec<u8>,
}

#[derive(Debug)]
pub struct OverlayPipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    atlas: wgpu::TextureView,
    sampler: wgpu::Sampler,
    atlas_size: [f32; 2],
    pub atlas_bytes: u64,
}

#[derive(Debug)]
pub struct OverlayLayer {
    bind_group: wgpu::BindGroup,
    screen: wgpu::Buffer,
    quads: wgpu::Buffer,
    capacity: u64,
    count: u32,
    uploaded: Vec<OverlayQuad>,
    uploaded_size: Option<(u32, u32)>,
    atlas_size: [f32; 2],
}

const QUAD_ATTRIBUTES: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
    0 => Sint16x4,
    1 => Uint8x4,
    2 => Unorm8x4,
];

impl OverlayPipeline {
    pub fn new(ctx: &GpuContext, format: wgpu::TextureFormat, atlas: &MaskImage) -> Self {
        let device = &ctx.device;
        let layout = bind_group_layout(device);
        Self {
            pipeline: render_pipeline(device, &layout, format),
            layout,
            atlas: atlas_view(ctx, atlas),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("overlay_sampler"),
                ..wgpu::SamplerDescriptor::default()
            }),
            atlas_size: [atlas.width as f32, atlas.height as f32],
            atlas_bytes: u64::from(atlas.width) * u64::from(atlas.height),
        }
    }

    pub fn layer(&self, device: &wgpu::Device) -> OverlayLayer {
        let screen = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("overlay_screen"),
            size: SCREEN_UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("overlay_bg"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: screen.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.atlas),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        OverlayLayer {
            bind_group,
            screen,
            quads: quad_buffer(device, MIN_QUAD_CAPACITY),
            capacity: MIN_QUAD_CAPACITY,
            count: 0,
            uploaded: Vec::new(),
            uploaded_size: None,
            atlas_size: self.atlas_size,
        }
    }
}

impl OverlayLayer {
    pub fn prepare(&mut self, ctx: &GpuContext, quads: &[OverlayQuad], size: (u32, u32)) {
        self.count = u32::try_from(quads.len()).unwrap_or(0);
        if self.count == 0 {
            return;
        }
        let needed = quads.len() as u64;
        if needed > self.capacity {
            self.capacity = needed.next_power_of_two();
            self.quads = quad_buffer(&ctx.device, self.capacity);
            self.uploaded.clear();
        }
        self.upload_size(ctx, size);
        let Some(range) = changed_range(&self.uploaded, quads) else {
            return;
        };
        let offset = (range.start * size_of::<OverlayQuad>()) as u64;
        ctx.queue.write_buffer(
            &self.quads,
            offset,
            bytemuck::cast_slice(&quads[range.clone()]),
        );
        self.uploaded.truncate(range.start);
        self.uploaded.extend_from_slice(&quads[range]);
    }

    fn upload_size(&mut self, ctx: &GpuContext, size: (u32, u32)) {
        if self.uploaded_size == Some(size) {
            return;
        }
        let [atlas_width, atlas_height] = self.atlas_size;
        let screen = [
            size.0.max(1) as f32,
            size.1.max(1) as f32,
            atlas_width,
            atlas_height,
        ];
        ctx.queue
            .write_buffer(&self.screen, 0, bytemuck::cast_slice(&screen));
        self.uploaded_size = Some(size);
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, pipeline: &OverlayPipeline) -> u32 {
        if self.count == 0 {
            return 0;
        }
        pass.set_pipeline(&pipeline.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.quads.slice(..));
        pass.draw(0..VERTICES_PER_QUAD, 0..self.count);
        self.count * TRIANGLES_PER_QUAD
    }

    pub fn buffer_bytes(&self) -> u64 {
        self.quads.size() + self.screen.size()
    }
}

fn quad_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("overlay_quads"),
        size: capacity * size_of::<OverlayQuad>() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn atlas_view(ctx: &GpuContext, atlas: &MaskImage) -> wgpu::TextureView {
    let texture = ctx.device.create_texture_with_data(
        &ctx.queue,
        &wgpu::TextureDescriptor {
            label: Some("overlay_atlas"),
            size: wgpu::Extent3d {
                width: atlas.width,
                height: atlas.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: MASK_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &atlas.coverage,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("overlay_layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

fn render_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("overlay_shader"),
        source: wgpu::ShaderSource::Wgsl(OVERLAY_SHADER_WGSL.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("overlay_pipeline_layout"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("overlay_pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<OverlayQuad>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &QUAD_ATTRIBUTES,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        multiview_mask: None,
        cache: None,
    })
}
