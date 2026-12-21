use playdqmj1_core::formats::g3d::texture::Rgba8Image;
use wgpu::util::DeviceExt;

use crate::context::GpuContext;
use crate::model::{AddressMode, CullMode, IndexData, ModelMesh};
use crate::pipeline::{
    COLOR_TEXEL_BYTES, COLOR_TEXTURE_FORMAT, DsPipeline, FilterMode, PipelineKey, SamplerKey,
};

const OPAQUE_ALPHA: u8 = 31;
const WHITE_TEXEL: [u8; 4] = [0xFF; 4];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DrawStats {
    pub draw_calls: u32,
    pub triangles: u32,
}

#[derive(Debug)]
struct GpuDraw {
    key: PipelineKey,
    bind_group: usize,
    indices: core::ops::Range<u32>,
}

#[derive(Debug)]
pub struct GpuModel {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_format: wgpu::IndexFormat,
    bind_groups: Vec<wgpu::BindGroup>,
    draws: Vec<GpuDraw>,
    pub texture_bytes: u64,
    pub texture_count: u32,
}

impl GpuModel {
    pub fn upload(
        ctx: &GpuContext,
        pipeline: &mut DsPipeline,
        mesh: &ModelMesh,
        textures: &[Option<Rgba8Image>],
        filter: FilterMode,
    ) -> Option<Self> {
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            return None;
        }
        let mut model = Self::with_buffers(ctx, mesh);
        let default_group = model.bind_texture(
            ctx,
            pipeline,
            &Rgba8Image {
                width: 1,
                height: 1,
                pixels: WHITE_TEXEL.to_vec(),
            },
            SamplerKey {
                address_s: AddressMode::Clamp,
                address_t: AddressMode::Clamp,
                filter,
            },
        );
        let material_groups: Vec<Option<usize>> = mesh
            .materials
            .iter()
            .zip(textures)
            .map(|(material, image)| {
                let key = SamplerKey {
                    address_s: material.address_s,
                    address_t: material.address_t,
                    filter,
                };
                image
                    .as_ref()
                    .map(|img| model.bind_texture(ctx, pipeline, img, key))
            })
            .collect();
        model.draws = gpu_draws(mesh, &material_groups, default_group);
        model.draws.sort_by_key(|draw| draw.key.translucent);
        Some(model)
    }

    fn with_buffers(ctx: &GpuContext, mesh: &ModelMesh) -> Self {
        let vertex_buffer = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ds_vertices"),
                contents: bytemuck::cast_slice(&mesh.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let index_buffer = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ds_indices"),
                contents: &padded(mesh.indices.as_bytes()),
                usage: wgpu::BufferUsages::INDEX,
            });
        let index_format = match mesh.indices {
            IndexData::U16(_) => wgpu::IndexFormat::Uint16,
            IndexData::U32(_) => wgpu::IndexFormat::Uint32,
        };
        Self {
            vertex_buffer,
            index_buffer,
            index_format,
            bind_groups: Vec::new(),
            draws: Vec::new(),
            texture_bytes: 0,
            texture_count: 0,
        }
    }

    fn bind_texture(
        &mut self,
        ctx: &GpuContext,
        pipeline: &mut DsPipeline,
        image: &Rgba8Image,
        key: SamplerKey,
    ) -> usize {
        let size = wgpu::Extent3d {
            width: u32::from(image.width),
            height: u32::from(image.height),
            depth_or_array_layers: 1,
        };
        let texture = ctx.device.create_texture_with_data(
            &ctx.queue,
            &wgpu::TextureDescriptor {
                label: Some("ds_texture"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COLOR_TEXTURE_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &image.pixels,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = pipeline.sampler(&ctx.device, key);
        let group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ds_texture_bg"),
            layout: &pipeline.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        self.texture_bytes += u64::from(size.width) * u64::from(size.height) * COLOR_TEXEL_BYTES;
        self.texture_count += 1;
        self.bind_groups.push(group);
        self.bind_groups.len() - 1
    }

    pub fn buffer_bytes(&self) -> u64 {
        self.vertex_buffer.size() + self.index_buffer.size()
    }

    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &DsPipeline,
        view: &wgpu::BindGroup,
    ) -> DrawStats {
        let mut stats = DrawStats::default();
        pass.set_bind_group(0, view, &[]);
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        pass.set_index_buffer(self.index_buffer.slice(..), self.index_format);
        for draw in &self.draws {
            let (Some(render), Some(group)) = (
                pipeline.pipeline(draw.key),
                self.bind_groups.get(draw.bind_group),
            ) else {
                continue;
            };
            pass.set_pipeline(render);
            pass.set_bind_group(1, group, &[]);
            pass.draw_indexed(draw.indices.clone(), 0, 0..1);
            stats.draw_calls += 1;
            stats.triangles += (draw.indices.end - draw.indices.start) / 3;
        }
        stats
    }
}

fn gpu_draws(
    mesh: &ModelMesh,
    material_groups: &[Option<usize>],
    default_group: usize,
) -> Vec<GpuDraw> {
    mesh.draws
        .iter()
        .filter_map(|draw| {
            let material = draw
                .material
                .and_then(|m| mesh.materials.get(usize::from(m)));
            let cull = material.map_or(CullMode::None, |m| m.cull);
            let group = draw
                .material
                .and_then(|m| material_groups.get(usize::from(m)).copied().flatten())
                .unwrap_or(default_group);
            (cull != CullMode::All).then(|| GpuDraw {
                key: PipelineKey {
                    cull,
                    translucent: material.is_some_and(|m| m.alpha < OPAQUE_ALPHA),
                },
                bind_group: group,
                indices: draw.indices.clone(),
            })
        })
        .collect()
}

fn padded(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out.resize(bytes.len().next_multiple_of(4), 0);
    out
}
