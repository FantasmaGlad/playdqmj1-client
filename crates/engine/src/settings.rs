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
    pub const ALL: [Self; 2] = [Self::Auto, Self::Unlocked];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Unlocked => "Unlocked",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKind {
    Display,
    Quality,
    Vsync,
}

impl SettingKind {
    pub const ALL: [Self; 3] = [Self::Display, Self::Quality, Self::Vsync];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Display => "display_mode",
            Self::Quality => "quality_preset",
            Self::Vsync => "vsync_mode",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Display => "Display",
            Self::Quality => "Quality",
            Self::Vsync => "VSync",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingChange {
    Display(DisplayMode),
    Quality(QualityPreset),
    Vsync(VsyncMode),
}

impl Settings {
    pub const fn value_id(&self, kind: SettingKind) -> &'static str {
        match kind {
            SettingKind::Display => self.display.id(),
            SettingKind::Quality => self.quality.id(),
            SettingKind::Vsync => self.vsync.id(),
        }
    }

    pub const fn value_label(&self, kind: SettingKind) -> &'static str {
        match kind {
            SettingKind::Display => self.display.label(),
            SettingKind::Quality => self.quality.label(),
            SettingKind::Vsync => self.vsync.label(),
        }
    }

    pub fn cycled(&self, kind: SettingKind, forward: bool) -> SettingChange {
        match kind {
            SettingKind::Display => {
                SettingChange::Display(cycle(&DisplayMode::ALL, self.display, forward))
            }
            SettingKind::Quality => {
                SettingChange::Quality(cycle(&QualityPreset::ALL, self.quality, forward))
            }
            SettingKind::Vsync => SettingChange::Vsync(cycle(&VsyncMode::ALL, self.vsync, forward)),
        }
    }

    pub const fn apply(&mut self, change: SettingChange) {
        match change {
            SettingChange::Display(mode) => self.display = mode,
            SettingChange::Quality(preset) => self.quality = preset,
            SettingChange::Vsync(mode) => self.vsync = mode,
        }
    }
}

fn cycle<T: Copy + PartialEq>(values: &[T], current: T, forward: bool) -> T {
    let len = values.len();
    let index = values.iter().position(|v| *v == current).unwrap_or(0);
    let next = if forward {
        (index + 1) % len
    } else {
        (index + len - 1) % len
    };
    values[next]
}
