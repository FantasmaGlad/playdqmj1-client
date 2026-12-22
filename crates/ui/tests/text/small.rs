use playdqmj1_engine::diagnostics::FramePeriods;
use playdqmj1_engine::{
    DisplayMode, FIFO_ONLY, Key, PictureFormat, RomStage, SettingChange, Settings, VsyncMode,
};
use playdqmj1_gfx::OverlayQuad;
use playdqmj1_ui::{EscMenu, FontAtlas, HomeView, MenuLayout, MenuView, Painter, Rect, home};

use crate::menu::{PICTURE, cost, costs};
use crate::reader::{line, runs, text};

const SMALLEST: (u32, u32) = (240, 160);

fn is_inside(panel: Rect, (width, height): (u32, u32)) -> bool {
    panel.x >= 0
        && panel.y >= 0
        && panel.x + panel.width <= width.cast_signed()
        && panel.y + panel.height <= height.cast_signed()
}

fn assert_readable(quads: &[OverlayQuad], panel: Rect) {
    let (right, bottom) = (panel.x + panel.width, panel.y + panel.height);
    for quad in quads {
        let [x, y, width, height] = quad.rect.map(i32::from);
        let is_glyph = quad.texels[2] > 0;
        assert!(!is_glyph || (width >= 8 && height >= 8), "{quad:?}");
        assert!(x >= panel.x && x + width <= right, "{quad:?} {panel:?}");
        assert!(y >= panel.y && y + height <= bottom, "{quad:?} {panel:?}");
    }
    let runs = runs(quads);
    for (index, run) in runs.iter().enumerate() {
        for other in &runs[index + 1..] {
            let apart = run.y == other.y || (run.y - other.y).abs() >= 8;
            assert!(apart, "{run:?} over {other:?}");
        }
    }
}

fn menu(selected: usize, settings: Settings, size: (u32, u32)) -> (Vec<OverlayQuad>, Rect) {
    let mut costs = costs(Ok(1.11), Err("below_clock_resolution"));
    if let Some(line) = costs.display.as_mut() {
        line.values[1] = Some(Ok(cost(Ok(999.99), Ok(4.44))));
        line.values[3] = Some(Err("no_window"));
    }
    let view = MenuView {
        settings,
        costs: &costs,
        periods: &FramePeriods::default(),
        picture: Some(PICTURE),
        unlocked_gap: Some(FIFO_ONLY),
        rom: Some("eur AJRP"),
        model: Some("data/monster/m000b.nsbmd"),
        music: None,
    };
    let mut menu = EscMenu::default();
    for _ in 0..selected {
        menu.handle(Key::Down, settings);
    }
    let layout = MenuLayout::for_surface(size);
    let mut painter = Painter::new(FontAtlas::embedded());
    menu.draw(&mut painter, view, &layout);
    (painter.quads().to_vec(), layout.grid.panel)
}

#[test]
fn both_panels_fit_every_surface_from_240_by_160() {
    let widths = (SMALLEST.0..700).step_by(7);
    for size in widths.flat_map(|w| (SMALLEST.1..560).step_by(5).map(move |h| (w, h))) {
        let layouts = [MenuLayout::for_surface(size).grid, home::layout(size)];
        for grid in layouts {
            assert!(is_inside(grid.panel, size), "{size:?} {grid:?}");
            assert!(grid.scale >= 1);
        }
    }
}

#[test]
fn the_menu_reads_whole_at_240_by_160() {
    let settings = Settings::default();
    let (quads, panel) = menu(0, settings, SMALLEST);
    assert_readable(&quads, panel);
    for (start, expected) in [
        ("Settings", "Settings"),
        ("> Display", "> Display < Adaptive  >"),
        ("Volume", "Volume  < [========] 100% >"),
        ("ROM", "ROM  eur AJRP"),
        ("Model", "Model  < ..r/m000b.nsbmd >"),
        ("Music", "Music  < n/a (no rom)  >"),
        ("Display", "Display  CPU ms  GPU ms"),
        ("* Adaptive", "* Adaptive  1.11  n/a"),
        ("Classic DS", "Classic DS  999.99  4.44"),
        ("Split Screen", "Split Screen  not measured"),
        ("Dual Window", "Dual Window n/a (no window)"),
        ("CPU:", "CPU: scene encoding"),
        ("GPU:", "GPU: below clock resolution"),
        ("256x192,", "256x192, enlarged to 768x576"),
        ("Up/Down", "Up/Down row  Left/Right value"),
        ("Esc", "Esc close  Ctrl+O open a ROM"),
    ] {
        assert_eq!(line(&quads, start), expected, "{}", text(&quads));
    }
    let classic = settings.with(SettingChange::Display(DisplayMode::ClassicDs));
    let (quads, _) = menu(6, classic, SMALLEST);
    assert_eq!(line(&quads, "Display"), "Display < Classic DS  >");
    assert_eq!(line(&quads, "Up/Down"), "Up/Down row  Enter open a ROM");
    let unlocked = settings.with(SettingChange::Vsync(VsyncMode::Unlocked));
    let shaped = settings.with(SettingChange::Format(PictureFormat::Window));
    let (quads, panel) = menu(1, shaped, SMALLEST);
    assert_readable(&quads, panel);
    assert_eq!(line(&quads, "> Format"), "> Format  < Window  >");
    assert_eq!(line(&quads, "Shift"), "Shift+arrows set any x:y");
    let paced = settings.with(SettingChange::Vsync(VsyncMode::Auto));
    let (quads, panel) = menu(4, paced, SMALLEST);
    assert_readable(&quads, panel);
    assert_eq!(line(&quads, "> Max FPS"), "> Max FPS < Unlimited  >");
    assert_eq!(line(&quads, "Reached"), "Reached: not measured");
    assert_eq!(line(&quads, "VSync follows"), "VSync follows the screen");
    let (quads, panel) = menu(3, unlocked, SMALLEST);
    assert_readable(&quads, panel);
    assert_eq!(line(&quads, "> VSync"), "> VSync  < Unlocked n/a  >");
    assert_eq!(line(&quads, "* Unlocked"), "* Unlocked  n/a (fifo only)");
}

#[test]
fn the_home_panel_reads_whole_at_240_by_160() {
    let guide = "Open a Dragon Quest Monsters: Joker ROM file (.nds) to start \
                 Press Enter or Ctrl+O, or click, or drop the file on this window";
    for size in [SMALLEST, (320, 240), (1_280, 720)] {
        let grid = home::layout(size);
        let mut painter = Painter::new(FontAtlas::embedded());
        let view = HomeView {
            stage: RomStage::Refused("this is another game: ABCD"),
            loaded: false,
        };
        view.draw(&mut painter, &grid);
        assert_readable(painter.quads(), grid.panel);
        let shown = text(painter.quads()).replace('\n', " ");
        assert!(shown.contains(guide), "{size:?} {shown}");
        assert!(shown.contains("The file was not opened this is another game: ABCD"));
        assert!(shown.ends_with("Esc settings F3 diagnostics"), "{shown}");
    }
}
