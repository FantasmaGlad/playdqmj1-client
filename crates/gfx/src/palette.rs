use crate::context::GpuContext;
use crate::model::Palette;
use crate::pipeline::{DsPipeline, PALETTE_BYTES};

const MATRIX_KINDS: u64 = 2;

#[derive(Debug, Default)]
pub struct PaletteBuffer {
    gpu: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    capacity: usize,
}

impl PaletteBuffer {
    pub fn reserve(&mut self, ctx: &GpuContext, pipeline: &DsPipeline, palettes: usize) {
        if palettes <= self.capacity {
            return;
        }
        self.capacity = palettes.next_power_of_two();
        let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ds_palettes"),
            size: PALETTE_BYTES * MATRIX_KINDS * self.capacity as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ds_palettes_bg"),
            layout: &pipeline.palette_layout,
            entries: &[0, 1].map(|binding| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: u64::from(binding) * PALETTE_BYTES,
                    size: wgpu::BufferSize::new(PALETTE_BYTES),
                }),
            }),
        });
        self.gpu = Some((buffer, group));
    }

    pub fn write(&self, queue: &wgpu::Queue, index: usize, palette: &Palette) {
        if let Some((buffer, _)) = self.gpu.as_ref() {
            let offset = PALETTE_BYTES * MATRIX_KINDS * index as u64;
            queue.write_buffer(buffer, offset, bytemuck::cast_slice(&palette.positions));
            let normals = bytemuck::cast_slice(&palette.normals);
            queue.write_buffer(buffer, offset + PALETTE_BYTES, normals);
        }
    }

    pub fn bind(&self, pass: &mut wgpu::RenderPass<'_>, group: u32, index: usize) {
        if let Some((_, palettes)) = self.gpu.as_ref() {
            let offset = (PALETTE_BYTES * MATRIX_KINDS) as u32 * index as u32;
            pass.set_bind_group(group, palettes, &[offset; MATRIX_KINDS as usize]);
        }
    }

    pub fn bytes(&self) -> u64 {
        self.gpu.as_ref().map_or(0, |(buffer, _)| buffer.size())
    }
}
