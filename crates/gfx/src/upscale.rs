use crate::context::GpuContext;
use crate::gpu_texture::GpuTexture;
use crate::pipeline::{COLOR_TEXEL_BYTES, COLOR_TEXTURE_FORMAT};
use crate::present::{PresentPipeline, Scaling};

pub const UPSCALE_SHADER_WGSL: &str = include_str!("upscale.wgsl");
const FACTORS: [u32; 2] = [4, 2];
const MAX_SIZE: u32 = 2_048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpscaledSize {
    width: u32,
    height: u32,
    levels: u32,
}

impl UpscaledSize {
    pub fn of(source: &GpuTexture) -> Self {
        let largest = source.width.max(source.height);
        let factor = FACTORS
            .into_iter()
            .find(|factor| largest * factor <= MAX_SIZE)
            .unwrap_or(1);
        Self {
            width: source.width * factor,
            height: source.height * factor,
            levels: (largest * factor).ilog2() + 1,
        }
    }

    pub fn bytes(self) -> u64 {
        let side = |size: u32, level: u32| u64::from((size >> level).max(1));
        let texels = (0..self.levels).map(|n| side(self.width, n) * side(self.height, n));
        texels.sum::<u64>() * COLOR_TEXEL_BYTES
    }
}

#[derive(Debug)]
pub struct Upscaler {
    enlarge: PresentPipeline,
    halve: PresentPipeline,
}

impl Upscaler {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            enlarge: PresentPipeline::with_shader(
                device,
                COLOR_TEXTURE_FORMAT,
                UPSCALE_SHADER_WGSL,
            ),
            halve: PresentPipeline::new(device, COLOR_TEXTURE_FORMAT),
        }
    }

    pub fn upscale(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        source: &GpuTexture,
        sampler: &wgpu::Sampler,
    ) -> GpuTexture {
        let size = UpscaledSize::of(source);
        let texture = mipmapped(&ctx.device, size);
        let level = |level| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..wgpu::TextureViewDescriptor::default()
            })
        };
        let picture = self
            .enlarge
            .bind_sampled(&ctx.device, &source.view, sampler);
        fill(encoder, &level(0), &self.enlarge, &picture);
        for index in 1..size.levels {
            let above = self
                .halve
                .bind(&ctx.device, &level(index - 1), Scaling::Average);
            fill(encoder, &level(index), &self.halve, &above);
        }
        GpuTexture {
            view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            width: size.width,
            height: size.height,
            bytes: size.bytes(),
        }
    }
}

fn mipmapped(device: &wgpu::Device, size: UpscaledSize) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ds_texture_upscaled"),
        size: wgpu::Extent3d {
            width: size.width,
            height: size.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: size.levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR_TEXTURE_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn fill(
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    pipeline: &PresentPipeline,
    picture: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("ds_texture_upscale"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        occlusion_query_set: None,
        timestamp_writes: None,
        multiview_mask: None,
    });
    pipeline.draw(&mut pass, picture);
}
