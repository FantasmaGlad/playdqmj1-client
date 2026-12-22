use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use playdqmj1_core::formats::g3d::nsbtx::Tex0;
use playdqmj1_core::formats::g3d::texture::{Rgba8Image, decode_texture};

use super::{MAX_MODEL_TEXELS, MaterialState, MeshError};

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

type Bound<'s, 'a> = (
    TextureId,
    &'s TextureSource<'a>,
    Option<(&'s TextureSource<'a>, usize)>,
);

pub fn decode_material_textures(
    materials: &[MaterialState],
    sources: &[TextureSource<'_>],
) -> Result<MaterialTextures, MeshError> {
    let mut out = MaterialTextures::default();
    let bound: Vec<Option<Bound<'_, '_>>> = materials
        .iter()
        .map(|material| {
            let texture = material.texture.as_deref()?;
            let bound = bind(sources, texture, material.palette.as_deref());
            out.missing += u32::from(bound.is_none());
            bound
        })
        .collect();
    check_texels(bound.iter().flatten())?;
    let mut decoded: HashMap<TextureId, Option<MaterialTexture>> = HashMap::new();
    for bound in bound {
        let image = bound.map(|(id, source, palette)| {
            decoded
                .entry(id)
                .or_insert_with(|| decode(id, source, palette))
                .clone()
        });
        out.failed += u32::from(matches!(image, Some(None)));
        out.images.push(image.flatten());
    }
    Ok(out)
}

fn bind<'s, 'a>(
    sources: &'s [TextureSource<'a>],
    texture: &str,
    palette: Option<&str>,
) -> Option<Bound<'s, 'a>> {
    let (source, texture) = find_texture(sources, texture)?;
    let palette = palette.and_then(|palette| find_palette(sources, source, palette));
    let id = TextureId {
        source: source.id,
        texture,
        palette: palette.map(|(owner, index)| (owner.id, index)),
    };
    Some((id, source, palette))
}

fn check_texels<'b, 's: 'b, 'a: 's>(
    bound: impl Iterator<Item = &'b Bound<'s, 'a>>,
) -> Result<(), MeshError> {
    let mut counted = HashSet::new();
    let mut texels = 0;
    for (id, source, _) in bound {
        if counted.insert(*id)
            && let Some(texture) = source.tex0.textures().get(id.texture)
        {
            texels += usize::from(texture.width) * usize::from(texture.height);
        }
        if texels > MAX_MODEL_TEXELS {
            return Err(MeshError::Texels(MAX_MODEL_TEXELS));
        }
    }
    Ok(())
}

fn find_texture<'s, 'a>(
    sources: &'s [TextureSource<'a>],
    name: &str,
) -> Option<(&'s TextureSource<'a>, usize)> {
    sources.iter().find_map(|source| {
        let textures = source.tex0.textures();
        let index = textures
            .iter()
            .position(|texture| texture.name.matches_text(name))?;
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
            let index = palettes
                .iter()
                .position(|palette| palette.name.matches_text(name))?;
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
