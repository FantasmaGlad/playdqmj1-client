const SEED: u32 = 0x1234_5678;
const FACTOR: u32 = 1_664_525;
const INCREMENT: u32 = 1_013_904_223;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Random(u32);

impl Random {
    pub const fn new() -> Self {
        Self(SEED)
    }

    pub const fn draw(&mut self) -> u16 {
        self.0 = self.0.wrapping_mul(FACTOR).wrapping_add(INCREMENT);
        (self.0 >> 16) as u16
    }

    pub fn below(&mut self, span: i32) -> i32 {
        i32::from(self.draw()).wrapping_mul(span) >> 16
    }
}
