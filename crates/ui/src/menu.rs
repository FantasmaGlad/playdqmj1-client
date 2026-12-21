use playdqmj1_engine::diagnostics::{CostTable, OptionCost};
use playdqmj1_engine::{
    DisplayMode, Key, QualityPreset, SettingChange, SettingKind, Settings, VsyncMode,
};

use crate::painter::{Painter, Rect, Rgba};

const TEXT: Rgba = [0xF0, 0xF0, 0xF0, 0xFF];
const SELECTED: Rgba = [0xFF, 0xD8, 0x50, 0xFF];
const MUTED: Rgba = [0xA8, 0xB0, 0xB8, 0xFF];
const PANEL: Rgba = [0x08, 0x10, 0x20, 0xE0];
const PADDING: f32 = 10.0;
const TITLE: &str = "Settings";
const HINT: &str = "Up/Down select | Left/Right change | Esc close";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EscMenu {
    pub open: bool,
    selected: usize,
}

impl EscMenu {
    pub const fn selected(&self) -> SettingKind {
        SettingKind::ALL[self.selected]
    }

    pub fn handle(&mut self, key: Key, settings: Settings) -> Option<SettingChange> {
        let count = SettingKind::ALL.len();
        match key {
            Key::Up => {
                self.selected = (self.selected + count - 1) % count;
                None
            }
            Key::Down => {
                self.selected = (self.selected + 1) % count;
                None
            }
            Key::Left => Some(settings.cycled(self.selected(), false)),
            Key::Right | Key::Enter => Some(settings.cycled(self.selected(), true)),
            Key::Escape | Key::F3 | Key::Letter(_) => None,
        }
    }

    pub fn draw(
        &self,
        painter: &mut Painter,
        settings: Settings,
        costs: &CostTable,
        size: (u32, u32),
    ) {
        let lines = self.lines(settings, costs);
        let line_height = painter.line_height();
        let width = lines
            .iter()
            .map(|(text, _)| painter.text_width(text))
            .fold(painter.text_width(HINT), f32::max)
            + PADDING * 2.0;
        let height = (lines.len() + 3) as f32 * line_height + PADDING * 2.0;
        let x = ((size.0 as f32 - width) * 0.5).max(0.0).floor();
        let y = ((size.1 as f32 - height) * 0.5).max(0.0).floor();
        painter.rect(
            Rect {
                x,
                y,
                width,
                height,
            },
            PANEL,
        );
        let mut pen = y + PADDING;
        painter.text(x + PADDING, pen, TITLE, TEXT);
        pen += line_height * 2.0;
        for (text, color) in &lines {
            painter.text(x + PADDING, pen, text, *color);
            pen += line_height;
        }
        painter.text(x + PADDING, pen, HINT, MUTED);
    }

    fn lines(&self, settings: Settings, costs: &CostTable) -> Vec<(String, Rgba)> {
        let mut lines = Vec::new();
        for kind in SettingKind::ALL {
            let selected = kind == self.selected();
            let marker = if selected { '>' } else { ' ' };
            let text = format!(
                "{marker} {:<8} < {:<20} >",
                kind.label(),
                settings.value_label(kind)
            );
            lines.push((text, if selected { SELECTED } else { TEXT }));
        }
        lines.push((String::new(), MUTED));
        let kind = self.selected();
        lines.push((
            format!("Measured frame cost per {} value", kind.label()),
            MUTED,
        ));
        for (id, label) in values(kind) {
            let cost = costs.get(kind, id);
            lines.push((format!("  {label:<20} {}", cost_text(cost)), MUTED));
        }
        lines
    }
}

fn values(kind: SettingKind) -> Vec<(&'static str, &'static str)> {
    match kind {
        SettingKind::Display => DisplayMode::ALL
            .iter()
            .map(|v| (v.id(), v.label()))
            .collect(),
        SettingKind::Quality => QualityPreset::ALL
            .iter()
            .map(|v| (v.id(), v.label()))
            .collect(),
        SettingKind::Vsync => VsyncMode::ALL.iter().map(|v| (v.id(), v.label())).collect(),
    }
}

fn cost_text(cost: Option<OptionCost>) -> String {
    let Some(cost) = cost else {
        return String::from("n/a (not active yet)");
    };
    let gpu = cost.gpu_ms.map_or_else(
        || String::from("GPU n/a (no timestamp)"),
        |ms| format!("GPU {ms:.2} ms"),
    );
    format!("CPU {:.2} ms | {gpu} | {} frames", cost.cpu_ms, cost.frames)
}
