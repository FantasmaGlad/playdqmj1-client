#[must_use]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub const ONE: Self = Self {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    };

    pub const UP: Self = Self {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn normalize(self) -> Self {
        let len_sq = self.dot(self);
        if len_sq <= 1e-12 {
            return Self::ZERO;
        }
        self.scale(len_sq.sqrt().recip())
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        self.scale(1.0 - t) + other.scale(t)
    }

    pub const fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
}

impl core::ops::Add for Vec3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl core::ops::Sub for Vec3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

#[must_use]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Quat {
    pub const IDENTITY: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    pub fn normalize(self) -> Self {
        let norm_sq = self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w;
        if norm_sq <= 1e-12 {
            return Self::IDENTITY;
        }
        let inv = norm_sq.sqrt().recip();
        Self {
            x: self.x * inv,
            y: self.y * inv,
            z: self.z * inv,
            w: self.w * inv,
        }
    }

    pub fn slerp(self, other: Self, t: f32) -> Self {
        let mut dot = self.x * other.x + self.y * other.y + self.z * other.z + self.w * other.w;
        let mut target = other;
        if dot < 0.0 {
            dot = -dot;
            target = Self {
                x: -other.x,
                y: -other.y,
                z: -other.z,
                w: -other.w,
            };
        }
        if dot > 0.9995 {
            return Self {
                x: self.x + t * (target.x - self.x),
                y: self.y + t * (target.y - self.y),
                z: self.z + t * (target.z - self.z),
                w: self.w + t * (target.w - self.w),
            }
            .normalize();
        }
        let theta = dot.clamp(-1.0, 1.0).acos();
        let sin_theta = theta.sin();
        let w0 = ((1.0 - t) * theta).sin() / sin_theta;
        let w1 = (t * theta).sin() / sin_theta;
        Self {
            x: self.x * w0 + target.x * w1,
            y: self.y * w0 + target.y * w1,
            z: self.z * w0 + target.z * w1,
            w: self.w * w0 + target.w * w1,
        }
        .normalize()
    }
}

#[must_use]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4(pub [[f32; 4]; 4]);

impl Mat4 {
    pub const IDENTITY: Self = Self([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);

    pub fn perspective_rh(fov_y_rad: f32, aspect: f32, near: f32, far: f32) -> Self {
        let safe_aspect = if aspect > 1e-4 { aspect } else { 1.0 };
        let f = (fov_y_rad * 0.5).tan().recip();
        let nf = (near - far).recip();
        Self([
            [f / safe_aspect, 0.0, 0.0, 0.0],
            [0.0, f, 0.0, 0.0],
            [0.0, 0.0, far * nf, -1.0],
            [0.0, 0.0, near * far * nf, 0.0],
        ])
    }

    pub fn look_at_rh(eye: Vec3, center: Vec3, up: Vec3) -> Self {
        let f = (center - eye).normalize();
        let s = f.cross(up).normalize();
        let u = s.cross(f);
        Self([
            [s.x, u.x, -f.x, 0.0],
            [s.y, u.y, -f.y, 0.0],
            [s.z, u.z, -f.z, 0.0],
            [-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0],
        ])
    }

    pub fn to_cols_array_2d(self) -> [[f32; 4]; 4] {
        self.0
    }

    pub fn uniform_scale(s: f32) -> Self {
        Self([
            [s, 0.0, 0.0, 0.0],
            [0.0, s, 0.0, 0.0],
            [0.0, 0.0, s, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    pub fn axis_scale(x: f32, y: f32, z: f32) -> Self {
        Self([
            [x, 0.0, 0.0, 0.0],
            [0.0, y, 0.0, 0.0],
            [0.0, 0.0, z, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    pub fn weighted_sum(terms: impl IntoIterator<Item = (Self, f32)>) -> Self {
        let mut out = [[0.0f32; 4]; 4];
        for (matrix, weight) in terms {
            for (out_col, col) in out.iter_mut().zip(matrix.0) {
                for (acc, value) in out_col.iter_mut().zip(col) {
                    *acc += value * weight;
                }
            }
        }
        out[0][3] = 0.0;
        out[1][3] = 0.0;
        out[2][3] = 0.0;
        out[3][3] = 1.0;
        Self(out)
    }

    pub fn transform_point(self, p: [f32; 3]) -> [f32; 3] {
        let m = self.0;
        [0, 1, 2].map(|row| m[0][row] * p[0] + m[1][row] * p[1] + m[2][row] * p[2] + m[3][row])
    }

    pub fn transform_vector(self, v: [f32; 3]) -> [f32; 3] {
        let m = self.0;
        [0, 1, 2].map(|row| m[0][row] * v[0] + m[1][row] * v[1] + m[2][row] * v[2])
    }
}

impl core::ops::Mul for Mat4 {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        let mut out = [[0.0f32; 4]; 4];
        for col in 0..4 {
            for row in 0..4 {
                out[col][row] = self.0[0][row] * rhs.0[col][0]
                    + self.0[1][row] * rhs.0[col][1]
                    + self.0[2][row] * rhs.0[col][2]
                    + self.0[3][row] * rhs.0[col][3];
            }
        }
        Self(out)
    }
}
