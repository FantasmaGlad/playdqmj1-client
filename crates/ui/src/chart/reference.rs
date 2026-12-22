use playdqmj1_engine::VsyncMode;
use playdqmj1_engine::diagnostics::{DebugSnapshot, ONE_PERCENT_SAMPLES};

const MISSED_REFRESH: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameReference {
    pub name: &'static str,
    pub ms: f32,
}

impl FrameReference {
    pub fn vsync(hz: f32) -> Self {
        Self {
            name: "vsync",
            ms: 1_000.0 / hz,
        }
    }

    pub const fn median(ms: f32) -> Self {
        Self { name: "median", ms }
    }

    pub fn of(snapshot: &DebugSnapshot) -> Option<Self> {
        if let Ok(hz) = snapshot.platform.refresh_hz() {
            return Some(Self::vsync(hz));
        }
        let stats = snapshot.fps.ok()?;
        let enough = stats.samples >= ONE_PERCENT_SAMPLES;
        (enough && is_paced(snapshot)).then_some(Self::median(stats.median_ms))
    }

    pub const fn limit_ms(self) -> f32 {
        self.ms * MISSED_REFRESH
    }
}

fn is_paced(snapshot: &DebugSnapshot) -> bool {
    let wanted = snapshot.settings.vsync == VsyncMode::Auto;
    let effective = snapshot.platform.present_mode;
    effective.map_or(wanted, |mode| mode == "fifo")
}
