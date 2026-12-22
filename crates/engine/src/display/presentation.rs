use playdqmj1_gfx::WindowSurface;

use super::Display;
use super::lifecycle::open_surface;
use crate::layout::Window;
use crate::windows::WindowSlot;

impl Display {
    pub fn acquire_timed(&mut self, elapsed_ms: f32, now_ms: impl Fn() -> f64) {
        let start = now_ms();
        self.acquire(elapsed_ms);
        self.acquire_wait_ms = Some((now_ms() - start) as f32);
    }

    pub const fn acquire_wait_ms(&self) -> Option<f32> {
        self.acquire_wait_ms
    }

    pub fn has_frame(&self) -> bool {
        [&self.main, &self.secondary]
            .into_iter()
            .filter_map(WindowSlot::surface)
            .any(WindowSurface::has_frame)
    }

    pub fn acquire(&mut self, elapsed_ms: f32) {
        self.present();
        self.watch_device(elapsed_ms);
        let Some(renderer) = self.renderer.as_ref() else {
            return;
        };
        let unlocked = self.config.unlocked;
        for (window, slot) in [
            (Window::Main, &mut self.main),
            (Window::Secondary, &mut self.secondary),
        ] {
            slot.repair(window, elapsed_ms, &mut self.events, |source, size| {
                open_surface(renderer, source, size, unlocked)
            });
            slot.acquire(&renderer.ctx, window, elapsed_ms, &mut self.events);
        }
    }

    pub fn present_timed(&mut self, now_ms: impl Fn() -> f64) {
        let start = now_ms();
        self.present();
        self.present_wait_ms = Some((now_ms() - start) as f32);
    }

    pub const fn present_wait_ms(&self) -> Option<f32> {
        self.present_wait_ms
    }

    pub fn present(&mut self) {
        let drawn = core::mem::take(&mut self.drawn);
        if let Some(renderer) = self.renderer.as_ref() {
            for frame in drawn {
                frame.present(&renderer.ctx.queue);
            }
        }
    }
}
