use std::rc::Rc;

use wgpu::util::DeviceExt;

use crate::context::GpuContext;
use crate::gpu_texture::{GpuTexture, TextureCache, TextureKey};
use crate::model::{
    AddressMode, CullMode, Draw, IndexData, MaterialState, MaterialTexture, ModelMesh,
    OPAQUE_ALPHA, Skeleton,
};
use crate::pipeline::{
    COLOR_TEXEL_BYTES, DsPipeline, FilterMode, MATERIAL_STRIDE, MaterialUniforms, Phase,
    PipelineKey, SamplerKey,
};

const MIN_UPSCALE_COST: u64 = 1 << 14;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DrawStats {
    pub draw_calls: u32,
    pub triangles: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuDraw {
    pub key: PipelineKey,
    pub material: usize,
    pub indices: core::ops::Range<u32>,
}

#[derive(Debug)]
struct GpuMaterial {
    key: Option<TextureKey>,
    texture: Rc<GpuTexture>,
    upscaled: Option<Rc<GpuTexture>>,
    address_s: AddressMode,
    address_t: AddressMode,
}

impl GpuMaterial {
    fn new(
        material: Option<&MaterialState>,
        key: Option<TextureKey>,
        texture: Rc<GpuTexture>,
    ) -> Self {
        Self {
            key,
            texture,
            upscaled: None,
            address_s: material.map_or(AddressMode::Clamp, |m| m.address_s),
            address_t: material.map_or(AddressMode::Clamp, |m| m.address_t),
        }
    }
}

#[derive(Debug)]
pub struct GpuModel {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_format: wgpu::IndexFormat,
    uniforms: wgpu::Buffer,
    materials: Vec<GpuMaterial>,
    groups: Vec<wgpu::BindGroup>,
    filter: Option<FilterMode>,
    pub opaque: Vec<GpuDraw>,
    pub translucent: Vec<GpuDraw>,
    pub skeleton: Skeleton,
}

impl GpuModel {
    pub fn upload(
        ctx: &GpuContext,
        cache: &mut TextureCache,
        rom: u32,
        mesh: &ModelMesh,
        textures: &[Option<MaterialTexture>],
    ) -> Option<Self> {
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            return None;
        }
        let buffer = |label, contents: &[u8], usage| {
            ctx.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents,
                    usage,
                })
        };
        let texture_of = |index: usize| textures.get(index).and_then(Option::as_ref);
        let materials = (0..=mesh.materials.len())
            .map(|index| {
                let texture = cache.get(ctx, rom, texture_of(index));
                let key = texture_of(index).map(|texture| TextureKey {
                    rom,
                    id: texture.id,
                });
                GpuMaterial::new(mesh.materials.get(index), key, texture)
            })
            .collect();
        let (opaque, translucent) = gpu_draws(mesh, |material| {
            texture_of(material).is_some_and(|texture| texture.partial_alpha)
        });
        Some(Self {
            vertices: buffer(
                "ds_vertices",
                bytemuck::cast_slice(&mesh.vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                "ds_indices",
                &padded(mesh.indices.as_bytes()),
                wgpu::BufferUsages::INDEX,
            ),
            index_format: match mesh.indices {
                IndexData::U16(_) => wgpu::IndexFormat::Uint16,
                IndexData::U32(_) => wgpu::IndexFormat::Uint32,
            },
            uniforms: buffer(
                "ds_materials",
                &material_bytes(mesh),
                wgpu::BufferUsages::UNIFORM,
            ),
            materials,
            groups: Vec::new(),
            filter: None,
            opaque,
            translucent,
            skeleton: mesh.skeleton.clone(),
        })
    }

    pub fn set_filter(&mut self, ctx: &GpuContext, pipeline: &mut DsPipeline, filter: FilterMode) {
        if self.filter == Some(filter) {
            return;
        }
        self.groups = (0..self.materials.len())
            .map(|index| self.bind(ctx, pipeline, index, filter))
            .collect();
        self.filter = Some(filter);
    }

    fn bind(
        &self,
        ctx: &GpuContext,
        pipeline: &mut DsPipeline,
        index: usize,
        filter: FilterMode,
    ) -> wgpu::BindGroup {
        let material = &self.materials[index];
        let (texture, filter) = match (filter, &material.upscaled) {
            (FilterMode::Detailed, Some(upscaled)) => (upscaled, filter),
            (FilterMode::Detailed, None) => (&material.texture, FilterMode::LinearSmooth),
            _ => (&material.texture, filter),
        };
        let sampler = pipeline.sampler(
            &ctx.device,
            SamplerKey {
                address_s: material.address_s,
                address_t: material.address_t,
                filter,
            },
        );
        ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ds_material_bg"),
            layout: &pipeline.material_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&texture.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniforms,
                        offset: (index * MATERIAL_STRIDE) as u64,
                        size: wgpu::BufferSize::new(size_of::<MaterialUniforms>() as u64),
                    }),
                },
            ],
        })
    }

    pub fn upscale_textures(
        &mut self,
        ctx: &GpuContext,
        (pipeline, cache): (&mut DsPipeline, &mut TextureCache),
        encoder: &mut wgpu::CommandEncoder,
        cost: &mut u64,
    ) {
        for index in 0..self.materials.len() {
            let material = &self.materials[index];
            let (Some(key), None) = (material.key, &material.upscaled) else {
                continue;
            };
            if *cost == 0 {
                return;
            }
            let address = (material.address_s, material.address_t);
            let sampler = SamplerKey {
                address_s: address.0,
                address_t: address.1,
                filter: FilterMode::NearestDs,
            };
            let source = Rc::clone(&material.texture);
            let upscaled = cache.upscaled(key, address, || {
                let sampler = pipeline.sampler(&ctx.device, sampler);
                let texels = source.bytes / COLOR_TEXEL_BYTES;
                *cost = cost.saturating_sub(texels.max(MIN_UPSCALE_COST));
                pipeline.upscaler.upscale(ctx, encoder, &source, &sampler)
            });
            self.materials[index].upscaled = Some(upscaled);
            self.groups[index] = self.bind(ctx, pipeline, index, FilterMode::Detailed);
        }
    }

    pub fn buffer_bytes(&self) -> u64 {
        self.vertices.size() + self.indices.size() + self.uniforms.size()
    }

    pub fn bind_geometry(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), self.index_format);
    }

    pub fn material_group(&self, material: usize) -> Option<&wgpu::BindGroup> {
        self.groups.get(material)
    }
}

