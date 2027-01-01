use playdqmj1_engine::Key;
use playdqmj1_gfx::OverlayQuad;
use playdqmj1_ui::palette::TEXT;
use playdqmj1_ui::{FontAtlas, MenuLayout, MenuTarget, REFUSED, UiEvent};

use crate::mouse::{Mouse, ROWS, SMALLEST, WINDOW};
use crate::reader::line;

fn title(mouse: &Mouse) -> String {
    let title = line(mouse.ui.overlay(), "Settings");
    let title: Vec<&str> = title.split_whitespace().collect();
    title.join(" ")
}

#[test]
fn a_key_leaves_the_lines_where_they_are_until_it_goes_past_them() {
    let mut mouse = Mouse::new(SMALLEST);
    for (key, presses, shown) in [
        (Key::Down, 6, "3-7"),
        (Key::Up, 4, "3-7"),
        (Key::Up, 1, "1-5"),
        (Key::Down, 2, "1-5"),
    ] {
        for _ in 0..presses {
            mouse.ui.key_down(key);
        }
        mouse.draw();
        assert_eq!(title(&mouse), format!("Settings [^] {shown} of 10 [v]"));
    }
}

#[test]
fn a_window_that_grows_shows_as_many_lines_as_it_holds() {
    let mut mouse = Mouse::new(SMALLEST);
    for _ in 0..2 {
        mouse.click(MenuTarget::Scroll { down: true });
    }
    assert_eq!(title(&mouse), "Settings [^] 6-10 of 10 [v]");
    mouse.size = (640, 300);
    mouse.draw();
    let rows = MenuLayout::for_surface(mouse.size).rows;
    assert!((6..ROWS).contains(&rows), "{rows}");
    let shown = format!("Settings [^] {}-10 of 10 [v]", ROWS + 1 - rows);
    assert_eq!(title(&mouse), shown);
    let last = line(mouse.ui.overlay(), "Music");
    assert!(last.starts_with("Music"), "{last}");
}

#[test]
fn an_arrow_that_moves_nothing_is_dimmed() {
    let mut mouse = Mouse::new(SMALLEST);
    let arrows = |mouse: &Mouse| {
        ['^', 'v'].map(|arrow| {
            let texels = FontAtlas::glyph(arrow);
            let row = MenuLayout::for_surface(SMALLEST).line(0);
            let mut quads = mouse.ui.overlay().iter();
            let is_arrow = |quad: &&OverlayQuad| {
                quad.texels == texels && i32::from(quad.rect[1]) < row.y + row.height
            };
            quads.find(is_arrow).map(|quad| quad.color)
        })
    };
    let (moves, rests) = (Some(TEXT), Some(REFUSED));
    for expected in [[rests, moves], [moves, moves], [moves, rests]] {
        assert_eq!(arrows(&mouse), expected);
        mouse.click(MenuTarget::Scroll { down: true });
    }
}

#[test]
fn a_second_click_after_the_menu_closed_is_told_from_a_new_one_at_every_scale() {
    for (dpi_scale, near, far) in [(1.0, 23, 24), (1.25, 29, 30), (3.0, 71, 72)] {
        let mut mouse = Mouse::new((1_920, 1_080));
        mouse.ui.dpi_scale = dpi_scale;
        mouse.draw();
        mouse.ui.pointer_moved(Some((2, 200)));
        assert_eq!(mouse.ui.pointer_down(), None);
        assert!(!mouse.ui.menu.open);
        for at in [(2 + near, 200), (2, 200 + near)] {
            mouse.ui.pointer_moved(Some(at));
            assert_eq!(mouse.ui.pointer_down(), None, "{dpi_scale}");
        }
        mouse.ui.pointer_moved(Some((2 + far, 200)));
        assert_eq!(mouse.ui.pointer_down(), Some(UiEvent::OpenRom));
    }
}

#[test]
fn a_click_where_the_menu_closed_opens_the_rom_after_half_a_second() {
    let mut mouse = Mouse::new(WINDOW);
    mouse.ui.pointer_moved(Some((2, 200)));
    assert_eq!(mouse.ui.pointer_down(), None);
    assert!(!mouse.ui.menu.open);
    for _ in 0..25 {
        mouse.draw();
        assert_eq!(mouse.ui.pointer_down(), None);
    }
    mouse.draw();
    assert_eq!(mouse.ui.pointer_down(), Some(UiEvent::OpenRom));
}

#[test]
fn a_key_makes_the_next_click_a_new_one() {
    let mut mouse = Mouse::new(WINDOW);
    mouse.ui.pointer_moved(Some((2, 200)));
    mouse.ui.pointer_down();
    assert_eq!(mouse.ui.pointer_down(), None);
    mouse.ui.key_down(Key::Up);
    assert_eq!(mouse.ui.pointer_down(), Some(UiEvent::OpenRom));
}

#[test]
fn a_window_of_a_few_pixels_is_drawn_at_every_scale() {
    for size in [(1, 1), (1, 720), (1_280, 1), (3, 3), (40, 30)] {
        for dpi_scale in [1.0, 3.5, 8.0] {
            let mut mouse = Mouse::new(size);
            mouse.ui.dpi_scale = dpi_scale;
            mouse.draw();
            assert!(mouse.ui.menu.open);
            mouse.ui.key_down(Key::Escape);
            mouse.ui.pointer_moved(Some((0, 0)));
            mouse.draw();
            assert_ne!(mouse.ui.overlay().len(), 0);
        }
    }
}
