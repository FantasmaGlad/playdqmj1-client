#![no_std]

extern crate alloc;

pub mod debug_f3;
pub mod report;

pub use debug_f3::{
    AudioStats, DebugFlags, DebugOverlay, DebugSnapshot, F3Action, F3Shortcut, FRAME_RING_LEN,
    FpsStats, FrameTimeRing, GpuMemoryStats, SurfaceStats,
};