fn material_bytes(mesh: &ModelMesh) -> Vec<u8> {
    let mut bytes = Vec::with_capacity((mesh.materials.len() + 1) * MATERIAL_STRIDE);
    for material in mesh.materials.iter().map(Some).chain([None]) {
        bytes.extend_from_slice(bytemuck::bytes_of(&MaterialUniforms::new(material)));
        bytes.resize(bytes.len().next_multiple_of(MATERIAL_STRIDE), 0);
    }
    bytes
}

fn gpu_draws(
    mesh: &ModelMesh,
    partial_alpha: impl Fn(usize) -> bool,
) -> (Vec<GpuDraw>, Vec<GpuDraw>) {
    let mut opaque = Vec::new();
    let mut translucent = Vec::new();
    for draw in mesh.draws.iter().filter(|draw| mesh.is_drawn(draw)) {
        let entry = |phase| gpu_draw(mesh, draw, phase);
        let translucent_polygon = mesh.material(draw).is_some_and(|m| m.alpha < OPAQUE_ALPHA);
        if translucent_polygon {
            translucent.push(entry(Phase::Blended));
        } else if draw.material.is_some_and(|m| partial_alpha(usize::from(m))) {
            translucent.extend([entry(Phase::Solid), entry(Phase::Blended)]);
        } else {
            opaque.push(entry(Phase::Opaque));
        }
    }
    (opaque, translucent)
}

fn gpu_draw(mesh: &ModelMesh, draw: &Draw, phase: Phase) -> GpuDraw {
    GpuDraw {
        key: PipelineKey {
            cull: mesh.material(draw).map_or(CullMode::None, |m| m.cull),
            phase,
        },
        material: draw.material.map_or(mesh.materials.len(), usize::from),
        indices: draw.indices.clone(),
    }
}

fn padded(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out.resize(bytes.len().next_multiple_of(4), 0);
    out
}
