mod execute;
mod material;
mod primitive;
mod skeleton;

use core::fmt;
use core::ops::Range;

use bytemuck::{Pod, Zeroable};
use playdqmj1_core::formats::FormatError;
use playdqmj1_core::formats::g3d::nsbmd::ModelInfo;
use playdqmj1_core::formats::g3d::nsbtx::Tex0;
use playdqmj1_core::formats::g3d::texture::{Rgba8Image, decode_texture};

pub use material::{AddressMode, CullMode, MaterialState, OPAQUE_ALPHA};

pub const MATRIX_STACK_SLOTS: usize = 32;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [u8; 4],
    pub flags: [u8; 4],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexData {
    U16(Vec<u16>),
    U32(Vec<u32>),
}

impl IndexData {
    fn from_wide(indices: Vec<u32>, vertex_count: usize) -> Self {
        if vertex_count <= usize::from(u16::MAX) + 1 {
            Self::U16(indices.into_iter().map(|i| i as u16).collect())
        } else {
            Self::U32(indices)
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Self::U16(v) => v.len(),
            Self::U32(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn at(&self, index: u32) -> usize {
        match self {
            Self::U16(v) => usize::from(v[index as usize]),
            Self::U32(v) => v[index as usize] as usize,
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::U16(v) => bytemuck::cast_slice(v),
            Self::U32(v) => bytemuck::cast_slice(v),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draw {
    pub material: Option<u8>,
    pub indices: Range<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelMesh {
    pub vertices: Vec<Vertex>,
    pub indices: IndexData,
    pub draws: Vec<Draw>,
    pub materials: Vec<MaterialState>,
    pub bounds: Option<Bounds>,
    pub ignored_commands: u32,
}

impl ModelMesh {
    pub fn material(&self, draw: &Draw) -> Option<&MaterialState> {
        self.materials.get(usize::from(draw.material?))
    }

    pub fn is_drawn(&self, draw: &Draw) -> bool {
        self.material(draw).is_none_or(MaterialState::is_drawn)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeshError {
    Format(FormatError),
    Node(u8),
    Polygon(u8),
    Material(u8),
    InverseBind(u8),
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(err) => write!(f, "{err}"),
            Self::Node(node) => write!(f, "node {node} out of range"),
            Self::Polygon(polygon) => write!(f, "polygon {polygon} out of range"),
            Self::Material(material) => write!(f, "material {material} out of range"),
            Self::InverseBind(node) => write!(f, "missing inverse bind matrix for node {node}"),
        }
    }
}

impl core::error::Error for MeshError {}

impl From<FormatError> for MeshError {
    fn from(err: FormatError) -> Self {
        Self::Format(err)
    }
}

pub fn build_model_mesh(info: &ModelInfo<'_>) -> Result<ModelMesh, MeshError> {
    execute::run(info)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaterialTextures {
    pub images: Vec<Option<Rgba8Image>>,
    pub missing: u32,
    pub failed: u32,
}

pub fn decode_material_textures(
    materials: &[MaterialState],
    sources: &[&Tex0<'_>],
) -> MaterialTextures {
    let mut out = MaterialTextures::default();
    for material in materials {
        let Some(name) = material.texture.as_deref() else {
            out.images.push(None);
            continue;
        };
        let found = sources
            .iter()
            .find_map(|tex0| tex0.texture(name).map(|info| (*tex0, info)));
        let Some((tex0, info)) = found else {
            out.missing += 1;
            out.images.push(None);
            continue;
        };
        let palette = material.palette.as_deref().and_then(|palette| {
            tex0.palette(palette)
                .or_else(|| sources.iter().find_map(|other| other.palette(palette)))
        });
        let image = decode_texture(tex0, info, palette).ok();
        out.failed += u32::from(image.is_none());
        out.images.push(image);
    }
    out
}
