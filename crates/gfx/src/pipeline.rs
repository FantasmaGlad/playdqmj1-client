use bytemuck::{Pod, Zeroable};

use crate::math::Mat4;
use crate::model::{AddressMode, CullMode, MAX_MODEL_MATRICES, MaterialState, Vertex};
use crate::upscale::Upscaler;

pub const DS_SHADER_WGSL: &str = include_str!("shader.wgsl");
pub const COLOR_TEXTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const COLOR_TEXEL_BYTES: u64 = 4;
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const DEPTH_TEXEL_BYTES: u64 = 4;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct SceneUniforms {
    pub view_projection: [[f32; 4]; 4],
    pub fog_color: [f32; 4],
    pub fog_params: [f32; 4],
    pub light_direction: [[f32; 4]; 4],
    pub light_half: [[f32; 4]; 4],
    pub light_color: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct MaterialUniforms {
    pub diffuse: [f32; 4],
    pub ambient: [f32; 4],
    pub specular: [f32; 4],
    pub emission: [f32; 4],
    pub lights: [f32; 4],
    pub fog: [f32; 4],
}

impl MaterialUniforms {
    pub fn new(material: Option<&MaterialState>) -> Self {
        let color = |raw: [u8; 3]| {
            let [r, g, b] = raw.map(|v| f32::from(v) / 31.0);
            [r, g, b, 0.0]
        };
        let Some(material) = material else {
            return Self::zeroed();
        };
        Self {
            diffuse: color(material.diffuse),
            ambient: color(material.ambient),
            specular: color(material.specular),
            emission: color(material.emission),
            lights: [0, 1, 2, 3].map(|light| f32::from(material.lights >> light & 1)),
            fog: [f32::from(u8::from(material.fog)), 0.0, 0.0, 0.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FilterMode {
    NearestDs,
    LinearSmooth,
    Detailed,
}

impl FilterMode {
    pub const ALL: [Self; 3] = [Self::NearestDs, Self::LinearSmooth, Self::Detailed];

    pub const fn index(self) -> usize {
        match self {
            Self::NearestDs => 0,
            Self::LinearSmooth => 1,
            Self::Detailed => 2,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NearestDs => "nearest",
            Self::LinearSmooth | Self::Detailed => "linear",
        }
    }

    const fn wgpu(self) -> wgpu::FilterMode {
        match self {
            Self::NearestDs => wgpu::FilterMode::Nearest,
            Self::LinearSmooth | Self::Detailed => wgpu::FilterMode::Linear,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SamplerKey {
    pub address_s: AddressMode,
    pub address_t: AddressMode,
    pub filter: FilterMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Phase {
    Opaque,
    Solid,
    Blended,
}

impl Phase {
    const ALL: [Self; 3] = [Self::Opaque, Self::Solid, Self::Blended];

    const fn entry_point(self, samples: u32) -> &'static str {
        match self {
            Self::Opaque if samples > 1 => "fs_opaque_covered",
            Self::Opaque => "fs_opaque",
            Self::Solid => "fs_solid",
            Self::Blended => "fs_blended",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PipelineKey {
    pub cull: CullMode,
    pub phase: Phase,
}

const ANISOTROPY: u16 = 8;
const CULL_MODES: [CullMode; 3] = [CullMode::None, CullMode::Back, CullMode::Front];
pub const VIEW_SLOTS: usize = 4;
pub const MATERIAL_STRIDE: usize = 256;
pub const PALETTE_BYTES: u64 = (MAX_MODEL_MATRICES * size_of::<Mat4>()) as u64;

#[derive(Debug)]
pub struct ViewUniform {
    pub buffer: wgpu::Buffer,
    pub bind_group: wgpu::BindGroup,
}

#[derive(Debug)]
pub struct DsPipeline {
    pipelines: Vec<(PipelineKey, u32, wgpu::RenderPipeline)>,
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    samplers: Vec<(SamplerKey, wgpu::Sampler)>,
    pub views: Vec<ViewUniform>,
    pub material_layout: wgpu::BindGroupLayout,
    pub palette_layout: wgpu::BindGroupLayout,
    pub format: wgpu::TextureFormat,
    pub upscaler: Upscaler,
}

impl DsPipeline {
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let view_layout = uniform_layout(device, "ds_view_layout", &[false]);
        let material_layout = material_layout(device);
        let palette_layout = uniform_layout(device, "ds_palette_layout", &[true; 2]);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ds_shader"),
            source: wgpu::ShaderSource::Wgsl(DS_SHADER_WGSL.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ds_pipeline_layout"),
            bind_group_layouts: &[
                Some(&view_layout),
                Some(&material_layout),
                Some(&palette_layout),
            ],
            immediate_size: 0,
        });
        let views = (0..VIEW_SLOTS)
            .map(|_| {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("ds_view_uniforms"),
                    size: size_of::<SceneUniforms>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("ds_view_bg"),
                    layout: &view_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buffer.as_entire_binding(),
                    }],
                });
                ViewUniform { buffer, bind_group }
            })
            .collect();
        Self {
            pipelines: Vec::new(),
            shader,
            layout,
            samplers: Vec::new(),
            views,
            material_layout,
            palette_layout,
            format: target_format,
            upscaler: Upscaler::new(device),
        }
    }

    pub fn write_view(
        &self,
        queue: &wgpu::Queue,
        slot: usize,
        uniforms: &SceneUniforms,
    ) -> Option<&wgpu::BindGroup> {
        let view = self.views.get(slot)?;
        queue.write_buffer(&view.buffer, 0, bytemuck::bytes_of(uniforms));
        Some(&view.bind_group)
    }

    pub fn uniform_bytes(&self) -> u64 {
        self.views.iter().map(|view| view.buffer.size()).sum()
    }

    pub fn prepare(&mut self, device: &wgpu::Device, samples: u32) {
        if self.pipelines.iter().any(|(_, count, _)| *count == samples) {
            return;
        }
        for cull in CULL_MODES {
            for phase in Phase::ALL {
                let key = PipelineKey { cull, phase };
                let pipeline = self.create_render_pipeline(device, key, samples);
                self.pipelines.push((key, samples, pipeline));
            }
        }
    }

    pub fn pipeline(&self, key: PipelineKey, samples: u32) -> Option<&wgpu::RenderPipeline> {
        self.pipelines
            .iter()
            .find(|(candidate, count, _)| *candidate == key && *count == samples)
            .map(|(_, _, pipeline)| pipeline)
    }

    pub fn sampler(&mut self, device: &wgpu::Device, key: SamplerKey) -> wgpu::Sampler {
        if let Some((_, sampler)) = self.samplers.iter().find(|(k, _)| *k == key) {
            return sampler.clone();
        }
        let address = |mode| match mode {
            AddressMode::Clamp => wgpu::AddressMode::ClampToEdge,
            AddressMode::Repeat => wgpu::AddressMode::Repeat,
            AddressMode::Mirror => wgpu::AddressMode::MirrorRepeat,
        };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ds_sampler"),
            address_mode_u: address(key.address_s),
            address_mode_v: address(key.address_t),
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: key.filter.wgpu(),
            min_filter: key.filter.wgpu(),
            mipmap_filter: if key.filter == FilterMode::Detailed {
                wgpu::MipmapFilterMode::Linear
            } else {
                wgpu::MipmapFilterMode::Nearest
            },
            anisotropy_clamp: if key.filter == FilterMode::Detailed {
                ANISOTROPY
            } else {
                1
            },
            ..wgpu::SamplerDescriptor::default()
        });
        self.samplers.push((key, sampler.clone()));
        sampler
    }
}

fn uniform_entry(binding: u32, has_dynamic_offset: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset,
            min_binding_size: None,
        },
        count: None,
    }
}

fn uniform_layout(device: &wgpu::Device, label: &str, dynamic: &[bool]) -> wgpu::BindGroupLayout {
    let entries: Vec<wgpu::BindGroupLayoutEntry> = (0..)
        .zip(dynamic)
        .map(|(binding, dynamic)| uniform_entry(binding, *dynamic))
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    })
}

fn material_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ds_material_layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            uniform_entry(2, false),
        ],
    })
}

const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
    0 => Float32x3,
    1 => Float32x3,
    2 => Float32x2,
    3 => Unorm8x4,
    4 => Uint8x4,
];

impl DsPipeline {
    fn create_render_pipeline(
        &self,
        device: &wgpu::Device,
        key: PipelineKey,
        samples: u32,
    ) -> wgpu::RenderPipeline {
        let cull_mode = match key.cull {
            CullMode::Back => Some(wgpu::Face::Back),
            CullMode::Front => Some(wgpu::Face::Front),
            CullMode::None | CullMode::All => None,
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ds_render_pipeline"),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &VERTEX_ATTRIBUTES,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode,
                ..wgpu::PrimitiveState::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(key.phase != Phase::Blended),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: samples,
                alpha_to_coverage_enabled: samples > 1 && key.phase == Phase::Opaque,
                ..wgpu::MultisampleState::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some(key.phase.entry_point(samples)),
                targets: &[Some(wgpu::ColorTargetState {
                    format: self.format,
                    blend: (key.phase == Phase::Blended)
                        .then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}
