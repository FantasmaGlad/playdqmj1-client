use std::time::Instant;

use playdqmj1_engine::VsyncMode;
use winit::event_loop::{ActiveEventLoop, ControlFlow};

use super::NativeApp;
use crate::pacer::{Next, Visibility};
use crate::window::is_wayland;

impl NativeApp {
    pub(super) fn draw_frame(&mut self) {
        let Some(windows) = self.windows.as_ref() else {
            return;
        };
        windows.main.pre_present_notify();
        self.redraw();
        let presented = self.frontend.session.frame_presented();
        self.pacer.drawn(presented, Instant::now());
    }

    fn request_redraw(&self) {
        if let Some(windows) = self.windows.as_ref() {
            windows.main.request_redraw();
        }
    }

    pub(super) fn schedule_frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(windows) = self.windows.as_ref() else {
            return;
        };
        let unlocked = self.frontend.session.settings().vsync == VsyncMode::Unlocked;
        let visibility = Visibility {
            minimized: !self.focused && windows.main.is_minimized() == Some(true),
            unpaced: unlocked && is_wayland(event_loop),
        };
        let next = self.pacer.next(Instant::now(), visibility);
        if matches!(next, Next::Draw | Next::AskRedraw) {
            self.acquire();
            self.request_redraw();
        }
        event_loop.set_control_flow(match next {
            Next::Draw => ControlFlow::Poll,
            Next::WaitUntil(instant) => ControlFlow::WaitUntil(instant),
            Next::AskRedraw | Next::Sleep => ControlFlow::Wait,
        });
        if next == Next::Draw {
            self.draw_frame();
        }
    }
}
