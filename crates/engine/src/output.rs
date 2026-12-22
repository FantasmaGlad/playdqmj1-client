use core::fmt;

use playdqmj1_gfx::{Camera, FilterMode, MSAA_SAMPLES, Scaling, TargetSpec};

use crate::format::PictureFormat;
use crate::layout::{ScreenLayout, ViewportRect, canvas_rect, centered};
use crate::resolution::Scale;
use crate::scene::Cameras;
use crate::settings::{QualityPreset, Settings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sizing {
    Fixed(Scale),
    Auto(Scale),
}

impl Sizing {
    pub const fn scale(self) -> Scale {
        match self {
            Self::Fixed(scale) | Self::Auto(scale) => scale,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    Classic,
    Window { samples: u32, sizing: Sizing },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputLimits {
    pub multisampling: bool,
    pub max_texture_size: u32,
}

pub const fn effective_quality(settings: Settings) -> QualityPreset {
    if settings.ds_native() {
        QualityPreset::Classic
    } else {
        settings.quality
    }
}

pub const fn filter_of(quality: QualityPreset) -> FilterMode {
    match quality {
        QualityPreset::Classic => FilterMode::NearestDs,
        QualityPreset::High => FilterMode::LinearSmooth,
        QualityPreset::Ultra => FilterMode::Detailed,
    }
}

pub const fn samples_of(quality: QualityPreset, limits: OutputLimits) -> u32 {
    match quality {
        QualityPreset::Ultra if limits.multisampling => MSAA_SAMPLES,
        _ => 1,
    }
}

pub const fn output_mode(
    quality: QualityPreset,
    limits: OutputLimits,
    sizing: Sizing,
) -> OutputMode {
    match quality {
        QualityPreset::Classic => OutputMode::Classic,
        QualityPreset::High | QualityPreset::Ultra => OutputMode::Window {
            samples: samples_of(quality, limits),
            sizing,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenView {
    pub index: usize,
    pub rect: ViewportRect,
    pub shown: (u32, u32),
    pub camera: Camera,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScenePass {
    pub drawn: (u32, u32),
    pub target: TargetSpec,
    pub views: [Option<ScreenView>; 2],
    pub place: ViewportRect,
    pub scaling: Scaling,
    pub fills_window: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawnPicture {
    pub drawn: (u32, u32),
    pub samples: u32,
    pub shown: (u32, u32),
}

impl DrawnPicture {
    pub fn of(passes: &[Option<ScenePass>; 2]) -> Option<Self> {
        let pass = passes.iter().flatten().next()?;
        let (drawn, shown) = match pass.views {
            [Some(view), None] | [None, Some(view)] => {
                ((view.rect.width, view.rect.height), view.shown)
            }
            _ => (pass.drawn, (pass.place.width, pass.place.height)),
        };
        Some(Self {
            drawn,
            samples: pass.target.samples,
            shown,
        })
    }

    pub const fn size(self) -> DrawnSize {
        DrawnSize(self)
    }
}

impl fmt::Display for DrawnPicture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (width, height) = self.shown;
        write!(f, "{}", self.size())?;
        if self.drawn == self.shown {
            return Ok(());
        }
        let change = if width > self.drawn.0 {
            "enlarged"
        } else {
            "reduced"
        };
        write!(f, ", {change} to {width}x{height}")
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DrawnSize(DrawnPicture);

impl fmt::Display for DrawnSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (width, height) = self.0.drawn;
        let text = match self.0.samples {
            0 | 1 => format!("{width}x{height}"),
            samples => format!("{width}x{height}x{samples}"),
        };
        f.pad(&text)
    }
}

pub fn scene_passes(
    mode: OutputMode,
    (width, height): (u32, u32),
    layout: ScreenLayout,
    cameras: Cameras,
) -> [Option<ScenePass>; 2] {
    let screens = [
        (layout.top, cameras.top, layout.format),
        (layout.bottom, cameras.bottom, PictureFormat::Auto),
    ];
    match mode {
        OutputMode::Classic => {
            let mut passes = [None; 2];
            for (index, (rect, camera, format)) in screens.into_iter().enumerate() {
                passes[index] = rect
                    .zip(camera)
                    .map(|(rect, camera)| classic(index, rect, camera, format));
            }
            passes
        }
        OutputMode::Window { samples, sizing } => {
            let scale = sizing.scale();
            let mut views = [None; 2];
            for (index, (rect, camera, format)) in screens.into_iter().enumerate() {
                views[index] = rect.zip(camera).map(|(rect, camera)| {
                    let shown = format.fit((rect.width, rect.height));
                    ScreenView {
                        index,
                        rect: scale.rect(centered(rect, shown)),
                        shown,
                        camera,
                    }
                });
            }
            [
                Some(window_pass((width, height), samples, sizing, views)),
                None,
            ]
        }
    }
}

fn window_pass(
    window: (u32, u32),
    samples: u32,
    sizing: Sizing,
    views: [Option<ScreenView>; 2],
) -> ScenePass {
    let drawn = sizing.scale().size(window);
    let (width, height) = match sizing {
        Sizing::Auto(_) => (drawn.0.max(window.0), drawn.1.max(window.1)),
        Sizing::Fixed(_) => drawn,
    };
    ScenePass {
        drawn,
        target: TargetSpec {
            width,
            height,
            samples,
            offscreen: drawn != window || matches!(sizing, Sizing::Auto(_)),
        },
        views,
        place: ViewportRect::full(window.0, window.1),
        scaling: Scaling::Linear,
        fills_window: drawn == window,
    }
}

fn classic(index: usize, rect: ViewportRect, camera: Camera, format: PictureFormat) -> ScenePass {
    let (width, height) = format.ds_canvas((rect.width, rect.height));
    let screen = ViewportRect::full(width, height);
    let place = canvas_rect(rect, (width, height));
    ScenePass {
        drawn: (width, height),
        target: TargetSpec {
            width,
            height,
            samples: 1,
            offscreen: true,
        },
        views: [
            Some(ScreenView {
                index,
                rect: screen,
                shown: (place.width, place.height),
                camera,
            }),
            None,
        ],
        place,
        scaling: Scaling::Nearest,
        fills_window: false,
    }
}
