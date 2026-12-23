use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use playdqmj1_engine::{
    Display, DisplayConfig, DisplayMode, FrameLimit, FrameRate, Key, PictureFormat, PlatformReport,
    QualityPreset, Resolution, Scale, Session, SettingChange, Stopwatch, SurfaceSource, VsyncMode,
    Window, WindowState,
};
use playdqmj1_gfx::{Acquired, AdapterChoice, Swapchain, SwapchainFrame, TimingState, wgpu};
use playdqmj1_ui::{FrameWaits, Frontend};

const ACQUISITION_MS: f64 = 100.0;
const WORK_MS: f64 = 7.0;

#[derive(Debug, Default)]
struct Slow {
    clock: Rc<Cell<f64>>,
    texture: RefCell<Option<wgpu::Texture>>,
}

impl Swapchain for Slow {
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
            label: Some("slow_swapchain"),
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
        self.texture.replace(Some(texture));
    }

    fn acquire(&self) -> Acquired {
        self.clock.set(self.clock.get() + ACQUISITION_MS);
        let texture = self.texture.borrow();
        texture.as_ref().map_or(Acquired::Invalid, |texture| {
            Acquired::Frame(SwapchainFrame::offscreen(texture.clone()))
        })
    }
}

fn finish<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    loop {
        let mut context = Context::from_waker(Waker::noop());
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        std::thread::yield_now();
    }
}

