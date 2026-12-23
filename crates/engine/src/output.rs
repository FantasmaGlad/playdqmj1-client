use core::fmt;

use playdqmj1_gfx::{Camera, FilterMode, MSAA_SAMPLES, Scaling, TargetSpec};

use crate::format::PictureFormat;
use crate::layout::{ScreenLayout, ViewportRect, canvas_rect, centered};
use crate::resolution::Scale;
use crate::scene::Cameras;
use crate::settings::{QualityPreset, Settings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    Classic,
    Window { samples: u32, scale: Scale },
    Bare,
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

pub const fn output_mode(quality: QualityPreset, limits: OutputLimits, scale: Scale) -> OutputMode {
    match quality {
        QualityPreset::Classic => OutputMode::Classic,
        QualityPreset::High | QualityPreset::Ultra => OutputMode::Window {
            samples: samples_of(quality, limits),
            scale,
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
    pub target: TargetSpec,
    pub views: [Option<ScreenView>; 2],
    pub place: ViewportRect,
    pub scaling: Scaling,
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
            _ => (
                (pass.target.width, pass.target.height),
                (pass.place.width, pass.place.height),
            ),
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
        OutputMode::Bare => [None; 2],
        OutputMode::Classic => {
            let mut passes = [None; 2];
            for (index, (rect, camera, format)) in screens.into_iter().enumerate() {
                passes[index] = rect
                    .zip(camera)
                    .map(|(rect, camera)| classic(index, rect, camera, format));
            }
            passes
        }
        OutputMode::Window { samples, scale } => {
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
                Some(window_pass((width, height), samples, scale, views)),
                None,
            ]
        }
    }
}

fn window_pass(
    window: (u32, u32),
    samples: u32,
    scale: Scale,
    views: [Option<ScreenView>; 2],
) -> ScenePass {
    let (width, height) = scale.size(window);
    ScenePass {
        target: TargetSpec {
            width,
            height,
            samples,
            offscreen: (width, height) != window,
        },
        views,
        place: ViewportRect::full(window.0, window.1),
        scaling: Scaling::Linear,
    }
}

fn classic(index: usize, rect: ViewportRect, camera: Camera, format: PictureFormat) -> ScenePass {
    let (width, height) = format.ds_canvas((rect.width, rect.height));
    let screen = ViewportRect::full(width, height);
    let place = canvas_rect(rect, (width, height));
    ScenePass {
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
    }
}
