use font8x8::legacy::{BASIC_LEGACY, LATIN_LEGACY};
use playdqmj1_gfx::MaskImage;

pub const GLYPH_SIZE: u32 = 8;
const COLUMNS: u32 = 16;
const ASCII_FIRST: u32 = 0x20;
const ASCII_COUNT: u32 = 0x60;
const LATIN_FIRST: u32 = 0xA0;
const LATIN_COUNT: u32 = 0x60;
const SOLID_CELL: u32 = ASCII_COUNT + LATIN_COUNT;
const CELLS: u32 = SOLID_CELL + 1;
const ROWS: u32 = CELLS.div_ceil(COLUMNS);
const REPLACEMENT: char = '?';

pub type GlyphTexels = [u8; 4];

const _: () = assert!(COLUMNS * GLYPH_SIZE <= 256 && ROWS * GLYPH_SIZE <= 256);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontAtlas {
    image: MaskImage,
}

impl FontAtlas {
    pub fn embedded() -> Self {
        let width = COLUMNS * GLYPH_SIZE;
        let height = ROWS * GLYPH_SIZE;
        let mut coverage = vec![0u8; (width * height) as usize];
        for cell in 0..CELLS {
            let rows = cell_rows(cell);
            let (x0, y0) = cell_origin(cell);
            for (dy, row) in rows.iter().enumerate() {
                for dx in 0..GLYPH_SIZE {
                    if row >> dx & 1 == 1 {
                        let x = x0 + dx;
                        let y = y0 + dy as u32;
                        coverage[(y * width + x) as usize] = 0xFF;
                    }
                }
            }
        }
        Self {
            image: MaskImage {
                width,
                height,
                coverage,
            },
        }
    }

    pub const fn image(&self) -> &MaskImage {
        &self.image
    }

    pub fn glyph(ch: char) -> GlyphTexels {
        let cell = glyph_cell(ch)
            .or_else(|| glyph_cell(REPLACEMENT))
            .unwrap_or(0);
        let (x, y) = cell_origin(cell);
        [x as u8, y as u8, GLYPH_SIZE as u8, GLYPH_SIZE as u8]
    }

    pub const fn solid() -> GlyphTexels {
        let (x, y) = cell_origin(SOLID_CELL);
        [(x + GLYPH_SIZE / 2) as u8, (y + GLYPH_SIZE / 2) as u8, 0, 0]
    }
}

fn glyph_cell(ch: char) -> Option<u32> {
    let code = u32::from(ch);
    if (ASCII_FIRST..ASCII_FIRST + ASCII_COUNT).contains(&code) {
        Some(code - ASCII_FIRST)
    } else if (LATIN_FIRST..LATIN_FIRST + LATIN_COUNT).contains(&code) {
        Some(ASCII_COUNT + code - LATIN_FIRST)
    } else {
        None
    }
}

const fn cell_origin(cell: u32) -> (u32, u32) {
    ((cell % COLUMNS) * GLYPH_SIZE, (cell / COLUMNS) * GLYPH_SIZE)
}

fn cell_rows(cell: u32) -> [u8; 8] {
    if cell == SOLID_CELL {
        [0xFF; 8]
    } else if cell < ASCII_COUNT {
        BASIC_LEGACY[(ASCII_FIRST + cell) as usize]
    } else {
        LATIN_LEGACY[(cell - ASCII_COUNT) as usize]
    }
}
