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

const MIN_UPSCALE_COST: u64 = 1 << 15;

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

impl GpuDraw {
    const fn state(&self) -> (PipelineKey, usize) {
        (self.key, self.material)
    }
}

#[derive(Debug)]
struct GpuMaterial {
    key: Option<TextureKey>,
    texture: Rc<GpuTexture>,
    upscaled: Option<Rc<GpuTexture>>,
    address_s: AddressMode,
    address_t: AddressMode,
    group: Option<wgpu::BindGroup>,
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
            group: None,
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
        let materials = gpu_materials(ctx, cache, rom, mesh, textures);
        let mut draws = SortedDraws::new(mesh, textures);
        let (indices, index_format) = draws.pack_indices(&mesh.indices);
        Some(Self {
            vertices: buffer(
                "ds_vertices",
                bytemuck::cast_slice(&mesh.vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer("ds_indices", &padded(indices), wgpu::BufferUsages::INDEX),
            index_format,
            uniforms: buffer(
                "ds_materials",
                &material_bytes(mesh),
                wgpu::BufferUsages::UNIFORM,
            ),
            materials,
            filter: None,
            opaque: draws.opaque,
            translucent: draws.translucent,
            skeleton: mesh.skeleton.clone(),
        })
    }

    pub fn set_filter(&mut self, ctx: &GpuContext, pipeline: &mut DsPipeline, filter: FilterMode) {
        if self.filter == Some(filter) {
            return;
        }
        for index in 0..self.materials.len() {
            let group = self.bind(ctx, pipeline, index, filter);
            self.materials[index].group = Some(group);
        }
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
        if self.filter != Some(FilterMode::Detailed) {
            return;
        }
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
            let group = self.bind(ctx, pipeline, index, FilterMode::Detailed);
            self.materials[index].group = Some(group);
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
        self.materials.get(material)?.group.as_ref()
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

fn gpu_materials(
    ctx: &GpuContext,
    cache: &mut TextureCache,
    rom: u32,
    mesh: &ModelMesh,
    textures: &[Option<MaterialTexture>],
) -> Vec<GpuMaterial> {
    let texture_of = |index: usize| textures.get(index).and_then(Option::as_ref);
    (0..=mesh.materials.len())
        .map(|index| {
            let texture = cache.get(ctx, rom, texture_of(index));
            let key = texture_of(index).map(|texture| TextureKey {
                rom,
                id: texture.id,
            });
            GpuMaterial::new(mesh.materials.get(index), key, texture)
        })
        .collect()
}

#[derive(Debug, Default)]
struct SortedDraws {
    opaque: Vec<GpuDraw>,
    translucent: Vec<GpuDraw>,
}

impl SortedDraws {
    fn new(mesh: &ModelMesh, textures: &[Option<MaterialTexture>]) -> Self {
        let first_alike = first_alike(mesh, textures);
        let texture_of = |index: u8| textures.get(usize::from(index)).and_then(Option::as_ref);
        let mut draws = Self::default();
        for draw in mesh.draws.iter().filter(|draw| mesh.is_drawn(draw)) {
            let material = draw
                .material
                .and_then(|index| first_alike.get(usize::from(index)).copied())
                .unwrap_or(mesh.materials.len());
            let entry = |phase| gpu_draw(mesh, draw, phase, material);
            if mesh.material(draw).is_some_and(|m| m.alpha < OPAQUE_ALPHA) {
                draws.translucent.push(entry(Phase::Blended));
            } else if draw
                .material
                .and_then(texture_of)
                .is_some_and(|texture| texture.partial_alpha)
            {
                let phases = [Phase::Solid, Phase::Blended];
                draws.translucent.extend(phases.map(entry));
            } else {
                draws.opaque.push(entry(Phase::Opaque));
            }
        }
        draws.opaque.sort_by_key(GpuDraw::state);
        draws
    }

    fn pack_indices(&mut self, indices: &IndexData) -> (Vec<u8>, wgpu::IndexFormat) {
        match indices {
            IndexData::U16(indices) => (
                bytemuck::cast_slice(&self.pack(indices)).to_vec(),
                wgpu::IndexFormat::Uint16,
            ),
            IndexData::U32(indices) => (
                bytemuck::cast_slice(&self.pack(indices)).to_vec(),
                wgpu::IndexFormat::Uint32,
            ),
        }
    }

    fn pack<T: Copy>(&mut self, indices: &[T]) -> Vec<T> {
        let mut packed = Vec::with_capacity(indices.len());
        for list in [&mut self.opaque, &mut self.translucent] {
            let mut merged: Vec<GpuDraw> = Vec::with_capacity(list.len());
            for mut draw in list.drain(..) {
                let start = packed.len() as u32;
                let range = draw.indices.start as usize..draw.indices.end as usize;
                packed.extend_from_slice(&indices[range]);
                draw.indices = start..packed.len() as u32;
                match merged.last_mut() {
                    Some(last) if last.state() == draw.state() => {
                        last.indices.end = draw.indices.end;
                    }
                    _ => merged.push(draw),
                }
            }
            *list = merged;
        }
        packed
    }
}

fn first_alike(mesh: &ModelMesh, textures: &[Option<MaterialTexture>]) -> Vec<usize> {
    let bound = |index: usize| {
        let material = &mesh.materials[index];
        (
            textures.get(index).and_then(Option::as_ref).map(|t| t.id),
            (material.address_s, material.address_t),
            MaterialUniforms::new(Some(material)),
        )
    };
    let all: Vec<_> = (0..mesh.materials.len()).map(bound).collect();
    all.iter()
        .enumerate()
        .map(|(index, one)| all.iter().position(|other| other == one).unwrap_or(index))
        .collect()
}

fn gpu_draw(mesh: &ModelMesh, draw: &Draw, phase: Phase, material: usize) -> GpuDraw {
    GpuDraw {
        key: PipelineKey {
            cull: mesh.material(draw).map_or(CullMode::None, |m| m.cull),
            phase,
        },
        material,
        indices: draw.indices.clone(),
    }
}

fn padded(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
}
