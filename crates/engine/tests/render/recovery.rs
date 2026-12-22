use std::rc::Rc;

use playdqmj1_engine::{
    Display, DisplayMode, Recovery, Session, SettingChange, Window, WindowState,
};

use crate::support::{Fault, Screen, display, source};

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
    display.render(session, &[]);
    states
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

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn an_unusable_window_is_abandoned_until_it_is_resized() -> Result<(), String> {
    let (mut display, session, screens) = dual_window()?;
    screens[0].faults.borrow_mut().push_back(Fault::Invalid);
    screens[0].refused_openings.set(u32::MAX);
    while display.window_state(Window::Main) != WindowState::Abandoned {
        display.acquire(5_000.0);
        display.render(&session, &[]);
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
    assert_eq!(display.report().counters.reconfigured, 1);
    assert_eq!(display.take_events(), Vec::<String>::new());
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_window_without_area_is_not_drawn() -> Result<(), String> {
    let (mut display, session, _screens) = dual_window()?;
    display.resize(Window::Main, 0, 0);
    display.resize(Window::Secondary, 0, 24);
    display.acquire(FRAME_MS);
    let stats = display.render(&session, &[]);
    assert_eq!(stats.overlay_triangles, None);
    display.resize(Window::Main, 1, 1);
    display.acquire(FRAME_MS);
    let stats = display.render(&session, &[]);
    assert_eq!(stats.overlay_triangles, Some(0));
    assert_eq!(display.take_events(), Vec::<String>::new());
    Ok(())
}
