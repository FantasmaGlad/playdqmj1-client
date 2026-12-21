use crate::settings::{SettingKind, Settings};

const SMOOTHING_FRAMES: u32 = 120;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OptionCost {
    pub frames: u32,
    pub cpu_ms: f32,
    pub gpu_ms: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct CostEntry {
    kind: SettingKind,
    value: &'static str,
    cost: OptionCost,
    gpu_frames: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CostTable {
    entries: Vec<CostEntry>,
}

impl CostTable {
    pub fn record(&mut self, settings: &Settings, cpu_ms: f32, gpu_ms: Option<f32>) {
        for kind in SettingKind::ALL {
            let value = settings.value_id(kind);
            let entry = self.entry(kind, value);
            entry.cost.frames = entry.cost.frames.saturating_add(1);
            let weight = 1.0 / entry.cost.frames.min(SMOOTHING_FRAMES) as f32;
            entry.cost.cpu_ms += (cpu_ms - entry.cost.cpu_ms) * weight;
            if let Some(gpu) = gpu_ms {
                entry.gpu_frames = entry.gpu_frames.saturating_add(1);
                let weight = 1.0 / entry.gpu_frames.min(SMOOTHING_FRAMES) as f32;
                let mean = entry.cost.gpu_ms.unwrap_or(gpu);
                entry.cost.gpu_ms = Some(mean + (gpu - mean) * weight);
            }
        }
    }

    pub fn get(&self, kind: SettingKind, value: &str) -> Option<OptionCost> {
        self.entries
            .iter()
            .find(|e| e.kind == kind && e.value == value)
            .map(|e| e.cost)
    }

    fn entry(&mut self, kind: SettingKind, value: &'static str) -> &mut CostEntry {
        let position = self
            .entries
            .iter()
            .position(|e| e.kind == kind && e.value == value);
        let index = position.unwrap_or_else(|| {
            self.entries.push(CostEntry {
                kind,
                value,
                cost: OptionCost {
                    frames: 0,
                    cpu_ms: 0.0,
                    gpu_ms: None,
                },
                gpu_frames: 0,
            });
            self.entries.len() - 1
        });
        &mut self.entries[index]
    }
}
