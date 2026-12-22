use std::rc::Rc;

use playdqmj1_engine::diagnostics::cause;
use playdqmj1_engine::{
    Display, DisplayMode, DisplayState, Instance, OutputMode, Overlays, PictureFormat,
    QualityPreset, Renderer, Scene, SettingChange, SettingKind, Settings, Window, WindowFrame,
    screen_layout,
};
use playdqmj1_gfx::{
    AdapterChoice, FilterMode, GpuContext, Mat4, ModelId, TimingState, WindowSurface,
};

use crate::models::{Quad, RED, camera, model, scene};
use crate::support::{FORMAT, Screen, atlas, display, finish, source, swapchain};

const SIZE: (u32, u32) = (64, 48);
const MOST_FRAMES: u32 = 20_000;

fn weighing(display: &mut Display, index: u32, quads: usize) -> Result<Scene, String> {
    let id = ModelId { rom: 1, index };
    if !display.has_model(id) {
        display.insert_model(id, &model(&vec![Quad::plain(RED, 31); quads])?);
    }
    let mut scene = scene(Some(camera(4.0)), Some(camera(4.0)));
    scene.instances.push(Instance::new(id, Mat4::IDENTITY));
    Ok(scene)
}

fn with(quality: QualityPreset) -> Settings {
    Settings::default().with(SettingChange::Quality(quality))
}

fn frame(display: &mut Display, scene: &Scene, settings: Settings) {
    display.acquire(16.0);
    display.render(scene, settings, Overlays::default());
}

fn settle(display: &mut Display, scene: &Scene) -> Result<(), String> {
    let ultra = with(QualityPreset::Ultra);
    for frames in 0..MOST_FRAMES {
        frame(display, scene, ultra);
        if frames > 3 && display.gpu_timing() == Some(TimingState::Idle) {
            return Ok(());
        }
        std::thread::yield_now();
    }
    Err(format!("never settled, {:?}", display.take_events()))
}

const fn window(samples: u32, scale: u32) -> OutputMode {
    OutputMode::Window { samples, scale }
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_scale_already_drawn_at_this_size_creates_no_target() -> Result<(), String> {
    let instance = GpuContext::new_instance();
    let ctx = finish(GpuContext::request_adapter(
        instance,
        None,
        AdapterChoice::Software,
    ))
    .map_err(|err| err.to_string())?;
    let mut surface = WindowSurface::new(&ctx, swapchain(&Rc::default()), SIZE.0, SIZE.1, false)?;
    let mut renderer = Renderer::new(ctx, FORMAT, &atlas());
    let scene = scene(Some(camera(4.0)), None);
    let mut draw = |mode: OutputMode, size: (u32, u32)| {
        surface.resize(&renderer.ctx, size.0, size.1);
        surface
            .acquire(&renderer.ctx, 16.0)
            .map_err(|err| err.to_string())?;
        let mut encoded = renderer.begin(&scene, FilterMode::Detailed, false, &mut Vec::new());
        let frame = WindowFrame {
            window: Window::Main,
            size,
            scene: &scene,
            layout: screen_layout(
                (DisplayMode::Adaptive, PictureFormat::Auto),
                Window::Main,
                size,
            ),
            mode,
            filter: FilterMode::Detailed,
            overlay: &[],
        };
        let drawn = renderer.draw(&mut encoded, &mut surface, &frame);
        drawn.ok_or("not drawn")?;
        renderer.submit(encoded);
        Ok::<_, String>(renderer.memory())
    };
    let single = draw(window(4, 1), SIZE)?;
    let both = draw(window(4, 2), SIZE)?;
    assert_eq!(both.0, single.0 + 3);
    for scale in [2, 1, 1, 2, 1, 2] {
        assert_eq!(draw(window(4, scale), SIZE)?, both, "{scale}");
    }
    let resized = draw(window(4, 2), (SIZE.0, SIZE.1 + 1))?;
    assert_eq!(resized.0, both.0 - 2);
    assert_eq!(draw(window(4, 1), SIZE)?, single);
    draw(window(4, 2), SIZE)?;
    assert_eq!(draw(window(1, 1), SIZE)?.0, single.0 - 1);
    Ok(())
}

fn too_wide(display: &Display) -> Result<(u32, u32), String> {
    let limits = display.context().ok_or("device")?.device.limits();
    Ok((limits.max_texture_dimension_2d / 2 + 8, 4))
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_window_enlarged_in_high_is_never_doubled_nor_priced_doubled() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), SIZE)?;
    let scene = weighing(&mut display, 0, 1)?;
    settle(&mut display, &scene)?;
    let (width, height) = too_wide(&display)?;
    let high = with(QualityPreset::High);
    frame(&mut display, &scene, high);
    display.resize(Window::Main, width, height);
    display.compare(Some(SettingKind::Quality));
    for _ in 0..MOST_FRAMES {
        if display.costs().quality.is_some() {
            break;
        }
        frame(&mut display, &scene, high);
        std::thread::yield_now();
    }
    let line = display.costs().quality.ok_or("no costs")?;
    assert_eq!(line.supersampling_gap, Some(cause::PICTURE_TOO_LARGE));
    let ultra = line.values[2]
        .ok_or("not measured")?
        .map_err(str::to_owned)?;
    assert_eq!(ultra.picture.drawn, (width, height));
    display.compare(None);
    frame(&mut display, &scene, with(QualityPreset::Ultra));
    assert_eq!(display.output(), Some(window(4, 1)));
    assert_eq!(display.take_events(), Vec::<String>::new());
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn another_device_is_measured_like_the_first() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), SIZE)?;
    let scene = weighing(&mut display, 0, 1)?;
    settle(&mut display, &scene)?;
    display.lose_device("the test");
    display.acquire(0.0);
    for _ in 0..MOST_FRAMES {
        if display.state() == DisplayState::Ready {
            break;
        }
        display.acquire(0.0);
    }
    let scene = weighing(&mut display, 0, 1)?;
    frame(&mut display, &scene, with(QualityPreset::Ultra));
    assert_eq!(display.output(), Some(window(4, 1)));
    frame(&mut display, &scene, with(QualityPreset::Ultra));
    assert_ne!(display.gpu_timing(), Some(TimingState::Idle));
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_closed_window_weighs_nothing_in_the_next_measure() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), SIZE)?;
    display
        .attach(Window::Secondary, source(&Rc::default()), SIZE)
        .map_err(|err| err.to_string())?;
    let light = weighing(&mut display, 0, 32)?;
    let heavy = weighing(&mut display, 1, 65)?;
    let dual = with(QualityPreset::Ultra).with(SettingChange::Display(DisplayMode::DualWindow));
    for _ in 0..3 {
        frame(&mut display, &light, dual);
    }
    settle(&mut display, &light)?;
    for _ in 0..2 {
        frame(&mut display, &heavy, with(QualityPreset::Ultra));
    }
    assert_ne!(display.gpu_timing(), Some(TimingState::Idle));
    Ok(())
}
