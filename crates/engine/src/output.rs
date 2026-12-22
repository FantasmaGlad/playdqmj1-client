use playdqmj1_gfx::{Camera, MSAA_SAMPLES, Scaling, TargetSpec};

use crate::layout::{DS_SCREEN_HEIGHT, DS_SCREEN_WIDTH, ScreenLayout, ViewportRect, ds_rect};
use crate::scene::Cameras;
use crate::settings::{QualityPreset, Settings};

const MAX_SUPERSAMPLED_PIXELS: u64 = 3_840 * 2_160;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    Classic,
    Window { samples: u32, scale: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputLimits {
    pub multisampling: bool,
    pub max_texture_size: u32,
}

impl OutputLimits {
    pub fn allows_supersampling(self, (width, height): (u32, u32)) -> bool {
        let (width, height) = (u64::from(width) * 2, u64::from(height) * 2);
        width.max(height) <= u64::from(self.max_texture_size)
            && width * height <= MAX_SUPERSAMPLED_PIXELS
    }
}

pub const fn effective_quality(settings: Settings) -> QualityPreset {
    if settings.ds_native() {
        QualityPreset::Classic
    } else {
        settings.quality
    }
}

pub const fn output_mode(
    quality: QualityPreset,
    limits: OutputLimits,
    supersampling: bool,
) -> OutputMode {
    match quality {
        QualityPreset::Classic => OutputMode::Classic,
        QualityPreset::High => OutputMode::Window {
            samples: 1,
            scale: 1,
        },
        QualityPreset::Ultra => OutputMode::Window {
            samples: if limits.multisampling {
                MSAA_SAMPLES
            } else {
                1
            },
            scale: if supersampling { 2 } else { 1 },
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenView {
    pub index: usize,
    pub rect: ViewportRect,
    pub camera: Camera,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScenePass {
    pub spec: TargetSpec,
    pub views: [Option<ScreenView>; 2],
    pub place: Option<(ViewportRect, Scaling)>,
}

pub fn scene_passes(
    mode: OutputMode,
    (width, height): (u32, u32),
    layout: ScreenLayout,
    cameras: Cameras,
) -> [Option<ScenePass>; 2] {
    let screens = [(layout.top, cameras.top), (layout.bottom, cameras.bottom)];
    match mode {
        OutputMode::Classic => {
            let mut passes = [None; 2];
            for (index, (rect, camera)) in screens.into_iter().enumerate() {
                passes[index] = rect
                    .zip(camera)
                    .map(|(rect, camera)| classic(index, rect, camera));
            }
            passes
        }
        OutputMode::Window { samples, scale } => {
            let mut views = [None; 2];
            for (index, (rect, camera)) in screens.into_iter().enumerate() {
                views[index] = rect.zip(camera).map(|(rect, camera)| ScreenView {
                    index,
                    rect: rect.scaled(scale),
                    camera,
                });
            }
            let offscreen = scale > 1;
            let full = ViewportRect::full(width, height);
            let pass = ScenePass {
                spec: TargetSpec {
                    width: width * scale,
                    height: height * scale,
                    samples,
                    offscreen,
                },
                views,
                place: offscreen.then_some((full, Scaling::Average)),
            };
            [Some(pass), None]
        }
    }
}

fn classic(index: usize, rect: ViewportRect, camera: Camera) -> ScenePass {
    let screen = ViewportRect::full(DS_SCREEN_WIDTH, DS_SCREEN_HEIGHT);
    ScenePass {
        spec: TargetSpec {
            width: DS_SCREEN_WIDTH,
            height: DS_SCREEN_HEIGHT,
            samples: 1,
            offscreen: true,
        },
        views: [
            Some(ScreenView {
                index,
                rect: screen,
                camera,
            }),
            None,
        ],
        place: Some((ds_rect(rect), Scaling::Nearest)),
    }
}
