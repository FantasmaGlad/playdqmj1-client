use std::rc::Rc;

use playdqmj1_engine::{
    Display, DisplayError, DisplayMode, DisplayState, Instance, Overlays, QualityPreset, Scene,
    SettingChange, Settings, Window, WindowState,
};
use playdqmj1_gfx::{Mat4, ModelId, wgpu};

use crate::models::{Quad, RED, camera, model, scene};
use crate::support::{Fault, Screen, display, picture, source};

const ID: ModelId = ModelId { rom: 1, index: 0 };
const OTHER_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

fn high() -> Settings {
    Settings::default().with(SettingChange::Quality(QualityPreset::High))
}

fn dual() -> Settings {
    high().with(SettingChange::Display(DisplayMode::DualWindow))
}

fn frame(display: &mut Display, settings: Settings) -> Result<Scene, String> {
    display.acquire(16.0);
    if display.state() == DisplayState::Ready && !display.has_model(ID) {
        display.insert_model(ID, &model(&[Quad::plain(RED, 31)])?);
    }
    let mut scene = scene(Some(camera(4.0)), Some(camera(4.0)));
    scene.instances.push(Instance::new(ID, Mat4::IDENTITY));
    display.render(&scene, settings, Overlays::default());
    Ok(scene)
}

fn two_windows() -> Result<(Display, [Rc<Screen>; 2]), String> {
    let screens = [Rc::new(Screen::default()), Rc::new(Screen::default())];
    let mut display = display(&screens[0], (64, 48))?;
    display
        .attach(Window::Secondary, source(&screens[1]), (32, 24))
        .map_err(|err| err.to_string())?;
    frame(&mut display, dual())?;
    Ok((display, screens))
}

fn states(display: &Display) -> [WindowState; 2] {
    Window::ALL.map(|window| display.window_state(window))
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_main_window_that_returns_in_another_format_is_drawn_in_it() -> Result<(), String> {
    let (mut display, screens) = two_windows()?;
    for screen in &screens {
        screen.format.set(Some(OTHER_FORMAT));
    }
    screens[0].faults.borrow_mut().push_back(Fault::Lost);
    for _ in 0..3 {
        frame(&mut display, dual())?;
    }
    assert_eq!(states(&display), [WindowState::Ready; 2]);
    assert_eq!(screens.each_ref().map(|s| s.openings.get()), [2, 2]);
    assert_eq!(picture(&display, &screens[0])?.at(32, 24), [0, 0, 255]);
    let events = display.take_events();
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[1], "main window: picture format is now Bgra8Unorm");
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_second_window_in_another_format_is_refused() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), (64, 48))?;
    let other = Rc::new(Screen::default());
    other.format.set(Some(OTHER_FORMAT));
    let refused = display.attach(Window::Secondary, source(&other), (32, 24));
    assert!(matches!(refused, Err(DisplayError::Unsupported(_))));
    assert_eq!(
        states(&display),
        [WindowState::Ready, WindowState::Detached]
    );
    Ok(())
}
