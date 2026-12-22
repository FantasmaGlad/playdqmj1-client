use std::rc::Rc;

use playdqmj1_engine::diagnostics::cause;
use playdqmj1_engine::{
    Display, DisplayMode, FrameLimit, Instance, OutputMode, Overlays, Pace, PictureFormat,
    QualityPreset, Renderer, Resolution, Scale, Scene, SettingChange, Settings, Sizing, VsyncMode,
    Window, WindowFrame, screen_layout,
};
use playdqmj1_gfx::{
    AdapterChoice, FilterMode, GpuContext, Mat4, ModelId, OverlayQuad, WindowSurface, wgpu,
};

use crate::models::{Quad, RED, camera, model, scene};
use crate::support::{Picture, Screen, atlas, display, finish, picture_of, source};

const SIZE: (u32, u32) = (64, 48);
const ID: ModelId = ModelId { rom: 1, index: 0 };
const MOST_FRAMES: u32 = 100_000;

struct Bench {
    renderer: Renderer,
    surface: WindowSurface,
    screen: Rc<Screen>,
    scene: Scene,
}

impl Bench {
    fn new() -> Result<Self, String> {
        let request =
            GpuContext::request_adapter(GpuContext::new_instance(), None, AdapterChoice::Software);
        let ctx = finish(request).map_err(|err| err.to_string())?;
        let screen = Rc::new(Screen::default());
        let swapchain = source(&screen)
            .open(&ctx.instance)
            .map_err(|err| err.to_string())?;
        let surface = WindowSurface::new(&ctx, swapchain, SIZE.0, SIZE.1, false)?;
        let mut renderer = Renderer::new(ctx, surface.format(), &atlas());
        renderer.insert_model(ID, &model(&[Quad::plain(RED, 31)])?);
        Ok(Self {
            renderer,
            surface,
            screen,
            scene: slanted(),
        })
    }

    fn draw(&mut self, samples: u32, sizing: Sizing, size: (u32, u32)) -> Result<(), String> {
        self.surface.resize(&self.renderer.ctx, size.0, size.1);
        self.surface
            .acquire(&self.renderer.ctx, 16.0)
            .map_err(|err| err.to_string())?;
        let overlay = [OverlayQuad {
            rect: [0, 0, 5, 3],
            texels: [0, 0, 1, 1],
            color: [0, 255, 0, 255],
        }];
        let screens = (DisplayMode::Adaptive, PictureFormat::Auto);
        let frame = WindowFrame {
            window: Window::Main,
            size,
            scene: &self.scene,
            layout: screen_layout(screens, Window::Main, size),
            mode: OutputMode::Window { samples, sizing },
            filter: FilterMode::LinearSmooth,
            overlay: &overlay,
        };
        let mut missing = Vec::new();
        let mut encoded = self
            .renderer
            .begin(&self.scene, frame.filter, false, &mut missing);
        let drawn = self.renderer.draw(&mut encoded, &mut self.surface, &frame);
        drawn.ok_or("not drawn")?;
        self.renderer.submit(encoded);
        Ok(())
    }

    fn picture(&self) -> Result<Picture, String> {
        picture_of(&self.renderer.ctx, &self.screen)
    }
}

