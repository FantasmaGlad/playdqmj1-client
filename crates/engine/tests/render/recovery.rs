use core::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use playdqmj1_engine::{
    Display, DisplayConfig, DisplayMode, DisplayState, Instance, Overlays, Recovery, Session,
    SettingChange, Settings, Window, WindowState,
};

use playdqmj1_gfx::wgpu::rwh::{DisplayHandle, HandleError, HasDisplayHandle};
use playdqmj1_gfx::{AdapterChoice, Mat4, ModelId, wgpu};

use crate::models::{Quad, RED, camera, model, scene};
use crate::support::{Fault, Screen, atlas, display, draw, finish, picture, source};

const FRAME_MS: f32 = 16.0;

fn dual_window() -> Result<(Display, Session, [Rc<Screen>; 2]), String> {
    let screens = [Rc::new(Screen::default()), Rc::new(Screen::default())];
    let mut display = display(&screens[0], (64, 48))?;
    display
        .attach(Window::Secondary, source(&screens[1]), (32, 24))
        .map_err(|err| err.to_string())?;
    let mut session = Session::new(0);
    session.apply(SettingChange::Display(DisplayMode::DualWindow));
    Ok((display, session, screens))
}

fn frame(display: &mut Display, session: &Session) -> [WindowState; 2] {
    display.acquire(FRAME_MS);
    let states = Window::ALL.map(|window| display.window_state(window));
    draw(display, session);
    states
}

fn steady_images(display: &mut Display, session: &Session) {
    for _ in 0..60 {
        display.acquire(100.0);
        draw(display, session);
    }
}

fn destroy_device(display: &Display) -> Result<(), String> {
    let device = &display.context().ok_or("device")?.device;
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|err| err.to_string())?;
    device.destroy();
    Ok(())
}

