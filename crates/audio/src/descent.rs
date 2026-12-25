const DESCENTS_PER_SECOND: u32 = 500;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Descent {
    last: [f32; 2],
    from: [f32; 2],
    frames: u32,
    left: u32,
}

impl Descent {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            last: [0.0; 2],
            from: [0.0; 2],
            frames: (sample_rate / DESCENTS_PER_SECOND).max(1),
            left: 0,
        }
    }

    pub const fn start(&mut self) {
        self.from = self.last;
        self.left = self.frames;
    }

    pub fn process(&mut self, out: &mut [[f32; 2]]) {
        for frame in out.iter_mut().take(self.left as usize) {
            self.left -= 1;
            let share = self.left as f32 / self.frames as f32;
            for (level, from) in frame.iter_mut().zip(self.from) {
                *level = (*level + from * share).clamp(-1.0, 1.0);
            }
        }
        if let Some(last) = out.last() {
            self.last = *last;
        }
    }
}
