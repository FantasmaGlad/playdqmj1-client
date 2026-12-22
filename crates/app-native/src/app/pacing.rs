use std::time::{Duration, Instant};

use playdqmj1_engine::{FrameLimit, PlatformReport, VsyncMode};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::Window;

use super::{CPU_SCOPE, NativeApp, TARGET};
use crate::pacer::{Next, Visibility};
use crate::window::is_wayland;

const COARSE_WAIT: Duration = Duration::from_millis(2);
const WAKE_MARGIN: Duration = Duration::from_micros(200);
const REFRESH_LIFE: Duration = Duration::from_secs(1);
const USUAL_REFRESH: Duration = Duration::from_nanos(16_666_667);

fn refresh_period(window: &Window) -> Duration {
    let monitor = window.current_monitor();
    monitor
        .and_then(|monitor| monitor.refresh_rate_millihertz())
        .filter(|millihertz| *millihertz > 0)
        .map_or(USUAL_REFRESH, |millihertz| {
            Duration::from_secs(1_000) / millihertz
        })
}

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
    fn follow_refresh(&mut self) {
        let is_known = |asked: Instant| asked.elapsed() < REFRESH_LIFE;
        if self.refresh_asked.is_some_and(is_known) {
            return;
        }
        let Some(windows) = self.windows.as_mut() else {
            return;
        };
        self.refresh_asked = Some(Instant::now());
        let monitor = windows.main.current_monitor();
        let report = PlatformReport {
            refresh_mhz: monitor.and_then(|monitor| monitor.refresh_rate_millihertz()),
            ..PlatformReport::new(TARGET, CPU_SCOPE)
        };
        windows.display.set_refresh_hz(report.refresh_hz());
    }

    pub(super) fn draw_frame(&mut self) {
        self.follow_refresh();
        let Some(windows) = self.windows.as_ref() else {
            return;
        };
        windows.main.pre_present_notify();
        self.pacer.started(Instant::now());
        self.redraw();
        let presented = self.frontend.session.frame_presented();
        self.pacer.drawn(presented, Instant::now());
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

    fn visibility(&self, event_loop: &ActiveEventLoop, window: &Window) -> Visibility {
        let unpaced = self.is_unpaced(event_loop);
        let settings = *self.frontend.session.settings();
        let limit = self
            .windows
            .as_ref()
            .map_or(settings.limit, |windows| windows.display.limit(settings));
        let follows_screen = !unpaced && limit != FrameLimit::Unlimited;
        Visibility {
            minimized: !self.focused && window.is_minimized() == Some(true),
            unpaced,
            limit,
            refresh: if follows_screen {
                refresh_period(window)
            } else {
                USUAL_REFRESH
            },
        }
    }

    pub(super) fn schedule_frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(windows) = self.windows.as_ref() else {
            return;
        };
        let visibility = self.visibility(event_loop, &windows.main);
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
