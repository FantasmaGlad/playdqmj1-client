use playdqmj1_gfx::{Camera, Joint, Mat4, ModelId, OverlayQuad, Vec3};

#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    pub model: ModelId,
    pub transform: Mat4,
    pub pose: Option<Vec<Joint>>,
}

impl Instance {
    pub const fn new(model: ModelId, transform: Mat4) -> Self {
        Self {
            model,
            transform,
            pose: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Cameras {
    pub top: Option<Camera>,
    pub bottom: Option<Camera>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub toward: Vec3,
    pub color: [f32; 3],
}

impl Light {
    pub const OFF: Self = Self {
        toward: Vec3::ZERO,
        color: [0.0; 3],
    };
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fog {
    pub color: [f32; 3],
    pub start: f32,
    pub end: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneParams {
    pub clear: [f64; 3],
    pub fog: Option<Fog>,
    pub lights: [Light; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub instances: Vec<Instance>,
    pub cameras: Cameras,
    pub params: SceneParams,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Overlays<'a> {
    pub main: &'a [OverlayQuad],
    pub secondary: &'a [OverlayQuad],
}
