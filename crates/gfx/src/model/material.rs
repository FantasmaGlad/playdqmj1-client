use playdqmj1_core::formats::g3d::model::MaterialSet;

const TEX_REPEAT_S: u32 = 1 << 16;
const TEX_REPEAT_T: u32 = 1 << 17;
const TEX_FLIP_S: u32 = 1 << 18;
const TEX_FLIP_T: u32 = 1 << 19;
const POLY_RENDER_BACK: u32 = 1 << 6;
const POLY_RENDER_FRONT: u32 = 1 << 7;
const POLY_ALPHA_SHIFT: u32 = 16;
const DIFFUSE_SETS_VERTEX_COLOR: u32 = 1 << 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddressMode {
    Clamp,
    Repeat,
    Mirror,
}

impl AddressMode {
    const fn from_bits(param: u32, repeat: u32, flip: u32) -> Self {
        match (param & repeat != 0, param & flip != 0) {
            (false, _) => Self::Clamp,
            (true, false) => Self::Repeat,
            (true, true) => Self::Mirror,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CullMode {
    None,
    Back,
    Front,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialState {
    pub name: String,
    pub texture: Option<String>,
    pub palette: Option<String>,
    pub width: u16,
    pub height: u16,
    pub address_s: AddressMode,
    pub address_t: AddressMode,
    pub cull: CullMode,
    pub alpha: u8,
    pub diffuse: Option<[u8; 3]>,
}

impl MaterialState {
    pub fn collect(set: &MaterialSet<'_>) -> Vec<Self> {
        set.materials
            .iter()
            .enumerate()
            .map(|(index, material)| {
                let param = material.tex_image_param;
                let attr = material.polygon_attr;
                let cull = match (attr & POLY_RENDER_FRONT != 0, attr & POLY_RENDER_BACK != 0) {
                    (true, true) => CullMode::None,
                    (true, false) => CullMode::Back,
                    (false, true) => CullMode::Front,
                    (false, false) => CullMode::All,
                };
                let diffuse = material.diffuse_ambient;
                Self {
                    name: material.name.to_owned(),
                    texture: bound_name(&set.textures, index),
                    palette: bound_name(&set.palettes, index),
                    width: material.width,
                    height: material.height,
                    address_s: AddressMode::from_bits(param, TEX_REPEAT_S, TEX_FLIP_S),
                    address_t: AddressMode::from_bits(param, TEX_REPEAT_T, TEX_FLIP_T),
                    cull,
                    alpha: ((attr >> POLY_ALPHA_SHIFT) & 0x1F) as u8,
                    diffuse: (diffuse & DIFFUSE_SETS_VERTEX_COLOR != 0)
                        .then(|| rgb555(diffuse as u16)),
                }
            })
            .collect()
    }
}

fn bound_name(
    bindings: &[playdqmj1_core::formats::g3d::model::MaterialBinding<'_>],
    material: usize,
) -> Option<String> {
    bindings
        .iter()
        .find(|binding| {
            binding
                .materials
                .iter()
                .any(|&m| usize::from(m) == material)
        })
        .map(|binding| binding.name.to_owned())
}

pub const fn expand5(v: u8) -> u8 {
    (v << 3) | (v >> 2)
}

pub const fn rgb555(color: u16) -> [u8; 3] {
    [
        expand5((color & 0x1F) as u8),
        expand5(((color >> 5) & 0x1F) as u8),
        expand5(((color >> 10) & 0x1F) as u8),
    ]
}
