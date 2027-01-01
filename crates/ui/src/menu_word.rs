use crate::menu_layout::LEAST_TARGET;
use crate::painter::{GLYPH_ADVANCE, Painter, Rect, pixels};
use crate::palette::{MUTED, PANEL, TEXT};

pub const WORD: &str = "Menu";
pub const WORD_MS: f32 = 3_000.0;
const PADDING: (i32, i32) = (8, 4);
const INSET: i32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuWord {
    scale: i32,
    corner: Rect,
    is_beside: bool,
}

impl MenuWord {
    pub fn for_surface(size: (u32, u32), target: i32, panel_width: i32, scale: i32) -> Self {
        let scale = scale.max((target + LEAST_TARGET - 1) / LEAST_TARGET);
        let text = pixels(WORD.len()) * GLYPH_ADVANCE;
        let width = ((text + PADDING.0 * 2) * scale).max(target);
        let inset = INSET * scale;
        let x = (pixels(size.0) - width - inset).max(0);
        Self {
            scale,
            corner: Rect {
                x,
                y: inset,
                width,
                height: ((GLYPH_ADVANCE + PADDING.1 * 2) * scale).max(target),
            },
            is_beside: panel_width <= x,
        }
    }

    pub fn above(self, floor: i32) -> Rect {
        if self.is_beside {
            return self.corner;
        }
        let y = floor - self.corner.height - self.corner.y;
        Rect {
            y: y.max(0),
            ..self.corner
        }
    }

    pub fn is_clear_of(self, panel: Rect, floor: i32) -> bool {
        self.is_beside || self.above(floor).y >= panel.y + panel.height
    }

    pub fn text_height(self, zone: Rect, height: i32) -> i32 {
        if self.is_beside {
            height
        } else {
            height.min(zone.y)
        }
    }

    pub fn draw(self, painter: &mut Painter, zone: Rect) {
        painter.scale = self.scale;
        painter.rect(zone, PANEL);
        for edge in edges(zone, self.scale) {
            painter.rect(edge, MUTED);
        }
        let text = pixels(WORD.len()) * painter.advance();
        let origin = (
            zone.x + (zone.width - text) / 2,
            zone.y + (zone.height - painter.advance()) / 2,
        );
        painter.print(origin, WORD.len(), TEXT, format_args!("{WORD}"));
    }
}

const fn edges(zone: Rect, thickness: i32) -> [Rect; 4] {
    let flat = Rect {
        height: thickness,
        ..zone
    };
    let upright = Rect {
        y: zone.y + thickness,
        width: thickness,
        height: zone.height - thickness * 2,
        ..zone
    };
    [
        flat,
        Rect {
            y: zone.y + zone.height - thickness,
            ..flat
        },
        upright,
        Rect {
            x: zone.x + zone.width - thickness,
            ..upright
        },
    ]
}
