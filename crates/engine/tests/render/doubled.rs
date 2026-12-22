use std::rc::Rc;

use playdqmj1_engine::{
    DisplayMode, OutputMode, PictureFormat, Renderer, Window, WindowFrame, screen_layout,
};
use playdqmj1_gfx::{AdapterChoice, FilterMode, GpuContext, WindowSurface};

use crate::models::{camera, scene};
use crate::support::{FORMAT, atlas, finish, swapchain};

const SIZE: (u32, u32) = (64, 48);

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
