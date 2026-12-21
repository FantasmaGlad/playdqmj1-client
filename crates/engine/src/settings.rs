use playdqmj1_audio::MasterVolume;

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

    pub const fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Unlocked => "unlocked",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Settings {
    pub display: DisplayMode,
    pub quality: QualityPreset,
    pub vsync: VsyncMode,
    pub volume: MasterVolume,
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
    Volume,
}

impl SettingKind {
    pub const ALL: [Self; 4] = [Self::Display, Self::Quality, Self::Vsync, Self::Volume];
    pub const RENDERING: [Self; 3] = [Self::Display, Self::Quality, Self::Vsync];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Display => "display_mode",
            Self::Quality => "quality_preset",
            Self::Vsync => "vsync_mode",
            Self::Volume => "master_volume",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Display => "Display",
            Self::Quality => "Quality",
            Self::Vsync => "VSync",
            Self::Volume => "Volume",
        }
    }

    pub const fn changes(self) -> &'static [SettingChange] {
        match self {
            Self::Display => &DISPLAY_CHANGES,
            Self::Quality => &QUALITY_CHANGES,
            Self::Vsync => &VSYNC_CHANGES,
            Self::Volume => &VOLUME_CHANGES,
        }
    }

    const fn wraps(self) -> bool {
        !matches!(self, Self::Volume)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingChange {
    Display(DisplayMode),
    Quality(QualityPreset),
    Vsync(VsyncMode),
    Volume(MasterVolume),
}

const DISPLAY_CHANGES: [SettingChange; 4] = [
    SettingChange::Display(DisplayMode::ALL[0]),
    SettingChange::Display(DisplayMode::ALL[1]),
    SettingChange::Display(DisplayMode::ALL[2]),
    SettingChange::Display(DisplayMode::ALL[3]),
];
const QUALITY_CHANGES: [SettingChange; 3] = [
    SettingChange::Quality(QualityPreset::ALL[0]),
    SettingChange::Quality(QualityPreset::ALL[1]),
    SettingChange::Quality(QualityPreset::ALL[2]),
];
const VSYNC_CHANGES: [SettingChange; 2] = [
    SettingChange::Vsync(VsyncMode::ALL[0]),
    SettingChange::Vsync(VsyncMode::ALL[1]),
];
const VOLUME_STEPS: usize = MasterVolume::MAX_STEP as usize + 1;
const VOLUME_CHANGES: [SettingChange; VOLUME_STEPS] = {
    let mut changes = [SettingChange::Volume(MasterVolume::MUTE); VOLUME_STEPS];
    let mut step = 0;
    while let Some(volume) = MasterVolume::from_step(step) {
        changes[step as usize] = SettingChange::Volume(volume);
        step += 1;
    }
    changes
};

impl SettingChange {
    pub fn from_ids(setting: &str, value: &str) -> Option<Self> {
        SettingKind::ALL
            .into_iter()
            .find(|kind| kind.id() == setting)?
            .changes()
            .iter()
            .find(|change| change.value_id() == value)
            .copied()
    }

    pub const fn kind(self) -> SettingKind {
        match self {
            Self::Display(_) => SettingKind::Display,
            Self::Quality(_) => SettingKind::Quality,
            Self::Vsync(_) => SettingKind::Vsync,
            Self::Volume(_) => SettingKind::Volume,
        }
    }

    pub const fn value_id(self) -> &'static str {
        match self {
            Self::Display(mode) => mode.id(),
            Self::Quality(preset) => preset.id(),
            Self::Vsync(mode) => mode.id(),
            Self::Volume(volume) => volume.id(),
        }
    }

    pub const fn value_label(self) -> &'static str {
        match self {
            Self::Display(mode) => mode.label(),
            Self::Quality(preset) => preset.label(),
            Self::Vsync(mode) => mode.label(),
            Self::Volume(volume) => volume.id(),
        }
    }
}

impl Settings {
    pub const fn value_id(&self, kind: SettingKind) -> &'static str {
        match kind {
            SettingKind::Display => self.display.id(),
            SettingKind::Quality => self.quality.id(),
            SettingKind::Vsync => self.vsync.id(),
            SettingKind::Volume => self.volume.id(),
        }
    }

    pub const fn value_label(&self, kind: SettingKind) -> &'static str {
        match kind {
            SettingKind::Display => self.display.label(),
            SettingKind::Quality => self.quality.label(),
            SettingKind::Vsync => self.vsync.label(),
            SettingKind::Volume => self.volume.id(),
        }
    }

    pub fn cycled(&self, kind: SettingKind, forward: bool) -> SettingChange {
        let changes = kind.changes();
        let last = changes.len() - 1;
        let current = self.value_id(kind);
        let index = changes
            .iter()
            .position(|change| change.value_id() == current)
            .unwrap_or(0);
        let next = match (forward, kind.wraps()) {
            (true, true) if index == last => 0,
            (true, _) => (index + 1).min(last),
            (false, true) if index == 0 => last,
            (false, _) => index.saturating_sub(1),
        };
        changes[next]
    }

    #[must_use]
    pub const fn with(mut self, change: SettingChange) -> Self {
        self.apply(change);
        self
    }

    pub const fn apply(&mut self, change: SettingChange) {
        match change {
            SettingChange::Display(mode) => self.display = mode,
            SettingChange::Quality(preset) => self.quality = preset,
            SettingChange::Vsync(mode) => self.vsync = mode,
            SettingChange::Volume(volume) => self.volume = volume,
        }
    }
}
