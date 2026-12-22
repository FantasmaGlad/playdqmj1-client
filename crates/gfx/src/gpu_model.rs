use std::collections::HashSet;
use std::rc::Rc;

use crate::context::GpuContext;
use crate::gpu_texture::{GpuTexture, TextureCache, TextureKey, UpscaledKey};
use crate::model::{
    AddressMode, CullMode, Draw, MaterialState, MaterialTexture, ModelMesh, OPAQUE_ALPHA, Skeleton,
};
use crate::pipeline::{
    COLOR_TEXEL_BYTES, DsPipeline, FilterMode, MATERIAL_STRIDE, MaterialUniforms, Phase,
    PipelineKey, SamplerKey,
};
use crate::upscale::UpscaledSize;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpscaleBudget {
    pub cost: u64,
    pub bytes: u64,
    pub may_grow: bool,
}

#[derive(Debug)]
enum Detail {
    Waiting,
    Upscaled(Rc<GpuTexture>),
    OverBudget,
}

#[derive(Debug)]
struct GpuMaterial {
    key: Option<TextureKey>,
    texture: Rc<GpuTexture>,
    detail: Detail,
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
            detail: Detail::Waiting,
            address_s: material.map_or(AddressMode::Clamp, |m| m.address_s),
            address_t: material.map_or(AddressMode::Clamp, |m| m.address_t),
        }
    }

    fn waiting(&self) -> Option<UpscaledKey> {
        let key = self.key?;
        matches!(self.detail, Detail::Waiting).then_some((key, self.address_s, self.address_t))
    }
}

#[derive(Debug)]
pub struct GpuModel {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    uniforms: wgpu::Buffer,
    materials: Vec<GpuMaterial>,
    groups: [Vec<wgpu::BindGroup>; FilterMode::ALL.len()],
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
            let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: contents.len() as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            ctx.queue.write_buffer(&buffer, 0, contents);
            buffer
        };
        let materials = gpu_materials(ctx, cache, rom, mesh, textures);
        let mut draws = SortedDraws::new(mesh, textures);
        let indices = draws.pack(&mesh.indices);
        Some(Self {
            vertices: buffer(
                "ds_vertices",
                bytemuck::cast_slice(&mesh.vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                "ds_indices",
                &padded(bytemuck::cast_slice(&indices).to_vec()),
                wgpu::BufferUsages::INDEX,
            ),
            uniforms: buffer(
                "ds_materials",
                &material_bytes(mesh),
                wgpu::BufferUsages::UNIFORM,
            ),
            materials,
            groups: [const { Vec::new() }; FilterMode::ALL.len()],
            opaque: draws.opaque,
            translucent: draws.translucent,
            skeleton: mesh.skeleton.clone(),
        })
    }

    pub const fn has_filter(&self, filter: FilterMode) -> bool {
        !self.groups[filter.index()].is_empty()
    }

    pub fn add_filter(&mut self, ctx: &GpuContext, pipeline: &mut DsPipeline, filter: FilterMode) {
        if self.has_filter(filter) {
            return;
        }
        let groups = (0..self.materials.len())
            .map(|index| self.bind(ctx, pipeline, index, filter))
            .collect();
        self.groups[filter.index()] = groups;
    }

    pub fn drop_filter(&mut self, filter: FilterMode) {
        self.groups[filter.index()] = Vec::new();
        if filter == FilterMode::Detailed {
            for material in &mut self.materials {
                material.detail = Detail::Waiting;
            }
        }
    }

    pub fn is_detailed(&self) -> bool {
        self.has_filter(FilterMode::Detailed)
            && self
                .materials
                .iter()
                .all(|material| material.waiting().is_none())
    }

    pub fn over_budget(&self) -> usize {
        let materials = self.materials.iter();
        materials
            .filter(|material| matches!(material.detail, Detail::OverBudget))
            .count()
    }

    pub fn missing_bytes(&self, cache: &TextureCache) -> u64 {
        let mut counted = HashSet::new();
        let missing = self.materials.iter().filter(|material| {
            let key = material.waiting();
            key.is_some_and(|key| cache.upscaled(key).is_none() && counted.insert(key))
        });
        missing
            .map(|material| UpscaledSize::of(&material.texture).bytes())
            .sum()
    }

    fn bind(
        &self,
        ctx: &GpuContext,
        pipeline: &mut DsPipeline,
        index: usize,
        filter: FilterMode,
    ) -> wgpu::BindGroup {
        let material = &self.materials[index];
        let (texture, filter) = match (filter, &material.detail) {
            (FilterMode::Detailed, Detail::Upscaled(upscaled)) => (upscaled, filter),
            (FilterMode::Detailed, _) => (&material.texture, FilterMode::LinearSmooth),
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
        budget: &mut UpscaleBudget,
    ) {
        if !self.has_filter(FilterMode::Detailed) {
            return;
        }
        for index in 0..self.materials.len() {
            let Some(key) = self.materials[index].waiting() else {
                continue;
            };
            if budget.cost == 0 {
                return;
            }
            let source = Rc::clone(&self.materials[index].texture);
            let upscaled = if let Some(known) = cache.upscaled(key) {
                known
            } else {
                let bytes = UpscaledSize::of(&source).bytes();
                if bytes > budget.bytes {
                    if budget.may_grow {
                        return;
                    }
                    self.materials[index].detail = Detail::OverBudget;
                    continue;
                }
                budget.bytes -= bytes;
                let texels = source.bytes / COLOR_TEXEL_BYTES;
                budget.cost = budget.cost.saturating_sub(texels.max(MIN_UPSCALE_COST));
                let sampler = SamplerKey {
                    address_s: key.1,
                    address_t: key.2,
                    filter: FilterMode::NearestDs,
                };
                let sampler = pipeline.sampler(&ctx.device, sampler);
                let copy = pipeline.upscaler.upscale(ctx, encoder, &source, &sampler);
                cache.insert_upscaled(key, copy)
            };
            self.materials[index].detail = Detail::Upscaled(upscaled);
            let group = self.bind(ctx, pipeline, index, FilterMode::Detailed);
            self.groups[FilterMode::Detailed.index()][index] = group;
        }
    }

    pub fn buffer_bytes(&self) -> u64 {
        self.vertices.size() + self.indices.size() + self.uniforms.size()
    }

    pub fn bind_geometry(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
    }

    pub fn material_group(&self, material: usize, filter: FilterMode) -> Option<&wgpu::BindGroup> {
        self.groups[filter.index()].get(material)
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

    fn pack(&mut self, indices: &[u16]) -> Vec<u16> {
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
