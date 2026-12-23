use core::fmt;

use playdqmj1_audio::MasterVolume;

use crate::cadence::{FrameLimit, FrameRate};
use crate::format::{PictureFormat, Ratio};
use crate::resolution::Resolution;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueId {
    Name(&'static str),
    Ratio(Ratio),
    Rate(FrameRate),
}

impl fmt::Display for ValueId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => f.write_str(name),
            Self::Ratio(ratio) => ratio.fmt(f),
            Self::Rate(rate) => rate.per_second().fmt(f),
        }
    }
}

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
    pub format: PictureFormat,
    pub quality: QualityPreset,
    pub resolution: Resolution,
    pub vsync: VsyncMode,
    pub limit: FrameLimit,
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
    Format,
    Quality,
    Resolution,
    Vsync,
    Limit,
    Volume,
}

impl SettingKind {
    pub const ALL: [Self; 7] = [
        Self::Display,
        Self::Format,
        Self::Quality,
        Self::Resolution,
        Self::Vsync,
        Self::Limit,
        Self::Volume,
    ];
    pub const COMPARED: [Self; 2] = [Self::Display, Self::Quality];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Display => "display_mode",
            Self::Format => "picture_format",
            Self::Quality => "quality_preset",
            Self::Resolution => "render_resolution",
            Self::Vsync => "vsync_mode",
            Self::Limit => "frame_limit",
            Self::Volume => "master_volume",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Display => "Display",
            Self::Format => "Format",
            Self::Quality => "Quality",
            Self::Resolution => "Render",
            Self::Vsync => "VSync",
            Self::Limit => "Max FPS",
            Self::Volume => "Volume",
        }
    }

    pub const fn changes(self) -> &'static [SettingChange] {
        match self {
            Self::Display => &DISPLAY_CHANGES,
            Self::Format => &FORMAT_CHANGES,
            Self::Quality => &QUALITY_CHANGES,
            Self::Resolution => &RESOLUTION_CHANGES,
            Self::Vsync => &VSYNC_CHANGES,
            Self::Limit => &LIMIT_CHANGES,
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
    Format(PictureFormat),
    Quality(QualityPreset),
    Resolution(Resolution),
    Vsync(VsyncMode),
    Limit(FrameLimit),
    Volume(MasterVolume),
}

const DISPLAY_CHANGES: [SettingChange; 4] = [
    SettingChange::Display(DisplayMode::ALL[0]),
    SettingChange::Display(DisplayMode::ALL[1]),
    SettingChange::Display(DisplayMode::ALL[2]),
    SettingChange::Display(DisplayMode::ALL[3]),
];
const FORMAT_CHANGES: [SettingChange; PictureFormat::LISTED.len()] = {
    let mut changes = [SettingChange::Format(PictureFormat::Auto); PictureFormat::LISTED.len()];
    let mut index = 0;
    while index < changes.len() {
        changes[index] = SettingChange::Format(PictureFormat::LISTED[index]);
        index += 1;
    }
    changes
};
const QUALITY_CHANGES: [SettingChange; 3] = [
    SettingChange::Quality(QualityPreset::ALL[0]),
    SettingChange::Quality(QualityPreset::ALL[1]),
    SettingChange::Quality(QualityPreset::ALL[2]),
];
const RESOLUTION_CHANGES: [SettingChange; Resolution::LISTED.len()] = {
    let mut changes = [SettingChange::Resolution(Resolution::Auto); Resolution::LISTED.len()];
    let mut index = 0;
    while index < changes.len() {
        changes[index] = SettingChange::Resolution(Resolution::LISTED[index]);
        index += 1;
    }
    changes
};
const VSYNC_CHANGES: [SettingChange; 2] = [
    SettingChange::Vsync(VsyncMode::ALL[0]),
    SettingChange::Vsync(VsyncMode::ALL[1]),
];
const LIMIT_CHANGES: [SettingChange; FrameLimit::LISTED.len()] = {
    let mut changes = [SettingChange::Limit(FrameLimit::Unlimited); FrameLimit::LISTED.len()];
    let mut index = 0;
    while index < changes.len() {
        changes[index] = SettingChange::Limit(FrameLimit::LISTED[index]);
        index += 1;
    }
    changes
};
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
        let kind = SettingKind::ALL
            .into_iter()
            .find(|kind| kind.id() == setting)?;
        match kind {
            SettingKind::Format => return PictureFormat::from_id(value).map(Self::Format),
            SettingKind::Limit => return FrameLimit::from_id(value).map(Self::Limit),
            _ => {}
        }
        let mut changes = kind.changes().iter();
        changes
            .find(|change| matches!(change.value_id(), ValueId::Name(id) if id == value))
            .copied()
    }

    pub const fn kind(self) -> SettingKind {
        match self {
            Self::Display(_) => SettingKind::Display,
            Self::Format(_) => SettingKind::Format,
            Self::Quality(_) => SettingKind::Quality,
            Self::Resolution(_) => SettingKind::Resolution,
            Self::Vsync(_) => SettingKind::Vsync,
            Self::Limit(_) => SettingKind::Limit,
            Self::Volume(_) => SettingKind::Volume,
        }
    }

    pub const fn value_id(self) -> ValueId {
        match self {
            Self::Display(mode) => ValueId::Name(mode.id()),
            Self::Format(format) => format.id(),
            Self::Quality(preset) => ValueId::Name(preset.id()),
            Self::Resolution(resolution) => resolution.id(),
            Self::Vsync(mode) => ValueId::Name(mode.id()),
            Self::Limit(limit) => limit.id(),
            Self::Volume(volume) => ValueId::Name(volume.id()),
        }
    }

    pub const fn value_label(self) -> ValueId {
        match self {
            Self::Display(mode) => ValueId::Name(mode.label()),
            Self::Format(format) => format.label(),
            Self::Quality(preset) => ValueId::Name(preset.label()),
            Self::Resolution(resolution) => resolution.label(),
            Self::Vsync(mode) => ValueId::Name(mode.label()),
            Self::Limit(limit) => limit.label(),
            Self::Volume(volume) => ValueId::Name(volume.id()),
        }
    }
}

