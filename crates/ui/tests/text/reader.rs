use std::collections::BTreeMap;

use playdqmj1_gfx::OverlayQuad;
use playdqmj1_ui::{FontAtlas, GlyphTexels};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub x: i32,
    pub y: i32,
    pub right: i32,
    pub text: String,
}

fn letters() -> BTreeMap<GlyphTexels, char> {
    (' '..='~').map(|ch| (FontAtlas::glyph(ch), ch)).collect()
}

pub fn runs(quads: &[OverlayQuad]) -> Vec<Run> {
    let letters = letters();
    let mut glyphs: Vec<(i32, i32, i32, char)> = quads
        .iter()
        .filter_map(|quad| {
            let [x, y, width, _] = quad.rect.map(i32::from);
            letters.get(&quad.texels).map(|ch| (y, x, width, *ch))
        })
        .collect();
    glyphs.sort_unstable();
    let mut runs: Vec<Run> = Vec::new();
    for (y, x, width, ch) in glyphs {
        match runs.last_mut() {
            Some(run) if run.y == y && (0..=width).contains(&(x - run.right)) => {
                if x > run.right {
                    run.text.push(' ');
                }
                run.text.push(ch);
                run.right = x + width;
            }
            _ => runs.push(Run {
                x,
                y,
                right: x + width,
                text: ch.to_string(),
            }),
        }
    }
    runs
}

pub fn line(quads: &[OverlayQuad], start: &str) -> String {
    let runs = runs(quads);
    let first = runs.iter().find(|run| run.text.starts_with(start));
    let y = first.map(|run| run.y);
    let same = runs.iter().filter(|run| Some(run.y) == y);
    let parts: Vec<&str> = same.map(|run| run.text.as_str()).collect();
    parts.join("  ")
}

pub fn text(quads: &[OverlayQuad]) -> String {
    let runs = runs(quads);
    let lines: Vec<&str> = runs.iter().map(|run| run.text.as_str()).collect();
    lines.join("\n")
}
