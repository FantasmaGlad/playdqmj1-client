use std::time::{Duration, Instant};

use playdqmj1_engine::VsyncMode;
use winit::event_loop::{ActiveEventLoop, ControlFlow};

use super::NativeApp;
use crate::pacer::{Next, Visibility};
use crate::window::is_wayland;

const COARSE_WAIT: Duration = Duration::from_millis(2);
const WAKE_MARGIN: Duration = Duration::from_micros(200);

fn wait_until(instant: Instant) {
    let left = instant.saturating_duration_since(Instant::now());
    if let Some(sleep) = left.checked_sub(WAKE_MARGIN) {
        std::thread::sleep(sleep);
    }
    while Instant::now() < instant {
        core::hint::spin_loop();
    }
}

impl NativeApp {
    pub(super) fn draw_frame(&mut self) {
        let Some(windows) = self.windows.as_ref() else {
            return;
        };
        windows.main.pre_present_notify();
        let started = Instant::now();
        self.redraw();
        let presented = self.frontend.session.frame_presented();
        self.pacer.drawn(started, presented, Instant::now());
    }

    pub(super) fn is_unpaced(&self, event_loop: &ActiveEventLoop) -> bool {
        let unlocked = self.frontend.session.settings().vsync == VsyncMode::Unlocked;
        unlocked && is_wayland(event_loop)
    }

    fn request_redraw(&self) {
        if let Some(windows) = self.windows.as_ref() {
            windows.main.request_redraw();
        }
    }

    fn visibility(&mut self, event_loop: &ActiveEventLoop) -> Option<Visibility> {
        let unpaced = self.is_unpaced(event_loop);
        let settings = *self.frontend.session.settings();
        let windows = self.windows.as_mut()?;
        let main = &windows.main;
        let read = || main.current_monitor()?.refresh_rate_millihertz();
        let display = &mut windows.display;
        let refresh = self.screen.follow(Instant::now(), display, read);
        let minimized = !self.focused && main.is_minimized() == Some(true);
        let shown = (minimized, unpaced);
        Some(Visibility::of(display, settings, shown, refresh))
    }

    pub(super) fn stop_without_picture(&mut self, event_loop: &ActiveEventLoop) {
        let windows = self.windows.as_ref();
        if let Some(cause) = windows.and_then(|windows| windows.display.failure()) {
            self.failed = Some(format!("the picture did not come back, {cause}"));
            event_loop.exit();
        }
    }

    pub(super) fn schedule_frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(visibility) = self.visibility(event_loop) else {
            return;
        };
        let mut next = self.pacer.next(Instant::now(), visibility);
        if let Next::Due(instant) = next
            && instant.saturating_duration_since(Instant::now()) < COARSE_WAIT
        {
            wait_until(instant);
            next = self.pacer.next(Instant::now(), visibility);
        }
        if matches!(next, Next::Draw | Next::AskRedraw) {
            self.acquire();
            self.request_redraw();
        }
        event_loop.set_control_flow(match next {
            Next::Draw => ControlFlow::Poll,
            Next::Due(instant) => {
                let early = instant.checked_sub(COARSE_WAIT / 2);
                ControlFlow::WaitUntil(early.unwrap_or(instant))
            }
            Next::WaitUntil(instant) => ControlFlow::WaitUntil(instant),
            Next::AskRedraw | Next::Sleep => ControlFlow::Wait,
        });
        if next == Next::Draw {
            self.draw_frame();
        }
    }
}
