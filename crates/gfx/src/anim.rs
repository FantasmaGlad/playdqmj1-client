use crate::math::{Mat4, Quat, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePacing {
    SmoothInterpolated,
    ClassicDs30Fps,
}

#[must_use]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BonePose {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl BonePose {
    pub const IDENTITY: Self = Self {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };

    pub fn interpolate(self, next: Self, alpha: f32) -> Self {
        let clamped = alpha.clamp(0.0, 1.0);
        Self {
            translation: self.translation.lerp(next.translation, clamped),
            rotation: self.rotation.slerp(next.rotation, clamped),
            scale: self.scale.lerp(next.scale, clamped),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimClock {
    pub frame_count: u16,
    pub current_frame: f32,
    pub pacing: FramePacing,
    pub looping: bool,
}

impl AnimClock {
    pub fn new(frame_count: u16, pacing: FramePacing) -> Self {
        Self {
            frame_count: frame_count.max(1),
            current_frame: 0.0,
            pacing,
            looping: true,
        }
    }

    pub fn advance(&mut self, dt_seconds: f32) {
        let delta_frames = dt_seconds.max(0.0) * 30.0;
        let max_f = f32::from(self.frame_count);
        let next = self.current_frame + delta_frames;
        if self.looping {
            self.current_frame = next % max_f;
        } else {
            self.current_frame = next.min(max_f - 1.0);
        }
    }

    pub fn sample_indices(&self) -> (usize, usize, f32) {
        let count = usize::from(self.frame_count);
        if count <= 1 {
            return (0, 0, 0.0);
        }
        let f0 = (self.current_frame.floor() as usize) % count;
        let f1 = if self.looping {
            (f0 + 1) % count
        } else {
            (f0 + 1).min(count - 1)
        };
        let alpha = match self.pacing {
            FramePacing::SmoothInterpolated => self.current_frame.fract(),
            FramePacing::ClassicDs30Fps => 0.0,
        };
        (f0, f1, alpha)
    }
}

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
        let proj = Mat4::perspective_rh(self.fov_y_deg.to_radians(), aspect, self.near, self.far);
        let view = Mat4::look_at_rh(self.eye, self.target, self.up);
        proj * view
    }
}
