use playdqmj1_engine::diagnostics::{CostTable, OptionCost};
use playdqmj1_engine::{
    DisplayMode, Key, QualityPreset, SettingChange, SettingKind, Settings, VsyncMode,
};

use crate::painter::{Painter, Rect, Rgba, pixels};

const TEXT: Rgba = [0xF0, 0xF0, 0xF0, 0xFF];
const SELECTED: Rgba = [0xFF, 0xD8, 0x50, 0xFF];
const MUTED: Rgba = [0xA8, 0xB0, 0xB8, 0xFF];
const PANEL: Rgba = [0x08, 0x10, 0x20, 0xE0];
const PADDING: i32 = 10;
const TITLE: &str = "Settings";
const HINT: &str = "Up/Down select | Left/Right change | Esc close";
const NONE: &str = "n/a (no rom loaded)";
const LABEL_CHARS: usize = 28;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuRow {
    Setting(SettingKind),
    Model,
    Music,
}

const ROWS: [MenuRow; 5] = [
    MenuRow::Setting(SettingKind::Display),
    MenuRow::Setting(SettingKind::Quality),
    MenuRow::Setting(SettingKind::Vsync),
    MenuRow::Model,
    MenuRow::Music,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Setting(SettingChange),
    Model { forward: bool },
    Music { forward: bool },
}

#[derive(Debug, Clone, Copy)]
pub struct MenuView<'a> {
    pub settings: Settings,
    pub costs: &'a CostTable,
    pub model: Option<&'a str>,
    pub music: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EscMenu {
    pub open: bool,
    selected: usize,
}

impl EscMenu {
    pub const fn selected(&self) -> MenuRow {
        ROWS[self.selected]
    }

    pub fn handle(&mut self, key: Key, settings: Settings) -> Option<MenuAction> {
        let forward = match key {
            Key::Up => {
                self.selected = (self.selected + ROWS.len() - 1) % ROWS.len();
                return None;
            }
            Key::Down => {
                self.selected = (self.selected + 1) % ROWS.len();
                return None;
            }
            Key::Left => false,
            Key::Right | Key::Enter => true,
            Key::Escape | Key::F3 | Key::Letter(_) => return None,
        };
        Some(match self.selected() {
            MenuRow::Setting(kind) => MenuAction::Setting(settings.cycled(kind, forward)),
            MenuRow::Model => MenuAction::Model { forward },
            MenuRow::Music => MenuAction::Music { forward },
        })
    }

    pub fn draw(&self, painter: &mut Painter, view: MenuView<'_>, size: (u32, u32)) {
        let lines = self.lines(view);
        let line_height = painter.line_height();
        let columns = lines
            .iter()
            .map(|(text, _)| text.chars().count())
            .fold(HINT.len(), usize::max);
        let width = pixels(columns) * painter.advance() + PADDING * 2;
        let height = (pixels(lines.len()) + 3) * line_height + PADDING * 2;
        let x = ((pixels(size.0) - width) / 2).max(0);
        let y = ((pixels(size.1) - height) / 2).max(0);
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
        painter.print((x + PADDING, pen), columns, TEXT, format_args!("{TITLE}"));
        pen += line_height * 2;
        for (text, color) in &lines {
            painter.print((x + PADDING, pen), columns, *color, format_args!("{text}"));
            pen += line_height;
        }
        painter.print((x + PADDING, pen), columns, MUTED, format_args!("{HINT}"));
    }

    fn lines(&self, view: MenuView<'_>) -> Vec<(String, Rgba)> {
        let mut lines: Vec<(String, Rgba)> = ROWS
            .iter()
            .map(|row| {
                let selected = *row == self.selected();
                let marker = if selected { '>' } else { ' ' };
                let (label, value) = row_text(*row, view);
                let text = format!("{marker} {label:<8} < {value:<LABEL_CHARS$} >");
                (text, if selected { SELECTED } else { TEXT })
            })
            .collect();
        if let MenuRow::Setting(kind) = self.selected() {
            lines.push((String::new(), MUTED));
            lines.push((
                format!("Measured frame cost per {} value", kind.label()),
                MUTED,
            ));
            for (id, label) in values(kind) {
                let cost = view.costs.get(kind, id);
                lines.push((format!("  {label:<20} {}", cost_text(cost)), MUTED));
            }
        }
        lines
    }
}

fn row_text(row: MenuRow, view: MenuView<'_>) -> (&'static str, String) {
    let clip = |text: &str| text.chars().take(LABEL_CHARS).collect::<String>();
    match row {
        MenuRow::Setting(kind) => (kind.label(), view.settings.value_label(kind).to_owned()),
        MenuRow::Model => ("Model", clip(view.model.unwrap_or(NONE))),
        MenuRow::Music => ("Music", clip(view.music.unwrap_or(NONE))),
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
