use crate::diagnostics::measure::{Measure, Reading};
use crate::output::DrawnPicture;
use crate::settings::{SettingChange, SettingKind};

pub const MAX_COMPARED_VALUES: usize = 4;

const _: () = assert!(SettingKind::Display.changes().len() <= MAX_COMPARED_VALUES);
const _: () = assert!(SettingKind::Quality.changes().len() <= MAX_COMPARED_VALUES);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OptionCost {
    pub cpu_ms: Reading,
    pub gpu_ms: Reading,
    pub picture: DrawnPicture,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LineCosts {
    pub values: [Option<Measure<OptionCost>>; MAX_COMPARED_VALUES],
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Costs {
    pub display: Option<LineCosts>,
    pub quality: Option<LineCosts>,
}

impl Costs {
    pub const fn line(&self, kind: SettingKind) -> Option<&LineCosts> {
        match kind {
            SettingKind::Display => self.display.as_ref(),
            SettingKind::Quality => self.quality.as_ref(),
            SettingKind::Format
            | SettingKind::Resolution
            | SettingKind::Vsync
            | SettingKind::Limit
            | SettingKind::Volume => None,
        }
    }

    pub const fn line_mut(&mut self, kind: SettingKind) -> Option<&mut Option<LineCosts>> {
        match kind {
            SettingKind::Display => Some(&mut self.display),
            SettingKind::Quality => Some(&mut self.quality),
            SettingKind::Format
            | SettingKind::Resolution
            | SettingKind::Vsync
            | SettingKind::Limit
            | SettingKind::Volume => None,
        }
    }

    pub fn get(&self, change: SettingChange) -> Option<Measure<OptionCost>> {
        let kind = change.kind();
        let index = kind.changes().iter().position(|other| *other == change)?;
        *self.line(kind)?.values.get(index)?
    }
}
