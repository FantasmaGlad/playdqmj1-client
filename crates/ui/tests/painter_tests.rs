use playdqmj1_gfx::overlay::changed_range;
use playdqmj1_ui::{FontAtlas, GLYPH_SIZE, GlyphTexels, Painter, Rect};

#[test]
fn embedded_atlas_holds_ascii_latin_and_a_solid_cell() {
    let atlas = FontAtlas::embedded();
    let image = atlas.image();
    assert_eq!(image.width, 16 * GLYPH_SIZE);
    assert_eq!(image.height, 13 * GLYPH_SIZE);
    assert_eq!(image.coverage.len(), (image.width * image.height) as usize);
    let covered = |texels: GlyphTexels| {
        let [x0, y0, width, height] = texels.map(u32::from);
        (0..height)
            .flat_map(|dy| (0..width).map(move |dx| (dx, dy)))
            .filter(|(dx, dy)| image.coverage[((y0 + dy) * image.width + x0 + dx) as usize] > 0)
            .count()
    };
    assert_eq!(covered(FontAtlas::glyph(' ')), 0);
    assert!(covered(FontAtlas::glyph('A')) > 10);
    assert!(covered(FontAtlas::glyph('\u{e9}')) > 5);
    assert_eq!(FontAtlas::glyph('\u{3042}'), FontAtlas::glyph('?'));
    let [x, y, width, height] = FontAtlas::solid();
    assert_eq!((width, height), (0, 0));
    assert_eq!(covered([x - 4, y - 4, 8, 8]), 64);
}

#[test]
fn painter_emits_one_quad_per_visible_glyph_and_rect() {
    let mut painter = Painter::new(FontAtlas::embedded());
    painter.scale = 2;
    let columns = painter.print((4, 4), 80, [255; 4], format_args!("F3 ok"));
    assert_eq!(columns, 5);
    assert_eq!(painter.quads().len(), 4);
    assert_eq!(painter.quads()[3].rect, [4 + 4 * 16, 4, 16, 16]);
    painter.rect(
        Rect {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
        },
        [0, 0, 0, 128],
    );
    assert_eq!(painter.quads().len(), 5);
    painter.truncate(0);
    assert_eq!(painter.quads().len(), 0);
    let clipped = painter.print((0, 0), 3, [255; 4], format_args!("abcde"));
    assert_eq!((clipped, painter.quads().len()), (3, 3));
}

#[test]
fn only_the_changed_tail_of_the_overlay_is_uploaded() {
    let mut painter = Painter::new(FontAtlas::embedded());
    painter.print((0, 0), 80, [255; 4], format_args!("steady 1"));
    let before = painter.quads().to_vec();
    assert_eq!(changed_range(&[], &before), Some(0..before.len()));
    assert_eq!(changed_range(&before, &before), None);
    assert_eq!(changed_range(&before, &before[..3]), None);
    painter.truncate(0);
    painter.print((0, 0), 80, [255; 4], format_args!("steady 23"));
    assert_eq!(changed_range(&before, painter.quads()), Some(6..8));
}

#[test]
fn a_rect_holds_its_first_pixel_and_not_the_one_after_its_last() {
    let rect = Rect {
        x: 10,
        y: 20,
        width: 3,
        height: 2,
    };
    for (point, held) in [
        ((10, 20), true),
        ((12, 21), true),
        ((9, 20), false),
        ((10, 19), false),
        ((13, 20), false),
        ((10, 22), false),
    ] {
        assert_eq!(rect.contains(point), held, "{point:?}");
    }
    assert!(!Rect::default().contains((0, 0)));
}