fn opened(ui: &Frontend, clock: &Rc<Cell<f64>>, size: (u32, u32)) -> Result<Display, String> {
    let screen = Rc::clone(clock);
    let source = SurfaceSource::new(move |_| {
        Ok(Box::new(Slow {
            clock: Rc::clone(&screen),
            texture: RefCell::default(),
        }))
    });
    let config = DisplayConfig {
        adapter: AdapterChoice::Software,
        unlocked: false,
    };
    let opened = finish(Display::create(source, size, config, ui.atlas()));
    opened.map_err(|err| err.to_string())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn every_layout_is_drawn_in_the_smallest_windows_and_none_in_an_empty_one() -> Result<(), String> {
    let mut ui = Frontend::new(Session::new(0));
    ui.session.log.push("audio thread stopped");
    ui.flags.visible = true;
    ui.key_down(Key::Escape);
    let mut display = opened(&ui, &Rc::default(), (0, 0))?;
    let half = SettingChange::Resolution(Resolution::Fixed(Scale::Half));
    for quality in QualityPreset::ALL.map(SettingChange::Quality) {
        ui.session.apply(quality);
        for change in DisplayMode::ALL.map(SettingChange::Display) {
            ui.session.apply(change);
            for format in ["auto", "window", "4:1", "1:3"] {
                let format = PictureFormat::from_id(format).ok_or(format)?;
                ui.session.apply(SettingChange::Format(format));
                ui.session.apply(half);
                for size in [(0, 0), (1, 1), (19, 1), (0, 9), (1, 19), (3, 2)] {
                    display.resize(Window::Main, size.0, size.1);
                    display.acquire(16.0);
                    let report = |_: &Display| PlatformReport::new("native", "tick_frame");
                    let stats = ui.frame(&mut display, 16.0, FrameWaits::default(), report);
                    let is_drawn = size.0 > 0 && size.1 > 0;
                    assert_eq!(stats.overlay_triangles.is_some(), is_drawn, "{size:?}");
                    assert_eq!(ui.overlay().is_empty(), !is_drawn, "{size:?}");
                }
            }
        }
    }
    assert_eq!(ui.session.log.len(), 1, "{:?}", ui.session.log);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn the_cpu_time_is_the_work_of_the_image_without_its_waits() -> Result<(), String> {
    let clock = Rc::new(Cell::new(0.0));
    let mut ui = Frontend::new(Session::new(0));
    ui.flags.visible = true;
    let mut display = opened(&ui, &clock, (64, 48))?;
    let now = Rc::clone(&clock);
    display.set_stopwatch(Stopwatch::new(move || now.get()));
    for _ in 0..3 {
        display.acquire_timed(300.0, || clock.get());
        let waited = display.acquire_wait_ms();
        assert_eq!(waited, Some(ACQUISITION_MS as f32));
        let waits = FrameWaits {
            acquire_ms: waited,
            idle_ms: None,
        };
        ui.frame(&mut display, 300.0, waits, |_| {
            clock.set(clock.get() + WORK_MS);
            PlatformReport::new("native", "tick_frame")
        });
        clock.set(clock.get() + ACQUISITION_MS);
        display.present();
    }
    assert_eq!(ui.session.cpu_ms, Ok(WORK_MS as f32));
    Ok(())
}

#[derive(Debug, Clone, Copy, Default)]
struct LoadMs {
    work: f64,
    idle: f32,
    acquire: f32,
    present: f64,
}

const FLOOR_HZ: u16 = 30;
const FASTER_THAN_THE_FLOOR_MS: f32 = 5.0;
const ENOUGH_TO_RISE: u32 = 1_000;
const MOST_FRAMES: u32 = 50_000;

struct Bench {
    ui: Frontend,
    display: Display,
}

impl Bench {
    fn new(load: LoadMs, changes: &[SettingChange]) -> Result<Self, String> {
        let mut ui = Frontend::new(Session::new(0));
        for change in changes {
            ui.session.apply(*change);
        }
        let mut display = opened(&ui, &Rc::default(), (64, 48))?;
        display.set_refresh_hz(Ok(f32::from(FLOOR_HZ)));
        let clock = Cell::new(0.0);
        display.set_stopwatch(Stopwatch::new(move || {
            clock.set(clock.get() + load.work);
            clock.get()
        }));
        Ok(Self { ui, display })
    }

    fn frame(&mut self, load: LoadMs) -> Result<(), String> {
        self.display.acquire(FASTER_THAN_THE_FLOOR_MS);
        let waits = FrameWaits {
            acquire_ms: Some(load.acquire),
            idle_ms: Some(load.idle),
        };
        let report = |_: &Display| PlatformReport::new("native", "tick_frame");
        let ui = &mut self.ui;
        ui.frame(&mut self.display, FASTER_THAN_THE_FLOOR_MS, waits, report);
        let clock = Cell::new(0.0);
        self.display
            .present_timed(|| clock.replace(clock.get() + load.present));
        let ctx = self.display.context().ok_or("no gpu device")?;
        let polled = ctx.device.poll(wgpu::PollType::wait_indefinitely());
        polled.map(drop).map_err(|err| err.to_string())
    }
}

fn rises(load: LoadMs, frames: u32) -> Result<bool, String> {
    let stable = [
        SettingChange::Vsync(VsyncMode::Unlocked),
        SettingChange::Limit(FrameLimit::Stable),
        SettingChange::Resolution(Resolution::Fixed(Scale::Whole)),
    ];
    let mut bench = Bench::new(load, &stable)?;
    bench.frame(load)?;
    for _ in 0..frames {
        bench.frame(load)?;
        let stable = bench.ui.session.resolution.stable;
        if stable.map(FrameRate::per_second) != Ok(FLOOR_HZ) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn the_stable_rate_knows_the_work_and_each_wait_of_an_image() -> Result<(), String> {
    let light = LoadMs {
        work: 1.0,
        ..LoadMs::default()
    };
    assert!(rises(light, MOST_FRAMES)?);
    for held in [
        LoadMs {
            work: 30.0,
            ..light
        },
        LoadMs {
            idle: 60.0,
            ..light
        },
        LoadMs {
            acquire: 40.0,
            ..light
        },
        LoadMs {
            present: 40.0,
            ..light
        },
    ] {
        assert!(!rises(held, ENOUGH_TO_RISE)?, "{held:?}");
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn the_gpu_is_timed_while_a_panel_shows_it_and_the_scale_drawn_is_reported() -> Result<(), String> {
    let half = SettingChange::Resolution(Resolution::Fixed(Scale::Half));
    for (is_open, is_visible) in [(false, false), (true, false), (false, true)] {
        let mut bench = Bench::new(LoadMs::default(), &[half])?;
        bench.ui.menu.open = is_open;
        bench.ui.flags.visible = is_visible;
        for _ in 0..10 {
            bench.frame(LoadMs::default())?;
        }
        let expected = if is_open || is_visible {
            TimingState::Measured
        } else {
            TimingState::Idle
        };
        assert_eq!(bench.display.gpu_timing(), Some(expected), "{is_open}");
        assert_eq!(bench.ui.session.resolution.scale, Ok(Scale::Half));
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_bottom_window_that_never_comes_back_leaves_the_game_in_one_window() -> Result<(), String> {
    let mut ui = Frontend::new(Session::new(0));
    let mut display = opened(&ui, &Rc::default(), (64, 48))?;
    let is_closed = Rc::new(Cell::new(false));
    let closed = Rc::clone(&is_closed);
    let source = SurfaceSource::new(move |_| {
        if closed.get() {
            return Err(String::from("refused by the test"));
        }
        Ok(Box::new(Slow::default()))
    });
    let attached = display.attach(Window::Secondary, source, (32, 24));
    attached.map_err(|err| err.to_string())?;
    let dual = SettingChange::Display(DisplayMode::DualWindow);
    ui.session.apply(dual);
    is_closed.set(true);
    display.lose_device("the test");
    let mut steps = 0;
    while ui.session.settings().display == DisplayMode::DualWindow {
        display.acquire(500.0);
        let report = |_: &Display| PlatformReport::new("native", "tick_frame");
        ui.frame(&mut display, 500.0, FrameWaits::default(), report);
        steps += 1;
        assert!(steps < 100);
    }
    assert!(steps > 40, "{steps}");
    assert_eq!(ui.session.settings().display, DisplayMode::Adaptive);
    let report = |_: &Display| PlatformReport::new("native", "tick_frame");
    ui.frame(&mut display, 16.0, FrameWaits::default(), report);
    assert_eq!(
        display.window_state(Window::Secondary),
        WindowState::Detached
    );
    let abandoned = "secondary window: surface creation failed: refused by the test, abandoned";
    assert!(ui.session.log.lines().any(|line| line == abandoned));
    Ok(())
}
