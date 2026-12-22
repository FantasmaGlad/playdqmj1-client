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

    #[must_use]
    pub const fn scaled(self, factor: u32) -> Self {
        Self {
            x: self.x * factor,
            y: self.y * factor,
            width: self.width * factor,
            height: self.height * factor,
        }
    }

    const fn at(x: u32, y: u32, width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        Some(Self {
            x,
            y,
            width,
            height,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Main,
    Secondary,
}

impl Window {
    pub const ALL: [Self; 2] = [Self::Main, Self::Secondary];

    pub const fn index(self) -> usize {
        match self {
            Self::Main => 0,
            Self::Secondary => 1,
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Secondary => "secondary",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScreenLayout {
    pub top: Option<ViewportRect>,
    pub bottom: Option<ViewportRect>,
}

pub fn screen_layout(mode: DisplayMode, window: Window, width: u32, height: u32) -> ScreenLayout {
    match (mode, window) {
        (DisplayMode::Adaptive | DisplayMode::DualWindow, Window::Main) => ScreenLayout {
            top: ViewportRect::at(0, 0, width, height),
            bottom: None,
        },
        (DisplayMode::DualWindow, Window::Secondary) => ScreenLayout {
            top: None,
            bottom: ViewportRect::at(0, 0, width, height),
        },
        (DisplayMode::ClassicDs, Window::Main) => stacked(width, height),
        (DisplayMode::SplitScreen, Window::Main) => {
            let half = width / 2;
            ScreenLayout {
                top: ViewportRect::at(0, 0, half, height),
                bottom: ViewportRect::at(half, 0, width - half, height),
            }
        }
        (_, Window::Secondary) => ScreenLayout::default(),
    }
}

fn stacked(width: u32, height: u32) -> ScreenLayout {
    let (screen_width, screen_height) = ds_fit(width, height / 2);
    let x = (width - screen_width) / 2;
    let y = (height - screen_height * 2) / 2;
    ScreenLayout {
        top: ViewportRect::at(x, y, screen_width, screen_height),
        bottom: ViewportRect::at(x, y + screen_height, screen_width, screen_height),
    }
}

pub fn ds_rect(area: ViewportRect) -> ViewportRect {
    let (width, height) = ds_fit(area.width, area.height);
    ViewportRect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

fn ds_fit(width: u32, height: u32) -> (u32, u32) {
    let scale = (width / DS_SCREEN_WIDTH).min(height / DS_SCREEN_HEIGHT);
    if scale > 0 {
        return (DS_SCREEN_WIDTH * scale, DS_SCREEN_HEIGHT * scale);
    }
    if width == 0 || height == 0 {
        return (0, 0);
    }
    let fitted_height = (width * DS_SCREEN_HEIGHT / DS_SCREEN_WIDTH).max(1);
    if fitted_height <= height {
        (width, fitted_height)
    } else {
        ((height * DS_SCREEN_WIDTH / DS_SCREEN_HEIGHT).max(1), height)
    }
}
