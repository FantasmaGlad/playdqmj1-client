use crate::context::GpuContext;
use crate::math::Mat4;
use crate::pipeline::{DsPipeline, PALETTE_BYTES};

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
            size: PALETTE_BYTES * self.capacity as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ds_palettes_bg"),
            layout: &pipeline.palette_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(PALETTE_BYTES),
                }),
            }],
        });
        self.gpu = Some((buffer, group));
    }

    pub fn write(&self, queue: &wgpu::Queue, index: usize, matrices: &[Mat4]) {
        if let Some((buffer, _)) = self.gpu.as_ref() {
            let offset = PALETTE_BYTES * index as u64;
            queue.write_buffer(buffer, offset, bytemuck::cast_slice(matrices));
        }
    }

    pub fn bind(&self, pass: &mut wgpu::RenderPass<'_>, group: u32, index: usize) {
        if let Some((_, palettes)) = self.gpu.as_ref() {
            let offset = PALETTE_BYTES as u32 * index as u32;
            pass.set_bind_group(group, palettes, &[offset]);
        }
    }

    pub fn bytes(&self) -> u64 {
        self.gpu.as_ref().map_or(0, |(buffer, _)| buffer.size())
    }
}
