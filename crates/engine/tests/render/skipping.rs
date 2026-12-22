use std::rc::Rc;

use playdqmj1_engine::{
    Display, DisplayMode, Instance, Overlays, Scene, SettingChange, Settings, Window,
};
use playdqmj1_gfx::{Mat4, ModelId, TimingState};

use crate::models::{Quad, WHITE, camera, model, scene, texture};
use crate::support::{Fault, Picture, Screen, display, picture, source};

const SIZE: (u32, u32) = (64, 48);
const FRAMES: usize = 12;

fn textured(display: &mut Display) -> Result<Scene, String> {
    let mut scene = scene(Some(camera(4.0)), None);
    for index in 0..4u8 {
        let texels: Vec<u8> = (0..256u32 * 256)
            .flat_map(|n| [255 - (n >> 8) as u8 / 2, 200, 60 * index, 255])
            .collect();
        let mut quad = Quad::plain(WHITE, 31);
        quad.texture = Some(texture(usize::from(index), 256, &texels));
        let id = ModelId {
            rom: 1,
            index: u32::from(index),
        };
        display.insert_model(id, &model(&[quad])?);
        let place = Mat4::translation(f32::from(index) - 1.5, 0.0, 0.0);
        let transform = place * Mat4::uniform_scale(0.4);
        scene.instances.push(Instance::new(id, transform));
    }
    Ok(scene)
}

fn frame(display: &mut Display, scene: &Scene) -> bool {
    display.acquire(16.0);
    let stats = display.render(scene, Settings::default(), Overlays::default());
    stats.scene.is_some()
}

#[derive(Debug, Clone, Copy)]
enum Incident {
    Fault(Fault),
    Minimized,
}

fn after(incident: Option<(Incident, usize)>) -> Result<(Picture, u32, usize), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, SIZE)?;
    let scene = textured(&mut display)?;
    let mut undrawn = 0;
    for index in 0..FRAMES {
        let now = incident.filter(|(_, at)| *at == index);
        match now.map(|(incident, _)| incident) {
            Some(Incident::Fault(fault)) => screen.faults.borrow_mut().push_back(fault),
            Some(Incident::Minimized) => {
                display.resize(Window::Main, 0, 0);
                undrawn += (0..3).filter(|_| !frame(&mut display, &scene)).count();
                display.resize(Window::Main, SIZE.0, SIZE.1);
            }
            None => {}
        }
        undrawn += usize::from(!frame(&mut display, &scene));
    }
    let textures = display.report().ok_or("report")?.memory.textures;
    Ok((picture(&display, &screen)?, textures, undrawn))
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn an_image_that_is_not_shown_loses_no_texture() -> Result<(), String> {
    let (expected, textures, undrawn) = after(None)?;
    assert_eq!(undrawn, 0);
    let blues = [9, 25, 39, 55].map(|x| expected.at(x, 24)[2]);
    assert_eq!(blues, [0, 60, 120, 180]);
    for (incident, missed) in [
        (Incident::Fault(Fault::Skipped), 1),
        (Incident::Fault(Fault::Lost), 1),
        (Incident::Fault(Fault::Outdated), 0),
        (Incident::Minimized, 3),
    ] {
        for at in [0, 1, 2, 3, 8] {
            let (shown, kept, undrawn) = after(Some((incident, at)))?;
            assert_eq!(undrawn, missed, "{incident:?} at {at}");
            assert!(shown.pixels == expected.pixels, "{incident:?} at {at}");
            assert_eq!(kept, textures, "{incident:?} at {at}");
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn an_image_that_is_not_shown_starts_no_trial_again() -> Result<(), String> {
    for dual in [false, true] {
        let screens = [Rc::new(Screen::default()), Rc::new(Screen::default())];
        let mut display = display(&screens[0], (16, 12))?;
        let mut settings = Settings::default();
        if dual {
            display
                .attach(Window::Secondary, source(&screens[1]), (16, 12))
                .map_err(|err| err.to_string())?;
            settings = settings.with(SettingChange::Display(DisplayMode::DualWindow));
        }
        let mut scene = textured(&mut display)?;
        scene.cameras.bottom = scene.cameras.top;
        let shown = |display: &mut Display| {
            display.acquire(16.0);
            let stats = display.render(&scene, settings, Overlays::default());
            std::thread::yield_now();
            stats.scene.map_or(0, |scene| scene.triangles)
        };
        let all = if dual { 16 } else { 8 };
        assert_eq!(shown(&mut display), all);
        let mut frames = 0;
        while display.gpu_timing() != Some(TimingState::Idle) {
            shown(&mut display);
            frames += 1;
            assert!(frames < 5_000, "{:?}", display.gpu_ms());
        }
        let settled = (display.output(), display.gpu_samples());
        for skipped in &screens[..=usize::from(dual)] {
            skipped.faults.borrow_mut().push_back(Fault::Skipped);
            assert!(shown(&mut display) < all);
            for _ in 0..20 {
                assert_eq!(shown(&mut display), all);
                assert_eq!((display.output(), display.gpu_samples()), settled);
            }
        }
    }
    Ok(())
}
