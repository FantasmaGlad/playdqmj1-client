use std::collections::HashMap;
use std::sync::Arc;

use playdqmj1_core::formats::g3d::nsbtx::Tex0;
use playdqmj1_core::formats::g3d::texture::{Rgba8Image, decode_texture};

use super::MaterialState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextureId {
    pub source: u64,
    pub texture: usize,
    pub palette: Option<(u64, usize)>,
}

#[derive(Debug, Clone, Copy)]
pub struct TextureSource<'a> {
    pub id: u64,
    pub tex0: &'a Tex0<'a>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialTexture {
    pub id: TextureId,
    pub image: Arc<Rgba8Image>,
    pub partial_alpha: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaterialTextures {
    pub images: Vec<Option<MaterialTexture>>,
    pub missing: u32,
    pub failed: u32,
}

pub fn decode_material_textures(
    materials: &[MaterialState],
    sources: &[TextureSource<'_>],
) -> MaterialTextures {
    let mut out = MaterialTextures::default();
    let mut decoded: HashMap<TextureId, Option<MaterialTexture>> = HashMap::new();
    for material in materials {
        let Some(name) = material.texture.as_deref() else {
            out.images.push(None);
            continue;
        };
        let Some((source, texture)) = find_texture(sources, name) else {
            out.missing += 1;
            out.images.push(None);
            continue;
        };
        let palette = material
            .palette
            .as_deref()
            .and_then(|palette| find_palette(sources, source, palette));
        let id = TextureId {
            source: source.id,
            texture,
            palette: palette.map(|(owner, index)| (owner.id, index)),
        };
        let image = decoded
            .entry(id)
            .or_insert_with(|| decode(id, source, palette));
        out.failed += u32::from(image.is_none());
        out.images.push(image.clone());
    }
    out
}

fn find_texture<'s, 'a>(
    sources: &'s [TextureSource<'a>],
    name: &str,
) -> Option<(&'s TextureSource<'a>, usize)> {
    sources.iter().find_map(|source| {
        let textures = source.tex0.textures();
        let index = textures.iter().position(|texture| texture.name == name)?;
        Some((source, index))
    })
}

fn find_palette<'s, 'a>(
    sources: &'s [TextureSource<'a>],
    preferred: &'s TextureSource<'a>,
    name: &str,
) -> Option<(&'s TextureSource<'a>, usize)> {
    core::iter::once(preferred)
        .chain(sources)
        .find_map(|source| {
            let palettes = source.tex0.palettes();
            let index = palettes.iter().position(|palette| palette.name == name)?;
            Some((source, index))
        })
}

fn decode(
    id: TextureId,
    source: &TextureSource<'_>,
    palette: Option<(&TextureSource<'_>, usize)>,
) -> Option<MaterialTexture> {
    let texture = source.tex0.textures().get(id.texture)?;
    let palette = palette.and_then(|(owner, index)| owner.tex0.palettes().get(index));
    let image = decode_texture(source.tex0, texture, palette).ok()?;
    let texels = image.pixels.as_chunks::<4>().0;
    let partial_alpha = texels.iter().any(|[.., alpha]| !matches!(alpha, 0 | 0xFF));
    Some(MaterialTexture {
        id,
        image: Arc::new(image),
        partial_alpha,
    })
}