#[test]
fn recovery_waits_longer_after_each_failure_and_ends() {
    let mut recovery = Recovery::default();
    let mut delays = Vec::new();
    loop {
        recovery.fail();
        if recovery.is_exhausted() {
            break;
        }
        let mut waited = 0u32;
        while !recovery.due(10.0) {
            waited += 10;
        }
        delays.push(waited);
    }
    assert_eq!(delays[0], 0);
    assert!(delays.is_sorted(), "{delays:?}");
    assert_eq!(delays.len(), 12);
    assert!(delays[11] <= 5_000 && delays[11] > 4_900, "{delays:?}");
    assert!(!recovery.due(f32::MAX));
    recovery.reset();
    assert!(recovery.due(0.0));
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn both_windows_lost_in_one_frame_come_back() -> Result<(), String> {
    let (mut display, session, screens) = dual_window()?;
    assert_eq!(frame(&mut display, &session), [WindowState::Ready; 2]);
    for screen in &screens {
        screen.faults.borrow_mut().push_back(Fault::Lost);
    }
    assert_eq!(frame(&mut display, &session), [WindowState::Recovering; 2]);
    assert_eq!(frame(&mut display, &session), [WindowState::Ready; 2]);
    for screen in &screens {
        assert_eq!(screen.openings.get(), 2);
    }
    let events = display.take_events();
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(events[0].starts_with("main window: surface lost"));
    assert!(events[1].starts_with("secondary window: surface lost"));
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_window_that_cannot_reopen_is_retried_and_does_not_stop_the_other() -> Result<(), String> {
    let (mut display, session, screens) = dual_window()?;
    screens[0].faults.borrow_mut().push_back(Fault::Lost);
    screens[0].refused_openings.set(3);
    let mut frames = 0;
    loop {
        let [main, secondary] = frame(&mut display, &session);
        assert_eq!(secondary, WindowState::Ready);
        frames += 1;
        if frames > 1 && main == WindowState::Ready {
            break;
        }
        assert!(frames < 100);
    }
    assert_eq!(screens[0].openings.get(), 5);
    assert!((22..=30).contains(&frames), "{frames}");
    Ok(())
}

#[derive(Debug, Clone, Default)]
struct WatchedDisplay(Arc<AtomicU32>);

impl HasDisplayHandle for WatchedDisplay {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(DisplayHandle::windows())
    }
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn every_device_is_opened_on_the_display_of_the_window() -> Result<(), String> {
    let watched = WatchedDisplay::default();
    let asked = || watched.0.swap(0, Ordering::Relaxed);
    let source = source(&Rc::new(Screen::default())).on_display(watched.clone());
    let config = DisplayConfig {
        adapter: AdapterChoice::Software,
        unlocked: false,
    };
    let opened = finish(Display::create(source, (64, 48), config, &atlas()));
    let mut display = opened.map_err(|err| err.to_string())?;
    assert!(asked() > 0);
    let session = Session::new(0);
    frame(&mut display, &session);
    assert_eq!(asked(), 0);
    display.lose_device("the test");
    for _ in 0..1_000 {
        frame(&mut display, &session);
        if display.state() == DisplayState::Ready {
            break;
        }
    }
    assert_eq!(display.state(), DisplayState::Ready);
    assert!(asked() > 0);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn an_unusable_window_is_abandoned_until_it_is_resized() -> Result<(), String> {
    let (mut display, session, screens) = dual_window()?;
    screens[0].faults.borrow_mut().push_back(Fault::Invalid);
    screens[0].refused_openings.set(u32::MAX);
    while display.window_state(Window::Main) != WindowState::Abandoned {
        display.acquire(5_000.0);
        draw(&mut display, &session);
        assert!(screens[0].openings.get() < 100);
    }
    let openings = screens[0].openings.get();
    display.acquire(60_000.0);
    assert_eq!(screens[0].openings.get(), openings);
    screens[0].refused_openings.set(0);
    display.resize(Window::Main, 80, 60);
    assert_eq!(frame(&mut display, &session)[0], WindowState::Ready);
    assert_eq!(display.size(Window::Main), Some((80, 60)));
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn an_outdated_surface_is_configured_again_in_the_same_frame() -> Result<(), String> {
    let (mut display, session, screens) = dual_window()?;
    screens[0].faults.borrow_mut().push_back(Fault::Outdated);
    assert_eq!(frame(&mut display, &session), [WindowState::Ready; 2]);
    let report = display.report().ok_or("report")?;
    assert_eq!(report.counters.reconfigured, 1);
    assert_eq!(display.take_events(), Vec::<String>::new());
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_window_without_area_is_not_drawn() -> Result<(), String> {
    let (mut display, session, _screens) = dual_window()?;
    display.acquire(FRAME_MS);
    assert!(display.has_frame());
    display.resize(Window::Main, 0, 0);
    display.resize(Window::Secondary, 0, 24);
    assert!(!display.has_frame());
    display.acquire(FRAME_MS);
    let stats = draw(&mut display, &session);
    assert_eq!(stats.overlay_triangles, None);
    display.resize(Window::Main, 1, 1);
    display.acquire(FRAME_MS);
    let stats = draw(&mut display, &session);
    assert_eq!(stats.overlay_triangles, Some(0));
    assert_eq!(display.take_events(), Vec::<String>::new());
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_lost_device_is_replaced_with_every_surface_and_reported() -> Result<(), String> {
    let (mut display, session, screens) = dual_window()?;
    frame(&mut display, &session);
    screens[0].refused_openings.set(2);
    destroy_device(&display)?;
    display.acquire(FRAME_MS);
    assert_eq!(display.state(), DisplayState::DeviceRecovering);
    assert_eq!(display.report(), None);
    assert_eq!(draw(&mut display, &session).overlay_triangles, None);
    let mut frames = 0;
    while display.state() != DisplayState::Ready {
        frame(&mut display, &session);
        frames += 1;
        assert!(frames < 100);
    }
    assert_eq!(frame(&mut display, &session), [WindowState::Ready; 2]);
    assert!(display.adapter().is_some());
    let events = display.take_events();
    assert!(
        events
            .iter()
            .any(|event| event.starts_with("gpu device lost: ")),
        "{events:?}"
    );
    assert!(events.iter().any(|event| event == "gpu device restored"));
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_loss_the_platform_announces_is_reported_once_and_repaired() -> Result<(), String> {
    let (mut display, session, screens) = dual_window()?;
    screens[0].refused_openings.set(2);
    for _ in 0..3 {
        display.lose_device("context lost");
    }
    display.acquire(FRAME_MS);
    assert_eq!(display.state(), DisplayState::DeviceRecovering);
    display.lose_device("context lost");
    let mut frames = 0;
    while display.state() != DisplayState::Ready {
        frame(&mut display, &session);
        frames += 1;
        assert!(frames < 100);
    }
    assert_eq!(frame(&mut display, &session), [WindowState::Ready; 2]);
    let events = display.take_events();
    let announced = events
        .iter()
        .filter(|event| *event == "gpu device lost: context lost");
    assert_eq!(announced.count(), 1, "{events:?}");
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_device_lost_at_any_step_of_a_loading_frame_returns_with_the_model() -> Result<(), String> {
    const ID: ModelId = ModelId { rom: 1, index: 0 };
    let loaded = model(&[Quad::plain(RED, 31)])?;
    let mut scene = scene(Some(camera(4.0)), None);
    scene.instances.push(Instance::new(ID, Mat4::IDENTITY));
    for lost_step in 0..3 {
        let screen = Rc::new(Screen::default());
        let mut display = display(&screen, (64, 48))?;
        let mut frames = 0;
        let mut triangles = None;
        while frames == 0 || display.state() != DisplayState::Ready || triangles.is_none() {
            let lose = |step: usize, display: &Display| {
                let now = frames == 0 && step == lost_step;
                if now { destroy_device(display) } else { Ok(()) }
            };
            display.acquire(FRAME_MS);
            lose(0, &display)?;
            if !display.has_model(ID) {
                display.insert_model(ID, &loaded);
            }
            lose(1, &display)?;
            let stats = display.render(&scene, Settings::default(), Overlays::default());
            lose(2, &display)?;
            display.present();
            triangles = stats
                .scene
                .filter(|_| frames > 0)
                .map(|scene| scene.triangles);
            frames += 1;
            assert!(frames < 100, "{lost_step}");
        }
        assert_eq!(triangles, Some(2), "{lost_step}");
        assert_eq!(picture(&display, &screen)?.at(32, 24), [255, 0, 0]);
        let events = display.take_events();
        assert!(events.iter().any(|event| event == "gpu device restored"));
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_device_that_never_returns_is_abandoned_until_a_window_is_resized() -> Result<(), String> {
    let (mut display, session, screens) = dual_window()?;
    screens[0].refused_openings.set(u32::MAX);
    destroy_device(&display)?;
    while display.state() != DisplayState::DeviceAbandoned {
        display.acquire(5_000.0);
        assert!(screens[0].openings.get() < 100);
    }
    let openings = screens[0].openings.get();
    display.acquire(60_000.0);
    assert_eq!(screens[0].openings.get(), openings);
    screens[0].refused_openings.set(0);
    display.resize(Window::Main, 64, 48);
    assert_eq!(frame(&mut display, &session), [WindowState::Ready; 2]);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_context_the_platform_restores_ends_the_wait_of_the_recovery() -> Result<(), String> {
    let config = DisplayConfig {
        adapter: AdapterChoice::Software,
        unlocked: false,
    };
    for (wait_ms, failed) in [
        (5_000.0, DisplayState::DeviceAbandoned),
        (400.0, DisplayState::DeviceRecovering),
    ] {
        let (screen, restored) = (Rc::new(Screen::default()), Rc::new(Cell::new(false)));
        let source = source(&screen).restored_by(Rc::clone(&restored));
        let opened = finish(Display::create(source, (64, 48), config, &atlas()));
        let mut display = opened.map_err(|err| err.to_string())?;
        screen.refused_openings.set(u32::MAX);
        display.lose_device("context lost");
        for _ in 0..20 {
            display.acquire(wait_ms);
        }
        assert_eq!(display.state(), failed);
        let openings = screen.openings.get();
        for _ in 0..3 {
            display.acquire(0.0);
        }
        assert_eq!(screen.openings.get(), openings);
        screen.refused_openings.set(0);
        restored.set(true);
        display.acquire(0.0);
        assert_eq!(screen.openings.get(), openings + 1);
        let mut frames = 0;
        while display.state() != DisplayState::Ready {
            display.acquire(0.0);
            frames += 1;
            assert!(frames < 100);
        }
        assert!(!restored.get());
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_loss_after_steady_images_never_counts_with_the_previous_ones() -> Result<(), String> {
    const LOSSES: u32 = 20;
    let (mut display, session, screens) = dual_window()?;
    for loss in 1..=LOSSES {
        steady_images(&mut display, &session);
        for screen in &screens {
            screen.faults.borrow_mut().push_back(Fault::Lost);
        }
        assert_eq!(frame(&mut display, &session), [WindowState::Recovering; 2]);
        assert_eq!(frame(&mut display, &session), [WindowState::Ready; 2]);
        for screen in &screens {
            assert_eq!(screen.openings.get(), loss + 1);
        }
    }
    for loss in 1..=LOSSES {
        steady_images(&mut display, &session);
        display.lose_device("the test");
        display.acquire(0.0);
        let mut frames = 0;
        while display.state() != DisplayState::Ready {
            assert_eq!(display.state(), DisplayState::DeviceRecovering, "{loss}");
            display.acquire(0.0);
            frames += 1;
            assert!(frames < 100, "{loss}");
        }
        frame(&mut display, &session);
    }
    Ok(())
}
