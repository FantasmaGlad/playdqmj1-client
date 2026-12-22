use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Fullscreen, Window, WindowAttributes};

use crate::preferences::{MIN_WINDOW, Preferences};

const TITLE: &str = "PlayDQMJ1";
const DEFAULT_SIZE: (u32, u32) = (1280, 720);
const GRIP: (i32, i32) = (64, 16);

type Area = (PhysicalPosition<i32>, PhysicalSize<u32>);

pub fn main_attributes(
    event_loop: &ActiveEventLoop,
    saved: &Preferences,
    fullscreen: bool,
) -> WindowAttributes {
    let (width, height) = saved.size.unwrap_or(DEFAULT_SIZE);
    let attributes = Window::default_attributes()
        .with_title(TITLE)
        .with_inner_size(LogicalSize::new(width, height))
        .with_min_inner_size(LogicalSize::new(MIN_WINDOW.0, MIN_WINDOW.1))
        .with_maximized(saved.maximized)
        .with_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
    let screens = event_loop
        .available_monitors()
        .map(|monitor| (monitor.position(), monitor.size()));
    match saved.position {
        Some((x, y)) if is_reachable((x, y), screens) => {
            attributes.with_position(PhysicalPosition::new(x, y))
        }
        _ => attributes,
    }
}

fn is_reachable((x, y): (i32, i32), mut screens: impl Iterator<Item = Area>) -> bool {
    let (x, y) = (
        i64::from(x) + i64::from(GRIP.0),
        i64::from(y) + i64::from(GRIP.1),
    );
    screens.any(|(origin, size)| {
        let (left, top) = (i64::from(origin.x), i64::from(origin.y));
        (left..left + i64::from(size.width)).contains(&x)
            && (top..top + i64::from(size.height)).contains(&y)
    })
}

pub fn remember_geometry(window: &Window, saved: &mut Preferences) {
    if window.fullscreen().is_some() || window.is_minimized() == Some(true) {
        return;
    }
    saved.maximized = window.is_maximized();
    if saved.maximized {
        return;
    }
    let size = window.inner_size().to_logical::<u32>(window.scale_factor());
    if size.width >= MIN_WINDOW.0 && size.height >= MIN_WINDOW.1 {
        saved.size = Some((size.width, size.height));
    }
    saved.position = window.outer_position().ok().map(|p| (p.x, p.y));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_comes_back_only_where_its_title_bar_can_be_grabbed() {
        let screens = || {
            [(0, 0, 1920, 1080), (-1280, 100, 1280, 720)]
                .into_iter()
                .map(|(x, y, width, height)| {
                    (
                        PhysicalPosition::new(x, y),
                        PhysicalSize::new(width, height),
                    )
                })
        };
        for position in [(0, 0), (-8, 0), (1800, 1000), (-1280, 100)] {
            assert!(is_reachable(position, screens()), "{position:?}");
        }
        for position in [(1920, 0), (0, 1080), (-1280, 0), (i32::MAX, i32::MIN)] {
            assert!(!is_reachable(position, screens()), "{position:?}");
        }
        assert!(!is_reachable((0, 0), core::iter::empty()));
    }
}
