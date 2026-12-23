use core::fmt::{self, Write};

use playdqmj1_gfx::overlay::OverlayQuad;

use crate::font::{FontAtlas, GLYPH_SIZE, GlyphTexels};

pub type Rgba = [u8; 4];

pub const GLYPH_ADVANCE: i32 = GLYPH_SIZE.cast_signed();
pub const LINE_ADVANCE: i32 = GLYPH_ADVANCE + 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub const fn contains(self, (x, y): (i32, i32)) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

#[derive(Debug, Clone)]
pub struct Painter {
    atlas: FontAtlas,
    quads: Vec<OverlayQuad>,
    pub scale: i32,
}

impl Painter {
    pub fn new(atlas: FontAtlas) -> Self {
        Self {
            atlas,
            quads: Vec::new(),
            scale: 1,
        }
    }

    pub const fn atlas(&self) -> &FontAtlas {
        &self.atlas
    }

    pub fn truncate(&mut self, quads: usize) {
        self.quads.truncate(quads);
    }

    pub fn quads(&self) -> &[OverlayQuad] {
        &self.quads
    }

    pub const fn line_height(&self) -> i32 {
        LINE_ADVANCE * self.scale
    }

    pub const fn advance(&self) -> i32 {
        GLYPH_ADVANCE * self.scale
    }

    pub fn rect(&mut self, rect: Rect, color: Rgba) {
        self.quad(rect, FontAtlas::solid(), color);
    }

    pub fn print(
        &mut self,
        (x, y): (i32, i32),
        columns: usize,
        color: Rgba,
        text: fmt::Arguments<'_>,
    ) -> usize {
        let mut line = GlyphLine {
            pen: x,
            y,
            color,
            left: columns,
            painter: self,
        };
        let _ = line.write_fmt(text);
        columns - line.left
    }

    pub fn place(&mut self, index: usize, rect: Rect) {
        if let Some(quad) = self.quads.get_mut(index) {
            quad.rect = packed(rect);
        }
    }

    fn quad(&mut self, rect: Rect, texels: GlyphTexels, color: Rgba) {
        self.quads.push(OverlayQuad {
            rect: packed(rect),
            texels,
            color,
        });
    }
}

struct GlyphLine<'a> {
    painter: &'a mut Painter,
    pen: i32,
    y: i32,
    color: Rgba,
    left: usize,
}

impl Write for GlyphLine<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let advance = self.painter.advance();
        for ch in text.chars().take(self.left) {
            if ch != ' ' {
                let cell = Rect {
                    x: self.pen,
                    y: self.y,
                    width: advance,
                    height: advance,
                };
                self.painter.quad(cell, FontAtlas::glyph(ch), self.color);
            }
            self.pen += advance;
            self.left -= 1;
        }
        Ok(())
    }
}

struct Columns(usize);

impl Write for Columns {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0 += text.chars().count();
        Ok(())
    }
}

pub fn columns_of(text: fmt::Arguments<'_>) -> usize {
    let mut columns = Columns(0);
    let _ = columns.write_fmt(text);
    columns.0
}

pub fn pixels(count: impl TryInto<i32>) -> i32 {
    let limit = i32::from(i16::MAX);
    count.try_into().unwrap_or(limit).min(limit)
}

fn packed(rect: Rect) -> [i16; 4] {
    [
        saturated(rect.x),
        saturated(rect.y),
        saturated(rect.width),
        saturated(rect.height),
    ]
}

#[inline]
fn saturated(value: i32) -> i16 {
    value.max(i32::from(i16::MIN)).min(i32::from(i16::MAX)) as i16
}
