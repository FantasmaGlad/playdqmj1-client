use core::cell::Cell;
use std::rc::Rc;

use playdqmj1_engine::{FIFO_ONLY, PlatformReport, Session, SettingChange, VsyncMode, Window};
use playdqmj1_gfx::wgpu::{CompositeAlphaMode, PresentMode, TextureFormat};
use playdqmj1_gfx::{SurfaceFormat, select_format};

use crate::support::{Screen, display, draw};

#[test]
fn a_surface_format_is_never_encoded_without_a_plain_view() {
    let direct = |format| {
        Some(SurfaceFormat {
            storage: format,
            view: format,
        })
    };
    let encoded = [
        TextureFormat::Rgba16Float,
        TextureFormat::Rgba8UnormSrgb,
        TextureFormat::Rgb10a2Unorm,
    ];
    for (formats, can_view, expected) in [
        (
            &[TextureFormat::Bgra8UnormSrgb, TextureFormat::Rgba8Unorm][..],
            true,
            direct(TextureFormat::Rgba8Unorm),
        ),
        (
            &[TextureFormat::Rgba8Unorm, TextureFormat::Bgra8Unorm],
            true,
            direct(TextureFormat::Rgba8Unorm),
        ),
        (
            &encoded,
            true,
            Some(SurfaceFormat {
                storage: TextureFormat::Rgba8UnormSrgb,
                view: TextureFormat::Rgba8Unorm,
            }),
        ),
        (&encoded, false, direct(TextureFormat::Rgb10a2Unorm)),
        (&encoded[..2], false, None),
        (&[], true, None),
    ] {
        assert_eq!(select_format(formats, can_view), expected, "{formats:?}");
    }
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn the_effective_present_mode_and_a_missing_unlocked_mode_are_reported() -> Result<(), String> {
    let mut session = Session::new(0);
    session.apply(SettingChange::Vsync(VsyncMode::Unlocked));
    let locked = Rc::new(Screen::default());
    let mut only_fifo = display(&locked, (64, 48))?;
    draw(&mut only_fifo, &session);
    assert_eq!(only_fifo.present_mode(), Ok("fifo"));
    assert_eq!(only_fifo.unlocked_mode(), Err(FIFO_ONLY));
    let report = PlatformReport::new("native", "tick_frame").with_display(&only_fifo);
    assert_eq!(report.present_mode, Ok("fifo"));
    assert_eq!(report.unlocked_mode, Err(FIFO_ONLY));
    let free = Rc::new(Screen::default());
    free.present_modes.borrow_mut().push(PresentMode::Mailbox);
    let mut unlocked = display(&free, (64, 48))?;
    assert_eq!(unlocked.present_mode(), Ok("fifo"));
    draw(&mut unlocked, &session);
    assert_eq!(unlocked.present_mode(), Ok("mailbox"));
    assert_eq!(unlocked.unlocked_mode(), Ok("mailbox"));
    assert_eq!(free.alpha.get(), Some(CompositeAlphaMode::Opaque));
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_suboptimal_surface_is_configured_again_once_per_second_at_most() -> Result<(), String> {
    let screen = Rc::new(Screen::default());
    screen.suboptimal.set(true);
    let mut display = display(&screen, (64, 48))?;
    let session = Session::new(0);
    for _ in 0..500 {
        display.acquire(10.0);
        draw(&mut display, &session);
    }
    let configurations = screen.configurations.get();
    assert!((5..=6).contains(&configurations), "{configurations}");
    display.resize(Window::Main, 32, 24);
    assert_eq!(screen.configurations.get(), configurations + 1);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn the_presentation_is_measured_apart_from_the_drawing() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), (64, 48))?;
    let session = Session::new(0);
    display.acquire(16.0);
    assert_eq!(draw(&mut display, &session).overlay_triangles, Some(0));
    assert_eq!(display.present_wait_ms(), None);
    let clock = Cell::new(100.0);
    display.present_timed(|| clock.replace(clock.get() + 3.5));
    assert_eq!(display.present_wait_ms(), Some(3.5));
    display.acquire(16.0);
    assert!(display.has_frame());
    assert_eq!(display.present_wait_ms(), Some(3.5));
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_frame_is_acquired_once_before_the_input_and_measured_apart() -> Result<(), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (64, 48))?;
    let session = Session::new(0);
    assert_eq!(display.acquire_wait_ms(), None);
    let clock = Cell::new(100.0);
    display.acquire_timed(16.0, || clock.replace(clock.get() + 7.5));
    assert_eq!(display.acquire_wait_ms(), Some(7.5));
    assert!(display.has_frame());
    display.acquire(16.0);
    assert_eq!(screen.acquisitions.get(), 1);
    display.resize(Window::Main, 80, 60);
    assert!(!display.has_frame());
    display.acquire(16.0);
    assert_eq!(screen.acquisitions.get(), 2);
    assert_eq!(draw(&mut display, &session).overlay_triangles, Some(0));
    assert!(!display.has_frame());
    Ok(())
}
