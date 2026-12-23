mod execute;
mod material;
mod primitive;
mod skeleton;
mod textures;

use core::fmt;
use core::ops::Range;

use bytemuck::{Pod, Zeroable};
use playdqmj1_core::formats::FormatError;
use playdqmj1_core::formats::g3d::model::FX_ONE;
use playdqmj1_core::formats::g3d::nsbmd::ModelInfo;

pub use material::{AddressMode, CullMode, MaterialState, OPAQUE_ALPHA};
pub use skeleton::{Joint, Palette, Skeleton, SkeletonBuilder};
pub use textures::{
    MaterialTexture, MaterialTextures, TextureId, TextureSource, decode_material_textures,
};

pub const MAX_MODEL_MATRICES: usize = 256;
pub const MAX_MODEL_VERTICES: usize = 6_144;
const FARTHEST_POSITION: f32 = (1u32 << 31) as f32 / FX_ONE as f32;
pub const MAX_MODEL_COMMANDS: usize = 560_190;
const MATRIX_STACK_SLOTS: usize = 32;
pub const MAX_SKELETON_OPERATIONS: usize = MAX_MODEL_MATRICES * MATRIX_STACK_SLOTS;
const TEXTURE_MEMORY_BYTES: usize = 512 << 10;
const DENSEST_TEXEL_BITS: usize = 2;
pub const MAX_MODEL_TEXELS: usize = TEXTURE_MEMORY_BYTES * 8 / DENSEST_TEXEL_BITS;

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
    pub indices: Vec<u16>,
    pub draws: Vec<Draw>,
    pub materials: Vec<MaterialState>,
    pub bounds: Option<Bounds>,
    pub skeleton: Skeleton,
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
    Matrices(usize),
    Vertices(usize),
    Commands(usize),
    Skeleton(usize),
    Position,
    Texels(usize),
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(err) => write!(f, "{err}"),
            Self::Node(node) => write!(f, "node {node} out of range"),
            Self::Polygon(polygon) => write!(f, "polygon {polygon} out of range"),
            Self::Material(material) => write!(f, "material {material} out of range"),
            Self::Matrices(limit) => write!(f, "model needs more than {limit} matrices"),
            Self::Vertices(limit) => write!(f, "model needs more than {limit} vertices"),
            Self::Commands(limit) => write!(f, "model runs more than {limit} commands"),
            Self::Skeleton(limit) => {
                write!(f, "model needs more than {limit} matrix operations")
            }
            Self::Position => write!(
                f,
                "a vertex is not within {FARTHEST_POSITION} units of the model"
            ),
            Self::Texels(limit) => write!(f, "model needs more than {limit} texels"),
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