fn slanted() -> Scene {
    let mut scene = scene(Some(camera(3.0)), None);
    let (sin, cos) = 0.4f32.sin_cos();
    let turned = Mat4([
        [cos, sin, 0.0, 0.0],
        [-sin, cos, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [1.2, -0.7, 0.0, 1.0],
    ]);
    scene.instances.push(Instance::new(ID, turned));
    scene
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_step_that_fits_the_target_already_there_creates_nothing() -> Result<(), String> {
    use Scale::{Half, ThreeQuarters, TwoThirds, Whole};
    for samples in [1, 4] {
        let mut bench = Bench::new()?;
        bench.draw(samples, Sizing::Auto(Whole), SIZE)?;
        let auto = bench.renderer.memory();
        for scale in [ThreeQuarters, TwoThirds, Half, TwoThirds, Whole, Half] {
            bench.draw(samples, Sizing::Auto(scale), SIZE)?;
            assert_eq!(bench.renderer.memory(), auto, "auto {scale:?}");
        }
        bench.draw(samples, Sizing::Auto(Half), (SIZE.0, SIZE.1 - 2))?;
        assert!(bench.renderer.memory() < auto);
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_chosen_size_takes_the_memory_of_its_own_pixels() -> Result<(), String> {
    for samples in [1, 4] {
        let mut bench = Bench::new()?;
        let bytes = |bench: &mut Bench, scale| {
            bench.draw(samples, Sizing::Fixed(scale), SIZE)?;
            Ok::<u64, String>(bench.renderer.memory().1)
        };
        let double = bytes(&mut bench, Scale::Double)?;
        let half = bytes(&mut bench, Scale::Half)?;
        let color = if samples == 1 { 1 } else { 5 };
        let pixel = u64::from(4 * color + 4 * samples);
        let pixels = |scale: Scale| {
            let (width, height) = scale.size(SIZE);
            u64::from(width) * u64::from(height)
        };
        let less = pixels(Scale::Double) - pixels(Scale::Half);
        assert_eq!(double - half, less * pixel);
        assert_eq!(bytes(&mut bench, Scale::Double)?, double);
    }
    Ok(())
}

fn farthest(one: &Picture, other: &Picture) -> u8 {
    let pairs = one.pixels.iter().zip(&other.pixels);
    let gaps = pairs.flat_map(|(a, b)| [0, 1, 2, 3].map(|part| a[part].abs_diff(b[part])));
    gaps.max().unwrap_or(u8::MAX)
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_part_of_a_target_shows_what_a_target_of_its_size_shows() -> Result<(), String> {
    for samples in [1, 4] {
        for scale in [Scale::Half, Scale::TwoThirds, Scale::ThreeQuarters] {
            let mut exact = Bench::new()?;
            exact.draw(samples, Sizing::Fixed(scale), SIZE)?;
            let exact = exact.picture()?;
            let mut part = Bench::new()?;
            part.scene.params.clear = [0.0, 0.0, 1.0];
            part.draw(samples, Sizing::Auto(Scale::ThreeQuarters), SIZE)?;
            part.scene.params.clear = [0.0; 3];
            part.draw(samples, Sizing::Auto(scale), SIZE)?;
            let part = part.picture()?;
            assert!(farthest(&exact, &part) <= 1, "{samples} {scale:?}");
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn menus_and_texts_keep_the_pixels_of_the_window() -> Result<(), String> {
    for scale in Scale::ALL {
        let mut bench = Bench::new()?;
        bench.draw(1, Sizing::Fixed(scale), SIZE)?;
        let picture = bench.picture()?;
        for (x, y) in (0..8).flat_map(|x| (0..6).map(move |y| (x, y))) {
            let expected = if x < 5 && y < 3 { [0, 255, 0] } else { [0; 3] };
            assert_eq!(picture.at(x, y), expected, "{scale:?} {x} {y}");
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_target_the_gpu_refuses_is_reported_and_the_next_size_is_drawn() -> Result<(), String> {
    let mut bench = Bench::new()?;
    let limits = bench.renderer.ctx.device.limits();
    let wide = (limits.max_texture_dimension_2d / 2 + 8, 4);
    bench.draw(1, Sizing::Fixed(Scale::Double), wide)?;
    assert_eq!(bench.renderer.take_refusal(), Some(cause::REFUSED));
    assert_eq!(bench.renderer.take_refusal(), None);
    let mut events = Vec::new();
    bench.renderer.ctx.errors.drain(&mut events);
    assert_eq!(events.len(), 1, "{events:?}");
    bench.draw(1, Sizing::Fixed(Scale::Whole), wide)?;
    assert_eq!(bench.renderer.take_refusal(), None);
    bench.renderer.ctx.errors.drain(&mut events);
    assert_eq!(events.len(), 1, "{events:?}");
    Ok(())
}

fn at(resolution: Resolution) -> Settings {
    Settings::default()
        .with(SettingChange::Quality(QualityPreset::High))
        .with(SettingChange::Vsync(VsyncMode::Unlocked))
        .with(SettingChange::Resolution(resolution))
}

fn frame(display: &mut Display, scene: &Scene, settings: Settings) {
    display.acquire(16.0);
    display.pace(Pace {
        period_ms: 16.0,
        cpu_ms: Ok(0.000_1),
    });
    display.render(scene, settings, Overlays::default());
}

fn ready(size: (u32, u32)) -> Result<(Display, Scene), String> {
    let mut display = display(&Rc::new(Screen::default()), size)?;
    display.insert_model(ID, &model(&[Quad::plain(RED, 31)])?);
    Ok((display, slanted()))
}

const fn window(sizing: Sizing) -> OutputMode {
    OutputMode::Window { samples: 1, sizing }
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_value_too_large_for_the_card_draws_the_next_one_and_says_so_once() -> Result<(), String> {
    let (mut display, scene) = ready(SIZE)?;
    let double = at(Resolution::Fixed(Scale::Double));
    frame(&mut display, &scene, double);
    assert_eq!(display.output(), Some(window(Sizing::Fixed(Scale::Double))));
    assert_eq!(display.take_events(), Vec::<String>::new());
    let widest = display.context().ok_or("device")?.device.limits();
    display.resize(Window::Main, widest.max_texture_dimension_2d / 3 * 2 + 1, 4);
    for _ in 0..3 {
        frame(&mut display, &scene, double);
    }
    assert_eq!(display.output(), Some(window(Sizing::Fixed(Scale::Whole))));
    let report = display.resolution();
    assert_eq!(report.scale, Ok(Scale::Whole));
    let too_large = Some(cause::TOO_LARGE);
    assert_eq!(report.gaps, [None, None, None, None, too_large, too_large]);
    assert_eq!(
        display.take_events(),
        ["resolution 200% not drawn, 100% instead: too large"]
    );
    display.resize(Window::Main, SIZE.0, SIZE.1);
    frame(&mut display, &scene, double);
    assert_eq!(display.output(), Some(window(Sizing::Fixed(Scale::Double))));
    assert_eq!(display.take_events(), Vec::<String>::new());
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn auto_falls_when_the_gpu_misses_its_target_and_a_fixed_value_stops_it() -> Result<(), String> {
    let (mut display, scene) = ready((640, 480))?;
    let auto = at(Resolution::Auto);
    frame(&mut display, &scene, auto);
    assert_eq!(display.resolution().target_ms, Err(cause::NOT_REPORTED));
    let memory = |display: &Display| display.report().map(|report| report.memory);
    let before = memory(&display);
    display.set_refresh_hz(Ok(1_000_000.0));
    let lower = Some(window(Sizing::Auto(Scale::ThreeQuarters)));
    let mut least_ms = 16.0f32;
    for _ in 0..MOST_FRAMES {
        display.acquire(16.0);
        least_ms = display.gpu_ms().map_or(least_ms, |ms| ms.min(least_ms));
        display.pace(Pace {
            period_ms: least_ms,
            cpu_ms: Ok(0.000_1),
        });
        display.render(&scene, auto, Overlays::default());
        assert_eq!(memory(&display), before);
        if display.output() == lower {
            break;
        }
        std::thread::yield_now();
    }
    assert_eq!(display.output(), lower);
    let whole = at(Resolution::Fixed(Scale::Whole));
    frame(&mut display, &scene, whole);
    assert_eq!(display.output(), Some(window(Sizing::Fixed(Scale::Whole))));
    assert_eq!(display.resolution().target_ms, Err(cause::FIXED_RESOLUTION));
    frame(&mut display, &scene, auto);
    assert_eq!(display.output(), Some(window(Sizing::Auto(Scale::Whole))));
    let classic = auto.with(SettingChange::Quality(QualityPreset::Classic));
    frame(&mut display, &scene, classic);
    assert_eq!(display.output(), Some(OutputMode::Classic));
    assert_eq!(display.resolution().scale, Err(cause::CONSOLE_PICTURE));
    assert_eq!(display.take_events(), Vec::<String>::new());
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn the_stable_limit_holds_a_rate_only_without_vsync() -> Result<(), String> {
    let (mut display, scene) = ready(SIZE)?;
    let stable = SettingChange::Limit(FrameLimit::Stable);
    let free = at(Resolution::Fixed(Scale::Whole)).with(stable);
    let gap = |display: &Display| display.resolution().stable.err();
    frame(&mut display, &scene, at(Resolution::Auto));
    assert_eq!(gap(&display), Some(cause::OTHER_LIMIT));
    assert_eq!(display.limit(free), FrameLimit::Stable);
    display.set_refresh_hz(Ok(50.0));
    frame(&mut display, &scene, free);
    let floor = FrameLimit::from_id("50").ok_or("50")?;
    assert_eq!(gap(&display), Some(cause::FOLLOWS_SCREEN));
    let screen = Rc::new(Screen::default());
    screen
        .present_modes
        .replace(vec![wgpu::PresentMode::Immediate]);
    let mut display = crate::support::display(&screen, SIZE)?;
    display.insert_model(ID, &model(&[Quad::plain(RED, 31)])?);
    display.set_refresh_hz(Ok(50.0));
    for _ in 0..2 {
        frame(&mut display, &scene, free);
    }
    assert_eq!(display.limit(free), floor);
    assert_eq!(display.limit(at(Resolution::Auto)), FrameLimit::Unlimited);
    for _ in 0..2 {
        frame(
            &mut display,
            &scene,
            free.with(SettingChange::Vsync(VsyncMode::Auto)),
        );
    }
    assert_eq!(gap(&display), Some(cause::FOLLOWS_SCREEN));
    Ok(())
}
