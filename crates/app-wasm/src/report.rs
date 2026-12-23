use playdqmj1_engine::diagnostics::SurfaceStats;
use playdqmj1_engine::{Display, PlatformReport};

use crate::surfaces;

const TARGET: &str = "wasm32";
const CPU_SCOPE: &str = "tick_frame";

pub fn platform_report(display: &Display, surface: Option<SurfaceStats>) -> PlatformReport {
    platform_report_without_display(surface).with_display(display)
}

pub fn platform_report_without_display(surface: Option<SurfaceStats>) -> PlatformReport {
    PlatformReport {
        surface,
        memory_bytes: surfaces::module_memory_bytes(),
        ..PlatformReport::new(TARGET, CPU_SCOPE)
    }
}
