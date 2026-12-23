use std::rc::Rc;

use playdqmj1_engine::{
    Display, DisplayMode, FrameStats, Instance, Overlays, QualityPreset, Scene, SettingChange,
    Settings, Window, WindowState,
};
use playdqmj1_gfx::{DrawStats, Joint, Mat4, ModelId, OverlayQuad};

use crate::models::{Quad, RED, WHITE, camera, model, scene};
use crate::support::{Screen, display, picture, source};

const fn id(index: u32) -> ModelId {
    ModelId { rom: 1, index }
}

fn frame(display: &mut Display, scene: &Scene, mode: DisplayMode) -> FrameStats {
    let settings = Settings::default().with(SettingChange::Display(mode));
    display.acquire(16.0);
    display.render(scene, settings, Overlays::default())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn eight_instances_are_drawn_on_two_screens_with_their_own_camera() -> Result<(), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (256, 64))?;
    let colors = [RED, [0, 31, 0], [0, 0, 31], WHITE];
    for (index, color) in (0..).zip(colors) {
        display.insert_model(id(index), &model(&[Quad::plain(color, 31)])?);
    }
    let mut scene = scene(Some(camera(4.0)), Some(camera(8.0)));
    for column in 0..8u32 {
        let x = (f32::from(column as u8) - 3.5) * 0.7;
        let transform = Mat4::translation(x, 0.0, 0.0) * Mat4::uniform_scale(0.3);
        scene
            .instances
            .push(Instance::new(id(column % 4), transform));
    }
    let stats = frame(&mut display, &scene, DisplayMode::SplitScreen);
    assert_eq!(
        stats.scene,
        Some(DrawStats {
            draw_calls: 16,
            triangles: 32
        })
    );
    let picture = picture(&display, &screen)?;
    for (distance, first) in [(4.0f32, 0), (8.0, 128)] {
        let focal = 32.0 / (22.5f32.to_radians().tan() * distance);
        for column in 0..8u8 {
            let x = (f32::from(column) - 3.5) * 0.7 * focal + 64.0;
            let color = picture.at(first + x as u32, 32);
            let expected = colors[usize::from(column % 4)].map(|v| v / 31 * 255);
            assert_eq!(color, expected, "distance {distance} column {column}");
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_pose_moves_one_instance_and_not_the_other() -> Result<(), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (96, 64))?;
    display.insert_model(id(0), &model(&[Quad::plain(RED, 31)])?);
    let mut scene = scene(Some(camera(4.0)), None);
    let still = Instance::new(
        id(0),
        Mat4::translation(-1.0, 0.0, 0.0) * Mat4::uniform_scale(0.3),
    );
    let mut raised = still.clone();
    raised.transform = Mat4::translation(1.0, 0.0, 0.0) * Mat4::uniform_scale(0.3);
    raised.pose = Some(vec![Joint {
        position: Mat4::translation(0.0, 3.0, 0.0),
        ..Joint::IDENTITY
    }]);
    scene.instances.extend([still, raised]);
    frame(&mut display, &scene, DisplayMode::Adaptive);
    let picture = picture(&display, &screen)?;
    assert_eq!(picture.at(29, 32), [255, 0, 0]);
    assert_eq!(picture.at(67, 32), [0, 0, 0]);
    assert_eq!(picture.at(67, 14), [255, 0, 0]);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn each_window_draws_its_own_overlay() -> Result<(), String> {
    let screens = [Rc::new(Screen::default()), Rc::new(Screen::default())];
    let mut display = display(&screens[0], (16, 16))?;
    display
        .attach(Window::Secondary, source(&screens[1]), (32, 32))
        .map_err(|err| err.to_string())?;
    let quad = |rect, color| OverlayQuad {
        rect,
        texels: [0, 0, 1, 1],
        color,
    };
    let main = [quad([0, 0, 8, 16], [255, 0, 0, 255])];
    let secondary = [
        quad([0, 0, 32, 8], [0, 255, 0, 255]),
        quad([0, 24, 32, 8], [0, 0, 255, 255]),
    ];
    let settings = Settings::default().with(SettingChange::Display(DisplayMode::DualWindow));
    display.acquire(16.0);
    let overlays = Overlays {
        main: &main,
        secondary: &secondary,
    };
    let stats = display.render(&scene(None, None), settings, overlays);
    assert_eq!(stats.overlay_triangles, Some(6));
    assert_eq!(stats.scene, None);
    let first = picture(&display, &screens[0])?;
    let second = picture(&display, &screens[1])?;
    assert_eq!(first.at(2, 8), [255, 0, 0]);
    assert_eq!(first.at(12, 8), [0, 0, 0]);
    assert_eq!(second.at(16, 4), [0, 255, 0]);
    assert_eq!(second.at(16, 16), [0, 0, 0]);
    assert_eq!(second.at(16, 28), [0, 0, 255]);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_model_that_is_not_loaded_is_reported_once() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), (16, 16))?;
    let mut scene = scene(Some(camera(4.0)), None);
    scene.instances.push(Instance::new(id(7), Mat4::IDENTITY));
    for _ in 0..3 {
        let stats = frame(&mut display, &scene, DisplayMode::Adaptive);
        assert_eq!(stats.scene, None);
    }
    assert_eq!(display.take_events(), ["model 7 of rom 1 is not loaded"]);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn models_share_the_texture_of_one_identifier_within_one_rom() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), (16, 16))?;
    let textures = |display: &Display| display.report().map(|report| report.memory.textures);
    let empty = textures(&display).ok_or("report")?;
    let texels = [[255; 4]; 4];
    let quad = || Quad::plain(WHITE, 31).textured(9, &texels);
    display.insert_model(id(0), &model(&[quad(), quad()])?);
    display.insert_model(id(1), &model(&[quad()])?);
    assert_eq!(textures(&display), Some(empty + 1));
    display.insert_model(ModelId { rom: 2, index: 0 }, &model(&[quad()])?);
    assert_eq!(textures(&display), Some(empty + 2));
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn models_left_unused_make_room_for_the_ones_on_screen() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), (16, 16))?;
    let mut scene = scene(Some(camera(4.0)), None);
    let pixels = vec![255u8; 1024 * 1024 * 4];
    for index in 0..60u32 {
        let mut quad = Quad::plain(WHITE, 31);
        quad.texture = Some(crate::models::texture(index as usize, 1024, &pixels));
        display.insert_model(id(index), &model(&[quad])?);
        scene.instances = vec![
            Instance::new(id(0), Mat4::IDENTITY),
            Instance::new(id(index), Mat4::IDENTITY),
        ];
        frame(&mut display, &scene, DisplayMode::Adaptive);
        let bytes = display.report().ok_or("report")?.memory.allocated_bytes;
        assert!(bytes < 140 << 20, "{index}: {bytes}");
    }
    assert!(display.has_model(id(0)) && display.has_model(id(59)));
    assert!(!display.has_model(id(1)));
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn opaque_draws_of_one_material_become_a_single_call() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), (16, 16))?;
    let colors = [RED, WHITE, RED, WHITE, RED];
    let mut loaded = model(&colors.map(|color| Quad::plain(color, 31)))?;
    for (index, draw) in (0..).zip(&mut loaded.mesh.draws) {
        draw.material = Some(index % 2);
    }
    display.insert_model(id(0), &loaded);
    let mut scene = scene(Some(camera(4.0)), None);
    scene.instances.push(Instance::new(id(0), Mat4::IDENTITY));
    let stats = frame(&mut display, &scene, DisplayMode::Adaptive);
    assert_eq!(
        stats.scene,
        Some(DrawStats {
            draw_calls: 2,
            triangles: 10
        })
    );
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn the_second_window_is_released_with_the_mode_that_uses_it() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), (16, 16))?;
    let scene = scene(Some(camera(4.0)), Some(camera(4.0)));
    for mode in DisplayMode::ALL {
        display
            .attach(
                Window::Secondary,
                source(&Rc::new(Screen::default())),
                (32, 32),
            )
            .map_err(|err| err.to_string())?;
        frame(&mut display, &scene, mode);
        let expected = if mode == DisplayMode::DualWindow {
            WindowState::Ready
        } else {
            WindowState::Detached
        };
        assert_eq!(display.window_state(Window::Secondary), expected);
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn the_overlay_is_drawn_around_a_picture_smaller_than_its_window() -> Result<(), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (600, 400))?;
    let corners = [[0, 0], [592, 0], [0, 392], [592, 392], [296, 196]];
    let overlay = corners.map(|[x, y]| OverlayQuad {
        rect: [x, y, 8, 8],
        texels: [0, 0, 1, 1],
        color: [255, 0, 0, 255],
    });
    let settings = Settings::default().with(SettingChange::Quality(QualityPreset::Classic));
    let overlays = Overlays {
        main: &overlay,
        secondary: &[],
    };
    display.acquire(16.0);
    display.render(&scene(Some(camera(4.0)), None), settings, overlays);
    let picture = picture(&display, &screen)?;
    for [x, y] in corners {
        assert_eq!(
            picture.at(x as u32 + 4, y as u32 + 4),
            [255, 0, 0],
            "{x} {y}"
        );
    }
    assert_eq!(picture.at(20, 20), [0, 0, 0]);
    Ok(())
}
