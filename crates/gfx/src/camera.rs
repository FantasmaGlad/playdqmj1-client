use crate::math::{Mat4, Vec3};

const DS_ASPECT: f32 = 4.0 / 3.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub fov_y_deg: f32,
    pub near: f32,
    pub far: f32,
}

impl Camera {
    pub fn default_viewer() -> Self {
        Self {
            eye: Vec3::new(0.0, 2.5, 6.0),
            target: Vec3::new(0.0, 1.0, 0.0),
            up: Vec3::UP,
            fov_y_deg: 45.0,
            near: 0.1,
            far: 500.0,
        }
    }

    pub fn fit_bounds(&mut self, min: [f32; 3], max: [f32; 3]) -> (Vec3, f32) {
        let center = Vec3::new(
            f32::midpoint(min[0], max[0]),
            f32::midpoint(min[1], max[1]),
            f32::midpoint(min[2], max[2]),
        );
        let dx = max[0] - min[0];
        let dy = max[1] - min[1];
        let dz = max[2] - min[2];
        let radius = ((dx * dx + dy * dy + dz * dz).sqrt() * 0.5).max(0.5);
        let dist = radius * 2.4;
        self.target = center;
        self.eye = Vec3::new(center.x, center.y + radius * 0.65, center.z + dist);
        self.near = (dist * 0.01).clamp(0.05, 5.0);
        self.far = (dist * 20.0).max(500.0);
        (center, dist)
    }

    pub fn view_projection(&self, width: u32, height: u32) -> Mat4 {
        let aspect = (width.max(1) as f32) / (height.max(1) as f32);
        let taller = (DS_ASPECT / aspect).max(1.0);
        let half = (self.fov_y_deg.to_radians() * 0.5).tan() * taller;
        let proj = Mat4::perspective_rh(half.atan() * 2.0, aspect, self.near, self.far);
        let view = Mat4::look_at_rh(self.eye, self.target, self.up);
        proj * view
    }
}
