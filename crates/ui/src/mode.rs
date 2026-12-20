#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMode {
    Adaptive,
    ClassicDs,
    SplitScreen,
}

impl DisplayMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Adaptive => "Adaptive",
            Self::ClassicDs => "Classic DS 256x192",
            Self::SplitScreen => "Split Screen",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "adaptive" | "modern" => Some(Self::Adaptive),
            "classic" | "ds" | "classic_ds" => Some(Self::ClassicDs),
            "split" | "split_screen" => Some(Self::SplitScreen),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewportRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenLayout {
    pub primary: ViewportRect,
    pub secondary: Option<ViewportRect>,
}

pub fn compute_layout(mode: DisplayMode, surface_w: u32, surface_h: u32) -> ScreenLayout {
    let w = surface_w.max(1);
    let h = surface_h.max(1);
    match mode {
        DisplayMode::Adaptive => ScreenLayout {
            primary: ViewportRect {
                x: 0,
                y: 0,
                width: w,
                height: h,
            },
            secondary: None,
        },
        DisplayMode::ClassicDs => {
            let scale = (w / 256).min(h / 384).max(1);
            let ds_w = (256 * scale).min(w);
            let ds_h = (192 * scale).min(h / 2).max(1);
            let x = (w.saturating_sub(ds_w)) / 2;
            let total_h = ds_h * 2;
            let y = (h.saturating_sub(total_h)) / 2;
            ScreenLayout {
                primary: ViewportRect {
                    x,
                    y,
                    width: ds_w,
                    height: ds_h,
                },
                secondary: Some(ViewportRect {
                    x,
                    y: y + ds_h,
                    width: ds_w,
                    height: ds_h,
                }),
            }
        }
        DisplayMode::SplitScreen => {
            let half = (w / 2).max(1);
            ScreenLayout {
                primary: ViewportRect {
                    x: 0,
                    y: 0,
                    width: half,
                    height: h,
                },
                secondary: Some(ViewportRect {
                    x: half,
                    y: 0,
                    width: w.saturating_sub(half).max(1),
                    height: h,
                }),
            }
        }
    }
}
