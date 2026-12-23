use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use playdqmj1_engine::{
    Display, DisplayConfig, DisplayMode, Key, PictureFormat, PlatformReport, QualityPreset,
    Resolution, Scale, Session, SettingChange, Stopwatch, SurfaceSource, Window,
};
use playdqmj1_gfx::{Acquired, AdapterChoice, Swapchain, SwapchainFrame, wgpu};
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
            present_modes: vec![wgpu::PresentMode::Fifo],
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
