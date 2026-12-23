use std::time::{Duration, Instant};

use playdqmj1_engine::{Cadence, Display, FrameLimit, Settings};

const RETRY: Duration = Duration::from_millis(50);
const HIDDEN_CHECK: Duration = Duration::from_millis(250);
const SIGNAL_LIFE: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Draw,
    AskRedraw,
    Due(Instant),
    WaitUntil(Instant),
    Sleep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visibility {
    pub minimized: bool,
    pub unpaced: bool,
    pub limit: FrameLimit,
    pub refresh: Duration,
}

impl Visibility {
    pub fn of(
        display: &Display,
        settings: Settings,
        (minimized, unpaced): (bool, bool),
        refresh: Duration,
    ) -> Self {
        Self {
            minimized,
            unpaced,
            limit: display.limit(settings),
            refresh,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pacer {
    start: Instant,
    cadence: Cadence,
    occluded: bool,
    signal: Option<Instant>,
    skipped: Option<Instant>,
}

impl Pacer {
    pub fn new(start: Instant) -> Self {
        Self {
            start,
            cadence: Cadence::default(),
            occluded: false,
            signal: None,
            skipped: None,
        }
    }

    pub const fn set_occluded(&mut self, occluded: bool) {
        self.occluded = occluded;
    }

    pub fn redraw_signaled(&mut self, now: Instant, unpaced: bool) -> bool {
        let scheduled = unpaced && self.is_on_screen(now);
        self.signal = Some(now);
        !scheduled
    }

    fn is_on_screen(&self, now: Instant) -> bool {
        self.signal
            .is_some_and(|signal| now.duration_since(signal) < SIGNAL_LIFE)
    }

    pub fn drawn(&mut self, started: Instant, presented: bool, ended: Instant) {
        self.cadence.drawn(started.duration_since(self.start));
        self.skipped = (!presented).then_some(ended);
    }

    pub fn next(&mut self, now: Instant, visibility: Visibility) -> Next {
        if self.occluded {
            return Next::Sleep;
        }
        if visibility.minimized {
            return Next::WaitUntil(now + HIDDEN_CHECK);
        }
        if let Some(skipped) = self.skipped {
            let retry = skipped + RETRY;
            return if now < retry {
                Next::WaitUntil(retry)
            } else {
                Next::Draw
            };
        }
        let free = visibility.unpaced && self.is_on_screen(now);
        let lead = if free {
            Duration::ZERO
        } else {
            visibility.refresh / 2
        };
        let elapsed = now.duration_since(self.start);
        if let Some(due) = self.cadence.wait(visibility.limit, elapsed, lead) {
            return Next::Due(self.start + due);
        }
        if free { Next::Draw } else { Next::AskRedraw }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use playdqmj1_engine::{
        DisplayConfig, Overlays, Session, SettingChange, SurfaceSource, ToolScene, VsyncMode,
    };
    use playdqmj1_gfx::{Acquired, AdapterChoice, MaskImage, Swapchain, SwapchainFrame, wgpu};

    use super::*;
    use crate::screen_watch::ScreenWatch;

    const SHOWN: Visibility = Visibility {
        minimized: false,
        unpaced: false,
        limit: FrameLimit::Unlimited,
        refresh: Duration::from_millis(10),
    };
    const UNPACED: Visibility = Visibility {
        unpaced: true,
        ..SHOWN
    };

    fn limited(visibility: Visibility, id: &str) -> Visibility {
        Visibility {
            limit: FrameLimit::from_id(id).unwrap_or_default(),
            ..visibility
        }
    }

    #[test]
    fn a_hidden_window_never_draws() {
        let now = Instant::now();
        let mut pacer = Pacer::new(now);
        assert!(pacer.redraw_signaled(now, false));
        pacer.drawn(now, true, now);
        assert_eq!(pacer.next(now, SHOWN), Next::AskRedraw);
        let minimized = Visibility {
            minimized: true,
            ..UNPACED
        };
        let check = Next::WaitUntil(now + HIDDEN_CHECK);
        assert_eq!(pacer.next(now, minimized), check);
        pacer.set_occluded(true);
        assert_eq!(pacer.next(now, minimized), Next::Sleep);
        assert_eq!(pacer.next(now, SHOWN), Next::Sleep);
        pacer.set_occluded(false);
        assert_eq!(pacer.next(now, SHOWN), Next::AskRedraw);
    }

    #[test]
    fn a_skipped_frame_waits_before_the_next_try() {
        let now = Instant::now();
        let mut pacer = Pacer::new(now);
        pacer.drawn(now, false, now);
        assert_eq!(pacer.next(now, SHOWN), Next::WaitUntil(now + RETRY));
        assert_eq!(pacer.next(now + RETRY, SHOWN), Next::Draw);
        pacer.drawn(now + RETRY, true, now + RETRY);
        assert_eq!(pacer.next(now + RETRY, SHOWN), Next::AskRedraw);
    }

    #[test]
    fn an_unpaced_window_draws_freely_only_while_the_compositor_answers() {
        let now = Instant::now();
        let mut pacer = Pacer::new(now);
        assert_eq!(pacer.next(now, UNPACED), Next::AskRedraw);
        assert!(pacer.redraw_signaled(now, true));
        assert_eq!(pacer.next(now, UNPACED), Next::Draw);
        assert!(!pacer.redraw_signaled(now, true));
        assert_eq!(pacer.next(now + SIGNAL_LIFE, UNPACED), Next::AskRedraw);
        assert!(pacer.redraw_signaled(now + SIGNAL_LIFE, true));
    }

    #[test]
    fn a_free_window_draws_when_its_limit_says_and_never_before() {
        let now = Instant::now();
        let mut pacer = Pacer::new(now);
        pacer.redraw_signaled(now, true);
        let limited = limited(UNPACED, "500");
        assert_eq!(pacer.next(now, limited), Next::Draw);
        pacer.drawn(now, true, now);
        let due = now + Duration::from_millis(2);
        assert_eq!(pacer.next(now, limited), Next::Due(due));
        assert_eq!(pacer.next(due, limited), Next::Draw);
    }

    #[test]
    fn a_window_drawn_while_it_is_resized_goes_on_after_one_period() {
        let start = Instant::now();
        let mut pacer = Pacer::new(start);
        let limited = limited(SHOWN, "50");
        assert_eq!(pacer.next(start, limited), Next::AskRedraw);
        let mut now = start;
        for _ in 0..300 {
            now += Duration::from_millis(7);
            assert!(pacer.redraw_signaled(now, false));
            pacer.drawn(now, true, now);
        }
        let due = now + Duration::from_millis(20);
        assert_eq!(pacer.next(now, limited), Next::Due(due));
        assert_eq!(pacer.next(due, limited), Next::AskRedraw);
    }

    #[test]
    fn a_paced_window_asks_for_the_refresh_nearest_to_its_limit() {
        let now = Instant::now();
        let mut pacer = Pacer::new(now);
        let limited = limited(SHOWN, "50");
        assert_eq!(pacer.next(now, limited), Next::AskRedraw);
        pacer.drawn(now, true, now);
        let half_a_refresh_early = now + Duration::from_millis(15);
        assert_eq!(pacer.next(now, limited), Next::Due(half_a_refresh_early));
        assert_eq!(pacer.next(half_a_refresh_early, limited), Next::AskRedraw);
    }

    #[derive(Debug, Default)]
    struct Offscreen(RefCell<Option<wgpu::Texture>>);

    impl Swapchain for Offscreen {
        fn window_surface(&self) -> Option<&wgpu::Surface<'static>> {
            None
        }

        fn capabilities(&self, _: &wgpu::Adapter) -> wgpu::SurfaceCapabilities {
            wgpu::SurfaceCapabilities {
                formats: vec![wgpu::TextureFormat::Rgba8Unorm],
                present_modes: vec![wgpu::PresentMode::Fifo, wgpu::PresentMode::Immediate],
                alpha_modes: vec![wgpu::CompositeAlphaMode::Opaque],
                usages: wgpu::TextureUsages::RENDER_ATTACHMENT,
                ..wgpu::SurfaceCapabilities::default()
            }
        }

        fn configure(&self, device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("offscreen"),
                size: wgpu::Extent3d {
                    width: config.width,
                    height: config.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: config.format,
                usage: config.usage,
                view_formats: &config.view_formats,
                texture_binding_view_dimension: None,
            });
            self.0.replace(Some(texture));
        }

        fn acquire(&self) -> Acquired {
            let texture = self.0.borrow();
            texture.as_ref().map_or(Acquired::Invalid, |texture| {
                Acquired::Frame(SwapchainFrame::offscreen(texture.clone()))
            })
        }
    }

    fn software() -> Result<Display, String> {
        let source = SurfaceSource::new(|_| Ok(Box::new(Offscreen::default())));
        let config = DisplayConfig {
            adapter: AdapterChoice::Software,
            unlocked: true,
        };
        let atlas = MaskImage {
            width: 8,
            height: 8,
            coverage: vec![255; 64],
        };
        let opened = pollster::block_on(Display::create(source, (64, 48), config, &atlas));
        opened.map_err(|err| err.to_string())
    }

    #[test]
    #[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
    fn the_stable_limit_paces_the_window_at_the_rate_it_holds() -> Result<(), String> {
        let mut display = software()?;
        let mut session = Session::new(0);
        session.apply(SettingChange::Vsync(VsyncMode::Unlocked));
        session.apply(SettingChange::Limit(FrameLimit::Stable));
        let settings = *session.settings();
        let mut watch = ScreenWatch::default();
        let refresh = watch.follow(Instant::now(), &mut display, || Some(50_000));
        assert_eq!(refresh, Duration::from_millis(20));
        let limit =
            |display: &Display| Visibility::of(display, settings, (false, false), refresh).limit;
        assert_eq!(limit(&display), FrameLimit::Stable);
        display.acquire(16.0);
        ToolScene::default().render(&mut display, &session, Overlays::default());
        let held = FrameLimit::from_id("50").ok_or("50")?;
        assert_eq!(limit(&display), held);
        Ok(())
    }

    #[test]
    #[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
    fn the_refresh_of_the_screen_is_asked_once_a_second_and_after_a_move() -> Result<(), String> {
        let mut display = software()?;
        let mut watch = ScreenWatch::default();
        let start = Instant::now();
        let period = |ms| Duration::from_millis(ms);
        for (at, read, expected) in [
            (0, Some(50_000), 20),
            (999, Some(100_000), 20),
            (1_000, Some(100_000), 10),
        ] {
            let found = watch.follow(start + period(at), &mut display, || read);
            assert_eq!(found, period(expected), "{at}");
        }
        watch.forget();
        let unknown = watch.follow(start + period(1_001), &mut display, || None);
        assert_eq!(unknown.as_millis(), 16);
        assert_eq!(watch.refresh_mhz(), None);
        Ok(())
    }
}
