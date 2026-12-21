use playdqmj1_gfx::OverlayVertex;

use crate::font::{FontAtlas, GLYPH_SIZE, GlyphUv};

pub type Rgba = [u8; 4];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone)]
pub struct Painter {
    atlas: FontAtlas,
    vertices: Vec<OverlayVertex>,
    pub scale: f32,
}

impl Painter {
    pub fn new(atlas: FontAtlas) -> Self {
        Self {
            atlas,
            vertices: Vec::new(),
            scale: 1.0,
        }
    }

    pub const fn atlas(&self) -> &FontAtlas {
        &self.atlas
    }

    pub fn clear(&mut self) {
        self.vertices.clear();
    }

    pub fn vertices(&self) -> &[OverlayVertex] {
        &self.vertices
    }

    pub fn line_height(&self) -> f32 {
        (GLYPH_SIZE as f32 + 2.0) * self.scale
    }

    pub fn text_width(&self, text: &str) -> f32 {
        text.chars().count() as f32 * GLYPH_SIZE as f32 * self.scale
    }

    pub fn rect(&mut self, rect: Rect, color: Rgba) {
        let uv = self.atlas.solid();
        self.quad(rect, uv, color);
    }

    pub fn text(&mut self, x: f32, y: f32, text: &str, color: Rgba) -> f32 {
        let advance = GLYPH_SIZE as f32 * self.scale;
        let mut pen = x;
        for ch in text.chars() {
            if ch != ' ' {
                let uv = self.atlas.glyph(ch);
                let rect = Rect {
                    x: pen,
                    y,
                    width: advance,
                    height: advance,
                };
                self.quad(rect, uv, color);
            }
            pen += advance;
        }
        pen - x
    }

    fn quad(&mut self, rect: Rect, uv: GlyphUv, color: Rgba) {
        let (x0, y0) = (rect.x, rect.y);
        let (x1, y1) = (rect.x + rect.width, rect.y + rect.height);
        let corner = |x: f32, y: f32, u: f32, v: f32| OverlayVertex {
            position: [x, y],
            uv: [u, v],
            color,
        };
        let a = corner(x0, y0, uv.min[0], uv.min[1]);
        let b = corner(x1, y0, uv.max[0], uv.min[1]);
        let c = corner(x1, y1, uv.max[0], uv.max[1]);
        let d = corner(x0, y1, uv.min[0], uv.max[1]);
        self.vertices.extend_from_slice(&[a, b, c, a, c, d]);
    }
}
