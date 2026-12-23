use core::cell::Cell;
use std::rc::Rc;

use playdqmj1_engine::{Display, DisplayState, Session, Window, WindowState};
use playdqmj1_gfx::wgpu;

use crate::support::{CONFIG, Fault, Screen, atlas, display, draw, finish, source};

const FRAME_MS: f32 = 16.0;
const LONGEST_FRAMES: u32 = 2_500;

fn frame(display: &mut Display, session: &Session) {
    display.acquire(FRAME_MS);
    draw(display, session);
}

fn replaceable(screen: &Rc<Screen>) -> Result<Display, String> {
    let atlas = atlas();
    let opened = Display::create(source(screen).replaceable(), (64, 48), CONFIG, &atlas);
    finish(opened).map_err(|err| err.to_string())
}

fn lose_after_each_image(
    display: &mut Display,
    session: &Session,
    is_over: impl Fn(DisplayState) -> bool,
) -> f32 {
    let mut elapsed_ms = 0.0;
    for _ in 0..LONGEST_FRAMES {
        if is_over(display.state()) {
            return elapsed_ms;
        }
        display.acquire(FRAME_MS);
        if draw(display, session).overlay_triangles.is_some() {
            display.lose_device("the test");
        }
        elapsed_ms += FRAME_MS;
    }
    f32::INFINITY
}

