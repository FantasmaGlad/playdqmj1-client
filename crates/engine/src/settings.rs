#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayMode {
    #[default]
    Adaptive,
    ClassicDs,
    SplitScreen,
    DualWindow,
}

impl DisplayMode {
    pub const ALL: [Self; 4] = [
        Self::Adaptive,
        Self::ClassicDs,
        Self::SplitScreen,
        Self::DualWindow,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Adaptive => "adaptive",
            Self::ClassicDs => "classic_ds",
            Self::SplitScreen => "split_screen",
            Self::DualWindow => "dual_window",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Adaptive => "Adaptive",
            Self::ClassicDs => "Classic DS 256x192",
            Self::SplitScreen => "Split Screen",
            Self::DualWindow => "Dual Window",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QualityPreset {
    Classic,
    High,
    #[default]
    Ultra,
}

impl QualityPreset {
    pub const ALL: [Self; 3] = [Self::Classic, Self::High, Self::Ultra];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::High => "high",
            Self::Ultra => "ultra",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::High => "High",
            Self::Ultra => "Ultra",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|preset| preset.id() == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VsyncMode {
    #[default]
    Auto,
    Unlocked,
}

impl VsyncMode {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Unlocked => "unlocked",
        }
    }

    pub const fn from_unlocked(unlocked: bool) -> Self {
        if unlocked { Self::Unlocked } else { Self::Auto }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Settings {
    pub display: DisplayMode,
    pub quality: QualityPreset,
    pub vsync: VsyncMode,
}

impl Settings {
    pub const fn ds_native(&self) -> bool {
        matches!(self.display, DisplayMode::ClassicDs)
            || matches!(self.quality, QualityPreset::Classic)
    }
}
