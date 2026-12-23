use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowAttributes};

use crate::preferences::{MIN_WINDOW, Preferences};

pub const APPLICATION_ID: &str = "wiki.dqmj1.PlayDQMJ1";
const TITLE: &str = "PlayDQMJ1";
const SECONDARY_TITLE: &str = "PlayDQMJ1 bottom screen";
const SECONDARY_SIZE: LogicalSize<u32> = LogicalSize::new(512, 384);
const DEFAULT_SIZE: (u32, u32) = (1280, 720);
const GRIP: (i32, i32) = (64, 16);

type Area = (PhysicalPosition<i32>, PhysicalSize<u32>);

pub fn main_attributes(
    event_loop: &ActiveEventLoop,
    saved: &Preferences,
    fullscreen: bool,
) -> WindowAttributes {
    let (width, height) = saved.size.unwrap_or(DEFAULT_SIZE);
    let attributes = activated(event_loop, identified(Window::default_attributes()))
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

pub fn secondary_attributes() -> WindowAttributes {
    identified(Window::default_attributes())
        .with_title(SECONDARY_TITLE)
        .with_inner_size(SECONDARY_SIZE)
}

#[cfg(target_os = "linux")]
fn identified(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::wayland::WindowAttributesExtWayland;

    attributes.with_name(APPLICATION_ID, "playdqmj1")
}

#[cfg(not(target_os = "linux"))]
const fn identified(attributes: WindowAttributes) -> WindowAttributes {
    attributes
}

#[cfg(target_os = "linux")]
fn activated(event_loop: &ActiveEventLoop, attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::startup_notify::{
        EventLoopExtStartupNotify, WindowAttributesExtStartupNotify,
    };

    match event_loop.read_token_from_env() {
        Some(token) => attributes.with_activation_token(token),
        None => attributes,
    }
}

#[cfg(not(target_os = "linux"))]
const fn activated(_: &ActiveEventLoop, attributes: WindowAttributes) -> WindowAttributes {
    attributes
}

#[cfg(target_os = "linux")]
pub fn is_wayland(event_loop: &ActiveEventLoop) -> bool {
    winit::platform::wayland::ActiveEventLoopExtWayland::is_wayland(event_loop)
}

#[cfg(not(target_os = "linux"))]
pub const fn is_wayland(_: &ActiveEventLoop) -> bool {
    false
}

pub const fn takes_drops(is_wayland: bool) -> bool {
    !is_wayland
}

pub fn is_fullscreen_key(key: PhysicalKey, modifiers: ModifiersState) -> bool {
    match key {
        PhysicalKey::Code(KeyCode::F11) => modifiers.is_empty(),
        PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter) => {
            modifiers == ModifiersState::ALT
        }
        _ => false,
    }
}

pub fn toggle_fullscreen(window: &Window) -> bool {
    let fullscreen = window.fullscreen().is_none();
    window.set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
    fullscreen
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
    let size = window.inner_size().to_logical(window.scale_factor());
    let shown = Shown {
        fullscreen: window.fullscreen().is_some(),
        minimized: window.is_minimized() == Some(true),
        maximized: window.is_maximized(),
        size: (size.width, size.height),
        position: window.outer_position().ok().map(|p| (p.x, p.y)),
    };
    shown.remember(saved);
}

#[derive(Debug, Clone, Copy)]
struct Shown {
    fullscreen: bool,
    minimized: bool,
    maximized: bool,
    size: (u32, u32),
    position: Option<(i32, i32)>,
}

impl Shown {
    const fn remember(self, saved: &mut Preferences) {
        if self.fullscreen || self.minimized {
            return;
        }
        saved.maximized = self.maximized;
        if self.maximized {
            return;
        }
        if self.size.0 >= MIN_WINDOW.0 && self.size.1 >= MIN_WINDOW.1 {
            saved.size = Some(self.size);
        }
        saved.position = self.position;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESKTOP_ENTRY: &str =
        include_str!("../../../packaging/linux/wiki.dqmj1.PlayDQMJ1.desktop");
    const METAINFO: &str =
        include_str!("../../../packaging/linux/wiki.dqmj1.PlayDQMJ1.metainfo.xml");
    const INFO_PLIST: &str = include_str!("../../../packaging/macos/Info.plist");

    #[test]
    fn the_packaging_files_name_this_application_and_take_its_version_from_the_build() {
        for (file, expected) in [
            (DESKTOP_ENTRY, format!("StartupWMClass={APPLICATION_ID}")),
            (METAINFO, format!("<id>{APPLICATION_ID}</id>")),
            (METAINFO, format!(">{APPLICATION_ID}.desktop</launchable>")),
            (INFO_PLIST, format!("<string>{APPLICATION_ID}</string>")),
        ] {
            assert!(file.contains(&expected), "{expected}");
        }
        assert_eq!(INFO_PLIST.matches("<string>@VERSION@</string>").count(), 2);
    }

    #[test]
    fn a_dropped_file_reaches_every_window_but_a_wayland_one() {
        assert_eq!([true, false].map(takes_drops), [false, true]);
    }

    #[test]
    fn f11_and_alt_enter_switch_full_screen_and_nothing_else_does() {
        let (none, alt) = (ModifiersState::empty(), ModifiersState::ALT);
        for (key, modifiers, expected) in [
            (KeyCode::F11, none, true),
            (KeyCode::Enter, alt, true),
            (KeyCode::NumpadEnter, alt, true),
            (KeyCode::F11, alt, false),
            (KeyCode::Enter, none, false),
            (KeyCode::Enter, alt | ModifiersState::CONTROL, false),
            (KeyCode::F3, none, false),
        ] {
            let switches = is_fullscreen_key(PhysicalKey::Code(key), modifiers);
            assert_eq!(switches, expected, "{key:?} {modifiers:?}");
        }
    }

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

    #[test]
    fn only_a_plain_window_gives_its_size_and_its_place() {
        let plain = Shown {
            fullscreen: false,
            minimized: false,
            maximized: false,
            size: (800, 600),
            position: Some((-8, 40)),
        };
        let small = Shown {
            size: (100, 600),
            ..plain
        };
        let maximized = Shown {
            maximized: true,
            ..plain
        };
        let fullscreen = Shown {
            fullscreen: true,
            ..maximized
        };
        let minimized = Shown {
            minimized: true,
            ..maximized
        };
        let place = Some((-8, 40));
        for (shown, size, position, is_maximized) in [
            (plain, Some((800, 600)), place, false),
            (small, None, place, false),
            (maximized, None, None, true),
            (fullscreen, None, None, false),
            (minimized, None, None, false),
        ] {
            let mut saved = Preferences::default();
            shown.remember(&mut saved);
            let found = (saved.size, saved.position, saved.maximized);
            assert_eq!(found, (size, position, is_maximized), "{shown:?}");
        }
    }
}