impl Settings {
    const fn current(self, kind: SettingKind) -> SettingChange {
        match kind {
            SettingKind::Display => SettingChange::Display(self.display),
            SettingKind::Format => SettingChange::Format(self.format),
            SettingKind::Quality => SettingChange::Quality(self.quality),
            SettingKind::Resolution => SettingChange::Resolution(self.resolution),
            SettingKind::Vsync => SettingChange::Vsync(self.vsync),
            SettingKind::Limit => SettingChange::Limit(self.limit),
            SettingKind::Volume => SettingChange::Volume(self.volume),
        }
    }

    pub const fn value_id(&self, kind: SettingKind) -> ValueId {
        self.current(kind).value_id()
    }

    pub const fn value_label(&self, kind: SettingKind) -> ValueId {
        self.current(kind).value_label()
    }

    pub fn reshaped(&self, width: i8, height: i8) -> Option<SettingChange> {
        let ratio = match self.format {
            PictureFormat::Fixed(ratio) => ratio,
            PictureFormat::Auto | PictureFormat::Window => Ratio::DS,
        };
        let ratio = ratio.stepped(width, height)?;
        Some(SettingChange::Format(PictureFormat::Fixed(ratio)))
    }

    pub fn cycled(&self, kind: SettingKind, forward: bool) -> SettingChange {
        let changes = kind.changes();
        let last = changes.len() - 1;
        let (before, after) = self.place(kind);
        let next = match (forward, kind.wraps()) {
            (true, true) if after > last => 0,
            (true, _) => after.min(last),
            (false, true) if before == 0 => last,
            (false, _) => before.saturating_sub(1),
        };
        changes[next]
    }

    fn place(&self, kind: SettingKind) -> (usize, usize) {
        let current = self.value_id(kind);
        let mut changes = kind.changes().iter();
        let listed = changes.position(|change| change.value_id() == current);
        let between = match kind {
            _ if listed.is_some() => None,
            SettingKind::Format => self.format.listed_around(),
            SettingKind::Limit => Some(self.limit.listed_around()),
            _ => None,
        };
        between.unwrap_or_else(|| {
            let index = listed.unwrap_or(0);
            (index, index + 1)
        })
    }

    #[must_use]
    pub const fn with(mut self, change: SettingChange) -> Self {
        self.apply(change);
        self
    }

    pub const fn apply(&mut self, change: SettingChange) {
        match change {
            SettingChange::Display(mode) => self.display = mode,
            SettingChange::Format(format) => self.format = format,
            SettingChange::Quality(preset) => self.quality = preset,
            SettingChange::Resolution(resolution) => self.resolution = resolution,
            SettingChange::Vsync(mode) => self.vsync = mode,
            SettingChange::Limit(limit) => self.limit = limit,
            SettingChange::Volume(volume) => self.volume = volume,
        }
    }
}