fn wait_ready(display: &mut Display, session: &Session) {
    let mut frames = 0;
    while display.state() != DisplayState::Ready {
        frame(display, session);
        frames += 1;
        assert!(frames < 200);
    }
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_device_that_dies_after_each_image_is_abandoned() -> Result<(), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (64, 48))?;
    let session = Session::new(0);
    let elapsed_ms = lose_after_each_image(&mut display, &session, |state| {
        state == DisplayState::DeviceAbandoned
    });
    assert!((26_000.0..32_000.0).contains(&elapsed_ms), "{elapsed_ms}");
    assert_eq!(screen.openings.get(), 13);
    let last = display.take_events().pop();
    assert_eq!(last.as_deref(), Some("gpu device: lost, abandoned"));
    for _ in 0..100 {
        frame(&mut display, &session);
    }
    assert_eq!(screen.openings.get(), 13);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_replaceable_surface_asks_for_another_within_seconds_and_plays_on_it() -> Result<(), String> {
    let (first, second) = (Rc::new(Screen::default()), Rc::new(Screen::default()));
    let mut display = replaceable(&first)?;
    let session = Session::new(0);
    let elapsed_ms = lose_after_each_image(&mut display, &session, |state| {
        state == DisplayState::NeedsSurface
    });
    assert!((1_500.0..3_000.0).contains(&elapsed_ms), "{elapsed_ms}");
    assert_eq!(first.openings.get(), 7);
    for _ in 0..100 {
        frame(&mut display, &session);
    }
    assert_eq!(display.state(), DisplayState::NeedsSurface);
    display.replace_main(source(&second));
    assert_eq!(display.state(), DisplayState::DeviceRecovering);
    wait_ready(&mut display, &session);
    frame(&mut display, &session);
    assert_eq!((first.openings.get(), second.openings.get()), (7, 1));
    assert_eq!(display.size(Window::Main), Some((64, 48)));
    let events = display.take_events();
    for expected in [
        "gpu device: lost, waiting for another surface",
        "main window: surface replaced",
        "gpu device restored",
    ] {
        assert!(events.iter().any(|event| event == expected), "{events:?}");
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_surface_opens_on_its_own_backends_and_its_failures_end() -> Result<(), String> {
    let (first, second) = (Rc::new(Screen::default()), Rc::new(Screen::default()));
    let mut display = replaceable(&first)?;
    let session = Session::new(0);
    display.replace_main(source(&second).on_backends(wgpu::Backends::empty()));
    for _ in 0..LONGEST_FRAMES {
        frame(&mut display, &session);
    }
    assert_eq!(display.state(), DisplayState::DeviceAbandoned);
    assert_eq!((first.openings.get(), second.openings.get()), (1, 13));
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_main_window_without_a_surface_is_not_ready() -> Result<(), String> {
    for (is_replaceable, end) in [
        (true, DisplayState::NeedsSurface),
        (false, DisplayState::DeviceAbandoned),
    ] {
        let screen = Rc::new(Screen::default());
        let mut display = if is_replaceable {
            replaceable(&screen)?
        } else {
            display(&screen, (64, 48))?
        };
        let session = Session::new(0);
        screen.faults.borrow_mut().push_back(Fault::Lost);
        screen.refused_openings.set(u32::MAX);
        display.acquire(FRAME_MS);
        assert_eq!(display.state(), DisplayState::DeviceRecovering);
        for _ in 0..LONGEST_FRAMES {
            frame(&mut display, &session);
        }
        assert!(display.context().is_some());
        assert_eq!(display.window_state(Window::Main), WindowState::Abandoned);
        assert_eq!(display.state(), end);
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn five_seconds_count_the_whole_time_of_images_acquired_in_two_steps() -> Result<(), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (64, 48))?;
    let session = Session::new(0);
    for loss in 1..=20 {
        for _ in 0..310 {
            display.acquire(1.0);
            display.acquire(15.6);
            draw(&mut display, &session);
        }
        display.lose_device("the test");
        display.acquire(0.0);
        assert_ne!(display.state(), DisplayState::DeviceAbandoned, "{loss}");
        wait_ready(&mut display, &session);
    }
    assert_eq!(display.failure(), None);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_surface_lost_after_each_image_is_abandoned_with_its_cause() -> Result<(), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (64, 48))?;
    let session = Session::new(0);
    for _ in 0..LONGEST_FRAMES {
        display.acquire(FRAME_MS);
        if draw(&mut display, &session).overlay_triangles.is_some() {
            screen.faults.borrow_mut().push_back(Fault::Lost);
        }
    }
    assert_eq!(display.state(), DisplayState::DeviceAbandoned);
    assert_eq!(screen.openings.get(), 13);
    assert_eq!(display.failure(), Some("main window: surface lost"));
    let last = display.take_events().pop();
    assert_eq!(
        last.as_deref(),
        Some("main window: surface lost, abandoned")
    );
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_replaceable_surface_keeps_its_own_limit_after_steady_images() -> Result<(), String> {
    let screen = Rc::new(Screen::default());
    let mut display = replaceable(&screen)?;
    let session = Session::new(0);
    for _ in 0..400 {
        frame(&mut display, &session);
    }
    let elapsed_ms = lose_after_each_image(&mut display, &session, |state| {
        state == DisplayState::NeedsSurface
    });
    assert!((1_500.0..3_000.0).contains(&elapsed_ms), "{elapsed_ms}");
    assert_eq!(display.failure(), Some("gpu device: lost"));
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn another_surface_starts_with_all_its_attempts() -> Result<(), String> {
    let (first, second) = (Rc::new(Screen::default()), Rc::new(Screen::default()));
    let mut display = replaceable(&first)?;
    let session = Session::new(0);
    first.faults.borrow_mut().push_back(Fault::Lost);
    first.refused_openings.set(u32::MAX);
    for _ in 0..LONGEST_FRAMES {
        frame(&mut display, &session);
    }
    assert_eq!(display.state(), DisplayState::NeedsSurface);
    display.replace_main(source(&second));
    wait_ready(&mut display, &session);
    second.faults.borrow_mut().push_back(Fault::Lost);
    display.acquire(FRAME_MS);
    assert_eq!(display.state(), DisplayState::DeviceRecovering);
    wait_ready(&mut display, &session);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_context_restored_and_lost_again_and_again_is_abandoned() -> Result<(), String> {
    let (screen, restored) = (Rc::new(Screen::default()), Rc::new(Cell::new(false)));
    let watched = source(&screen).restored_by(Rc::clone(&restored));
    let opened = finish(Display::create(watched, (64, 48), CONFIG, &atlas()));
    let mut display = opened.map_err(|err| err.to_string())?;
    let session = Session::new(0);
    for _ in 0..12 {
        display.lose_device("context lost");
        display.acquire(0.0);
        restored.set(true);
        display.acquire(0.0);
        assert_eq!(display.state(), DisplayState::Ready);
        draw(&mut display, &session);
    }
    display.lose_device("context lost");
    display.acquire(0.0);
    assert_eq!(display.state(), DisplayState::DeviceAbandoned);
    Ok(())
}
