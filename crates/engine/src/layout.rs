use crate::format::PictureFormat;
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
    pub format: PictureFormat,
}

pub fn screen_layout(
    (mode, format): (DisplayMode, PictureFormat),
    window: Window,
    (width, height): (u32, u32),
) -> ScreenLayout {
    match (mode, window) {
        (DisplayMode::Adaptive | DisplayMode::DualWindow, Window::Main) => ScreenLayout {
            top: ViewportRect::at(0, 0, width, height),
            bottom: None,
            format,
        },
        (DisplayMode::DualWindow, Window::Secondary) => ScreenLayout {
            top: None,
            bottom: ViewportRect::at(0, 0, width, height),
            format,
        },
        (DisplayMode::ClassicDs, Window::Main) => stacked(format, width, height),
        (DisplayMode::SplitScreen, Window::Main) => {
            let half = width / 2;
            ScreenLayout {
                top: ViewportRect::at(0, 0, half, height),
                bottom: ViewportRect::at(half, 0, width - half, height),
                format,
            }
        }
        (_, Window::Secondary) => ScreenLayout::default(),
    }
}

#[derive(Debug, Clone, Copy)]
struct Scale {
    times: u32,
    over: u32,
}

impl Scale {
    fn fitting((wide, tall): (u32, u32), (width, height): (u32, u32)) -> Self {
        let whole = (width / wide).min(height / tall);
        if whole > 0 {
            Self {
                times: whole,
                over: 1,
            }
        } else if width * tall <= height * wide {
            Self {
                times: width,
                over: wide,
            }
        } else {
            Self {
                times: height,
                over: tall,
            }
        }
    }

    fn of(self, (width, height): (u32, u32)) -> (u32, u32) {
        let scaled = |length: u32| (length * self.times / self.over).max(1);
        (scaled(width), scaled(height))
    }
}

fn stacked(format: PictureFormat, width: u32, height: u32) -> ScreenLayout {
    if width == 0 || height < 2 {
        return ScreenLayout::default();
    }
    let canvas = format.ds_canvas((width, height / 2));
    let both = (canvas.0.max(DS_SCREEN_WIDTH), canvas.1 + DS_SCREEN_HEIGHT);
    let scale = Scale::fitting(both, (width, height));
    let top = scale.of(canvas);
    let bottom = scale.of((DS_SCREEN_WIDTH, DS_SCREEN_HEIGHT));
    let y = (height - top.1 - bottom.1) / 2;
    ScreenLayout {
        top: ViewportRect::at((width - top.0) / 2, y, top.0, top.1),
        bottom: ViewportRect::at((width - bottom.0) / 2, y + top.1, bottom.0, bottom.1),
        format,
    }
}

pub fn centered(area: ViewportRect, (width, height): (u32, u32)) -> ViewportRect {
    ViewportRect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

pub fn canvas_rect(area: ViewportRect, canvas: (u32, u32)) -> ViewportRect {
    let size = (area.width, area.height);
    centered(area, Scale::fitting(canvas, size).of(canvas))
}
