use playdqmj1_gfx::{Camera, Mat4, ModelId, Vec3};

use crate::clock::DsClock;
use crate::display::Display;
use crate::model_catalog::LoadedModel;
use crate::renderer::FrameStats;
use crate::scene::{Cameras, Instance, Light, Overlays, Scene, SceneParams};
use crate::session::Session;

pub const ORBIT_RADIANS_PER_SECOND: f32 = 0.45;
const ORBIT_HEIGHT: f32 = 0.28;
const OVERHEAD_HEIGHT: f32 = 1.15;
const OVERHEAD_DEPTH: f32 = 0.35;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Orbit {
    pub center: Vec3,
    pub distance: f32,
    pub angle: f32,
    previous_angle: f32,
    camera: Camera,
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            center: Vec3::new(0.0, 1.0, 0.0),
            distance: 6.0,
            angle: 0.0,
            previous_angle: 0.0,
            camera: Camera::default_viewer(),
        }
    }
}

impl Orbit {
    pub fn frame(&mut self, model: &LoadedModel) {
        if let Some(bounds) = model.mesh.bounds {
            let (center, distance) = self.camera.fit_bounds(bounds.min, bounds.max);
            self.center = center;
            self.distance = distance;
        }
    }

    pub fn step(&mut self, steps: u32) {
        let per_step = ORBIT_RADIANS_PER_SECOND * DsClock::frame_seconds() as f32;
        for _ in 0..steps {
            self.previous_angle = self.angle;
            self.angle = (self.angle + per_step) % core::f32::consts::TAU;
        }
    }

    fn interpolated_angle(&self, alpha: f32) -> f32 {
        let mut delta = self.angle - self.previous_angle;
        if delta < 0.0 {
            delta += core::f32::consts::TAU;
        }
        self.previous_angle + delta * alpha.clamp(0.0, 1.0)
    }

    fn top_camera(&self, angle: f32) -> Camera {
        let c = self.center;
        let d = self.distance;
        Camera {
            eye: Vec3::new(
                c.x + angle.sin() * d,
                c.y + d * ORBIT_HEIGHT,
                c.z + angle.cos() * d,
            ),
            target: c,
            ..self.camera
        }
    }

    fn bottom_camera(&self) -> Camera {
        let c = self.center;
        let d = self.distance;
        Camera {
            eye: Vec3::new(c.x, c.y + d * OVERHEAD_HEIGHT, c.z + d * OVERHEAD_DEPTH),
            target: c,
            ..self.camera
        }
    }

    pub fn camera_target(&self) -> [f32; 3] {
        self.center.to_array()
    }

    pub fn cameras(&self, alpha: f32) -> Cameras {
        Cameras {
            top: Some(self.top_camera(self.interpolated_angle(alpha))),
            bottom: Some(self.bottom_camera()),
        }
    }
}

const TOOL_PARAMS: SceneParams = SceneParams {
    clear: [0.0; 3],
    fog: None,
    lights: [
        Light {
            toward: Vec3::new(0.45, 0.85, 0.55),
            color: [1.0; 3],
        },
        Light::OFF,
        Light::OFF,
        Light::OFF,
    ],
};

#[derive(Debug)]
pub struct ToolScene {
    scene: Scene,
}

impl Default for ToolScene {
    fn default() -> Self {
        Self {
            scene: Scene {
                instances: Vec::new(),
                cameras: Cameras::default(),
                params: TOOL_PARAMS,
            },
        }
    }
}

impl ToolScene {
    pub fn render(
        &mut self,
        display: &mut Display,
        session: &Session,
        overlays: Overlays<'_>,
    ) -> FrameStats {
        let id = session
            .model_index()
            .and_then(|index| u32::try_from(index).ok())
            .map(|index| ModelId {
                rom: session.rom_generation(),
                index,
            });
        if let (Some(id), Some(model)) = (id, session.model())
            && !display.has_model(id)
        {
            display.insert_model(id, model);
        }
        self.scene.instances.clear();
        self.scene
            .instances
            .extend(id.map(|id| Instance::new(id, Mat4::IDENTITY)));
        self.scene.cameras = session.orbit.cameras(session.alpha());
        display.render(&self.scene, *session.settings(), overlays)
    }
}
