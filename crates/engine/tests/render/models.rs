use std::sync::Arc;

use playdqmj1_core::formats::g3d::texture::Rgba8Image;
use playdqmj1_engine::{Cameras, Light, LoadedModel, Scene, SceneParams};
use playdqmj1_gfx::{
    AddressMode, Camera, CullMode, Draw, Joint, MaterialState, MaterialTexture, MaterialTextures,
    ModelMesh, SkeletonBuilder, TextureId, Vec3, Vertex,
};

pub const RED: [u8; 3] = [31, 0, 0];
pub const WHITE: [u8; 3] = [31, 31, 31];

pub fn material(color: [u8; 3], alpha: u8) -> MaterialState {
    MaterialState {
        name: String::from("material"),
        texture: None,
        palette: None,
        width: 8,
        height: 8,
        address_s: AddressMode::Clamp,
        address_t: AddressMode::Clamp,
        cull: CullMode::None,
        alpha,
        lights: 0,
        fog: false,
        diffuse: color,
        ambient: [0; 3],
        specular: [0; 3],
        emission: [0; 3],
        diffuse_is_vertex_color: true,
    }
}

#[derive(Debug, Clone)]
pub struct Quad {
    pub material: MaterialState,
    pub texture: Option<MaterialTexture>,
    pub depth: f32,
    pub lit: bool,
}

impl Quad {
    pub fn plain(color: [u8; 3], alpha: u8) -> Self {
        Self {
            material: material(color, alpha),
            texture: None,
            depth: 0.0,
            lit: false,
        }
    }

    pub fn at_depth(mut self, depth: f32) -> Self {
        self.depth = depth;
        self
    }

    pub fn textured(mut self, id: usize, texels: &[[u8; 4]; 4]) -> Self {
        self.texture = Some(texture(id, 2, texels.as_flattened()));
        self
    }

    fn vertices(&self) -> [Vertex; 4] {
        let expand = |v: u8| (v << 3) | (v >> 2);
        let [r, g, b] = self.material.diffuse.map(expand);
        [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]| Vertex {
            position: [x, y, self.depth],
            normal: [0.0, 0.0, 1.0],
            uv: [f32::midpoint(x, 1.0), f32::midpoint(1.0, -y)],
            color: [r, g, b, expand(self.material.alpha)],
            flags: [u8::from(self.lit), 0, 0, 0],
        })
    }
}

pub fn texture(id: usize, width: u16, pixels: &[u8]) -> MaterialTexture {
    let texels = pixels.as_chunks::<4>().0;
    MaterialTexture {
        id: TextureId {
            source: 0,
            texture: id,
            palette: None,
        },
        partial_alpha: texels.iter().any(|[.., alpha]| !matches!(alpha, 0 | 0xFF)),
        image: Arc::new(Rgba8Image {
            width,
            height: (texels.len() / usize::from(width)) as u16,
            pixels: pixels.to_vec(),
        }),
    }
}

pub fn model(quads: &[Quad]) -> Result<LoadedModel, String> {
    jointed(quads, Joint::IDENTITY)
}

pub fn jointed(quads: &[Quad], joint: Joint) -> Result<LoadedModel, String> {
    let mut skeleton = SkeletonBuilder::new(vec![joint], Vec::new());
    skeleton.node(0).map_err(|err| err.to_string())?;
    skeleton.begin_shape();
    assert_eq!(skeleton.shape_matrix(), Ok(0));
    let count = quads.len() as u16;
    Ok(LoadedModel {
        label: String::from("synthetic"),
        mesh: ModelMesh {
            vertices: quads.iter().flat_map(Quad::vertices).collect(),
            indices: (0..count)
                .flat_map(|quad| [0, 1, 2, 0, 2, 3].map(|corner| quad * 4 + corner))
                .collect(),
            draws: (0..count)
                .map(|quad| Draw {
                    material: u8::try_from(quad).ok(),
                    indices: u32::from(quad) * 6..u32::from(quad) * 6 + 6,
                })
                .collect(),
            materials: quads.iter().map(|quad| quad.material.clone()).collect(),
            bounds: None,
            skeleton: skeleton.finish().map_err(|err| err.to_string())?,
            ignored_commands: 0,
        },
        textures: MaterialTextures {
            images: quads.iter().map(|quad| quad.texture.clone()).collect(),
            missing: 0,
            failed: 0,
        },
    })
}

pub fn camera(distance: f32) -> Camera {
    Camera {
        eye: Vec3::new(0.0, 0.0, distance),
        target: Vec3::ZERO,
        ..Camera::default_viewer()
    }
}

pub fn scene(top: Option<Camera>, bottom: Option<Camera>) -> Scene {
    Scene {
        instances: Vec::new(),
        cameras: Cameras { top, bottom },
        params: SceneParams {
            clear: [0.0; 3],
            fog: None,
            lights: [Light::OFF; 4],
        },
    }
}
