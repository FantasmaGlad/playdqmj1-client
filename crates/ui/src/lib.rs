#![no_std]

extern crate alloc;

pub mod debug_f3;
pub mod mode;
pub mod report;

pub use debug_f3::{
    DebugFlags, DebugOverlay, DebugSnapshot, F3Action, F3Shortcut, FRAME_RING_LEN, FrameTimeRing,
};
pub use mode::{
    BUILD_VERSION, DisplayMode, QualityPreset, ScreenLayout, ViewportRect, VsyncMode,
    compute_layout,
};
