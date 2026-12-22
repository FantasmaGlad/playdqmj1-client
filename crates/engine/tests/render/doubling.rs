use std::rc::Rc;

use playdqmj1_engine::renderer::Renderer;
use playdqmj1_engine::{
    DisplayMode, Instance, OutputMode, PictureFormat, Scale, Sizing, Window, WindowFrame,
    screen_layout,
};
use playdqmj1_gfx::{
    AdapterChoice, FilterMode, GpuContext, Mat4, ModelId, OverlayQuad, WindowSurface,
};

use crate::models::{Quad, RED, camera, model, scene};
use crate::support::{Picture, Screen, atlas, finish, picture_of, source};

const SIZE: (u32, u32) = (64, 48);

fn drawn(scale: Scale) -> Result<Picture, String> {
    let request =
        GpuContext::request_adapter(GpuContext::new_instance(), None, AdapterChoice::Software);
    let ctx = finish(request).map_err(|err| err.to_string())?;
    let screen = Rc::new(Screen::default());
    let swapchain = source(&screen)
        .open(&ctx.instance)
        .map_err(|err| err.to_string())?;
    let mut surface = WindowSurface::new(&ctx, swapchain, SIZE.0, SIZE.1, false)?;
    let mut renderer = Renderer::new(ctx, surface.format(), &atlas());
    let id = ModelId { rom: 1, index: 0 };
    renderer.insert_model(id, &model(&[Quad::plain(RED, 31)])?);
    let mut scene = scene(Some(camera(6.0)), None);
    let (sin, cos) = 0.4f32.sin_cos();
    let turned = Mat4([
        [cos, sin, 0.0, 0.0],
        [-sin, cos, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.4, 0.2, 0.0, 1.0],
    ]);
    scene.instances.push(Instance::new(id, turned));
    let overlay = [OverlayQuad {
        rect: [0, 0, 4, 4],
        texels: [0, 0, 1, 1],
        color: [0, 255, 0, 255],
    }];
    surface
        .acquire(&renderer.ctx, 16.0)
        .map_err(|err| err.to_string())?;
    let frame = WindowFrame {
        window: Window::Main,
        size: SIZE,
        scene: &scene,
        layout: screen_layout(
            (DisplayMode::Adaptive, PictureFormat::Auto),
            Window::Main,
            SIZE,
        ),
        mode: OutputMode::Window {
            samples: 1,
            sizing: Sizing::Fixed(scale),
        },
        filter: FilterMode::LinearSmooth,
        overlay: &overlay,
    };
    let mut missing = Vec::new();
    let mut encoded = renderer.begin(&scene, frame.filter, false, &mut missing);
    let stats = renderer.draw(&mut encoded, &mut surface, &frame);
    assert!(stats.is_some() && missing.is_empty());
    renderer.submit(encoded);
    picture_of(&renderer.ctx, &screen)
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_doubled_picture_is_the_average_of_its_pixels_at_the_same_place() -> Result<(), String> {
    let (single, doubled) = (drawn(Scale::Whole)?, drawn(Scale::Double)?);
    let reds = |picture: &Picture| -> Vec<u8> {
        let mut reds: Vec<u8> = picture.pixels.iter().map(|[red, ..]| *red).collect();
        reds.sort_unstable();
        reds.dedup();
        reds
    };
    assert_eq!(reds(&single), [0, 255]);
    let quarters = [0u8, 64, 128, 191, 255];
    let is_near = |a: u8, b: u8| a.abs_diff(b) <= 1;
    let levels = reds(&doubled);
    let quarter = |level: &u8| quarters.iter().any(|quarter| is_near(*level, *quarter));
    assert!(levels.iter().all(quarter), "{levels:?}");
    let drawn = |quarter: &u8| levels.iter().any(|level| is_near(*level, *quarter));
    assert!(quarters.iter().all(drawn), "{levels:?}");
    let pairs = single.pixels.iter().zip(&doubled.pixels);
    let opposite = pairs.filter(|(one, two)| one[0].abs_diff(two[0]) > 200);
    assert_eq!(opposite.count(), 0);
    Ok(())
}
