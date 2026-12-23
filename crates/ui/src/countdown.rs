#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Countdown {
    asked_ms: Option<f32>,
    left_ms: f32,
}

impl Countdown {
    pub const fn start(&mut self, ms: f32) {
        self.asked_ms = Some(ms);
    }

    pub fn pass(&mut self, elapsed_ms: f32) {
        let left_ms = (self.left_ms - elapsed_ms).max(0.0);
        self.left_ms = self.asked_ms.take().unwrap_or(left_ms);
    }

    pub const fn is_running(&self) -> bool {
        self.asked_ms.is_some() || self.left_ms > 0.0
    }
}
