use crate::settings::DisplayMode;

pub const DS_SCREEN_WIDTH: u32 = 256;
pub const DS_SCREEN_HEIGHT: u32 = 192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewportRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl ViewportRect {
    pub const fn full(width: u32, height: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            width,
            height,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Main,
    Secondary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenLayout {
    pub top: Option<ViewportRect>,
    pub bottom: Option<ViewportRect>,
}

pub fn screen_layout(mode: DisplayMode, window: Window, width: u32, height: u32) -> ScreenLayout {
    let (w, h) = (width.max(1), height.max(1));
    match (mode, window) {
        (DisplayMode::Adaptive | DisplayMode::DualWindow, Window::Main) => ScreenLayout {
            top: Some(ViewportRect::full(w, h)),
            bottom: None,
        },
        (DisplayMode::DualWindow, Window::Secondary) => ScreenLayout {
            top: None,
            bottom: Some(ViewportRect::full(w, h)),
        },
        (DisplayMode::ClassicDs, Window::Main) => classic(w, h),
        (DisplayMode::SplitScreen, Window::Main) => {
            let half = (w / 2).max(1);
            ScreenLayout {
                top: Some(ViewportRect {
                    x: 0,
                    y: 0,
                    width: half,
                    height: h,
                }),
                bottom: Some(ViewportRect {
                    x: half,
                    y: 0,
                    width: (w - half).max(1),
                    height: h,
                }),
            }
        }
        (_, Window::Secondary) => ScreenLayout {
            top: None,
            bottom: None,
        },
    }
}

fn classic(w: u32, h: u32) -> ScreenLayout {
    let scale = (w / DS_SCREEN_WIDTH).min(h / (DS_SCREEN_HEIGHT * 2)).max(1);
    let screen_w = (DS_SCREEN_WIDTH * scale).min(w);
    let screen_h = (DS_SCREEN_HEIGHT * scale).min((h / 2).max(1));
    let x = (w - screen_w) / 2;
    let y = h.saturating_sub(screen_h * 2) / 2;
    ScreenLayout {
        top: Some(ViewportRect {
            x,
            y,
            width: screen_w,
            height: screen_h,
        }),
        bottom: Some(ViewportRect {
            x,
            y: y + screen_h,
            width: screen_w,
            height: screen_h,
        }),
    }
}
