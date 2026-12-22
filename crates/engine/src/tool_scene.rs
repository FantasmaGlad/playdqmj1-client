use playdqmj1_gfx::{Camera, Vec3};

use crate::clock::DsClock;
use crate::layout::{ScreenLayout, ViewportRect};
use crate::model_catalog::LoadedModel;
use crate::renderer::ScreenView;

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

    pub fn views(&self, layout: ScreenLayout, alpha: f32, out: &mut Vec<ScreenView>) {
        let view = |rect: ViewportRect, camera: Camera| ScreenView {
            viewport: rect,
            view_projection: camera.view_projection(rect.width, rect.height),
            toward_viewer: (camera.eye - camera.target).normalize(),
        };
        out.clear();
        if let Some(rect) = layout.top {
            out.push(view(rect, self.top_camera(self.interpolated_angle(alpha))));
        }
        if let Some(rect) = layout.bottom {
            out.push(view(rect, self.bottom_camera()));
        }
    }
}
