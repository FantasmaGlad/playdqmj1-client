use playdqmj1_core::formats::g2d::bgr555_to_rgba;
use playdqmj1_core::formats::g3d::nsbtx::{PaletteInfo, Tex0, TextureFormat, TextureInfo};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn decode_texture(
    tex0: &Tex0<'_>,
    tex: &TextureInfo<'_>,
    pal: Option<&PaletteInfo<'_>>,
) -> Option<DecodedTexture> {
    let width = u32::from(tex.width);
    let height = u32::from(tex.height);
    let pixel_count = (width as usize).checked_mul(height as usize)?;
    if pixel_count == 0 || pixel_count > 1_048_576 {
        return None;
    }
    let tex_off = tex.vram_offset as usize;
    let texels = tex0.texel_data().get(tex_off..)?;
    let pal_slice = match pal {
        Some(info) => tex0
            .palette_data()
            .get(info.offset as usize..)
            .unwrap_or(&[]),
        None => tex0.palette_data(),
    };
    let mut rgba = vec![0u8; pixel_count * 4];
    match tex.format {
        TextureFormat::Color4 => {
            decode_indexed(texels, pal_slice, 2, tex.color0_transparent, &mut rgba);
        }
        TextureFormat::Color16 => {
            decode_indexed(texels, pal_slice, 4, tex.color0_transparent, &mut rgba);
        }
        TextureFormat::Color256 => {
            decode_indexed(texels, pal_slice, 8, tex.color0_transparent, &mut rgba);
        }
        TextureFormat::A3I5 => decode_alpha_indexed(texels, pal_slice, 5, 3, &mut rgba),
        TextureFormat::A5I3 => decode_alpha_indexed(texels, pal_slice, 3, 5, &mut rgba),
        TextureFormat::Direct16 => decode_direct16(texels, &mut rgba),
        TextureFormat::None | TextureFormat::Compressed4x4 => {
            for pixel in rgba.as_chunks_mut::<4>().0 {
                pixel.copy_from_slice(&[255, 255, 255, 255]);
            }
        }
    }
    Some(DecodedTexture {
        width,
        height,
        rgba,
    })
}

fn palette_color(pal: &[u8], index: usize, opaque: bool) -> [u8; 4] {
    let off = index.saturating_mul(2);
    let Some(bytes) = pal.get(off..off + 2) else {
        return [255, 0, 255, if opaque { 255 } else { 0 }];
    };
    let raw = u16::from_le_bytes([bytes[0], bytes[1]]);
    bgr555_to_rgba(raw, opaque)
}

fn decode_indexed(
    texels: &[u8],
    pal: &[u8],
    bpp: usize,
    color0_transparent: bool,
    rgba: &mut [u8],
) {
    let pixels_per_byte = 8 / bpp;
    let mask = (1u8 << bpp).wrapping_sub(1);
    for (idx, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let byte = texels.get(idx / pixels_per_byte).copied().unwrap_or(0);
        let shift = (idx % pixels_per_byte) * bpp;
        let pal_idx = usize::from((byte >> shift) & mask);
        let opaque = !(color0_transparent && pal_idx == 0);
        pixel.copy_from_slice(&palette_color(pal, pal_idx, opaque));
    }
}

fn decode_alpha_indexed(
    texels: &[u8],
    pal: &[u8],
    index_bits: u32,
    alpha_bits: u32,
    rgba: &mut [u8],
) {
    let index_mask = (1u8 << index_bits) - 1;
    let alpha_max = (1u32 << alpha_bits) - 1;
    for (idx, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let byte = texels.get(idx).copied().unwrap_or(0);
        let pal_idx = usize::from(byte & index_mask);
        let raw_alpha = u32::from(byte >> index_bits);
        let mut color = palette_color(pal, pal_idx, true);
        color[3] = ((raw_alpha * 255) / alpha_max) as u8;
        pixel.copy_from_slice(&color);
    }
}

fn decode_direct16(texels: &[u8], rgba: &mut [u8]) {
    for (idx, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let off = idx * 2;
        let raw = texels
            .get(off..off + 2)
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        let opaque = (raw & 0x8000) != 0;
        pixel.copy_from_slice(&bgr555_to_rgba(raw, opaque));
    }
}
