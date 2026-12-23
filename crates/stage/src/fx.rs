#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Fx(i32);

impl Fx {
    pub const FRACTION_BITS: u32 = 12;
    pub const ZERO: Self = Self(0);
    pub const ONE: Self = Self(1 << Self::FRACTION_BITS);

    pub const fn from_raw(raw: i32) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> i32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Point {
    pub x: Fx,
    pub y: Fx,
    pub z: Fx,
}
