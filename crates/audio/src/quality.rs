#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioQuality {
    Classic,
    High,
    #[default]
    Ultra,
}

impl AudioQuality {
    pub const fn interpolation(self) -> &'static str {
        match self {
            Self::Classic => "none",
            Self::High => "cubic4",
            Self::Ultra => "windowed_sinc",
        }
    }

    pub const fn pan_law(self) -> &'static str {
        "linear"
    }

    pub const fn modulation(self) -> bool {
        true
    }
}
