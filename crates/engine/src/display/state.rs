use core::fmt;

use playdqmj1_gfx::AdapterChoice;

pub const FIFO_ONLY: &str = "fifo_only";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplayError {
    Surface(String),
    Context(String),
    Unsupported(&'static str),
    Unanswered,
}

impl fmt::Display for DisplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Surface(err) => write!(f, "surface creation failed: {err}"),
            Self::Context(err) => write!(f, "{err}"),
            Self::Unsupported(what) => f.write_str(what),
            Self::Unanswered => f.write_str("the adapter did not answer"),
        }
    }
}

impl core::error::Error for DisplayError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayConfig {
    pub adapter: AdapterChoice,
    pub unlocked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayState {
    Ready,
    DeviceRecovering,
    NeedsSurface,
    DeviceAbandoned,
}

impl DisplayState {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::DeviceRecovering => "device_recovering",
            Self::NeedsSurface => "needs_surface",
            Self::DeviceAbandoned => "device_abandoned",
        }
    }
}
