use std::collections::HashMap;
use std::rc::Rc;

use playdqmj1_core::formats::g3d::texture::Rgba8Image;
use wgpu::util::DeviceExt;

use crate::context::GpuContext;
use crate::model::{AddressMode, MaterialTexture, TextureId};
use crate::pipeline::{COLOR_TEXEL_BYTES, COLOR_TEXTURE_FORMAT};

const WHITE_TEXEL: [u8; 4] = [0xFF; 4];

#[derive(Debug)]
pub struct GpuTexture {
    pub view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextureKey {
    pub rom: u32,
    pub id: TextureId,
}

pub type UpscaledKey = (TextureKey, AddressMode, AddressMode);

#[derive(Debug)]
pub struct TextureCache {
    textures: HashMap<TextureKey, Rc<GpuTexture>>,
    upscaled: HashMap<UpscaledKey, Rc<GpuTexture>>,
    white: Rc<GpuTexture>,
}

impl TextureCache {
    pub fn new(ctx: &GpuContext) -> Self {
        let white = Rgba8Image {
            width: 1,
            height: 1,
            pixels: WHITE_TEXEL.to_vec(),
        };
        Self {
            textures: HashMap::new(),
            upscaled: HashMap::new(),
            white: Rc::new(GpuTexture::upload(ctx, &white)),
        }
    }

    pub fn get(
        &mut self,
        ctx: &GpuContext,
        rom: u32,
        texture: Option<&MaterialTexture>,
    ) -> Rc<GpuTexture> {
        let Some(texture) = texture else {
            return Rc::clone(&self.white);
        };
        let cached = self
            .textures
            .entry(TextureKey {
                rom,
                id: texture.id,
            })
            .or_insert_with(|| Rc::new(GpuTexture::upload(ctx, &texture.image)));
        Rc::clone(cached)
    }

    pub fn upscaled(&self, key: UpscaledKey) -> Option<Rc<GpuTexture>> {
        self.upscaled.get(&key).map(Rc::clone)
    }

    pub fn insert_upscaled(&mut self, key: UpscaledKey, texture: GpuTexture) -> Rc<GpuTexture> {
        let texture = Rc::new(texture);
        self.upscaled.insert(key, Rc::clone(&texture));
        texture
    }

    pub fn drop_unused(&mut self) {
        self.upscaled
            .retain(|_, texture| Rc::strong_count(texture) > 1);
        self.textures
            .retain(|_, texture| Rc::strong_count(texture) > 1);
    }

    pub fn len(&self) -> usize {
        self.textures.len() + self.upscaled.len() + 1
    }

    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }

    pub fn bytes(&self) -> u64 {
        let textures = self.textures.values().chain(self.upscaled.values());
        let textures = textures.chain([&self.white]);
        textures.map(|texture| texture.bytes).sum()
    }
}

impl GpuTexture {
    fn upload(ctx: &GpuContext, image: &Rgba8Image) -> Self {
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
            &premultiplied(&image.pixels),
        );
        Self {
            view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            width: size.width,
            height: size.height,
            bytes: u64::from(size.width) * u64::from(size.height) * COLOR_TEXEL_BYTES,
        }
    }
}

fn premultiplied(pixels: &[u8]) -> Vec<u8> {
    let scale = |color: u8, alpha: u8| ((u16::from(color) * u16::from(alpha) + 127) / 255) as u8;
    let texels = pixels.as_chunks::<4>().0;
    texels
        .iter()
        .flat_map(|&[r, g, b, a]| [scale(r, a), scale(g, a), scale(b, a), a])
        .collect()
}
