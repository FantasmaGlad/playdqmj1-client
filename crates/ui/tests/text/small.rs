use playdqmj1_engine::diagnostics::FramePeriods;
use playdqmj1_engine::{
    DisplayMode, FIFO_ONLY, Key, PictureFormat, Resolution, ResolutionReport, RomStage, Scale,
    SettingChange, Settings, VsyncMode,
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

fn refused_doubles() -> ResolutionReport {
    let mut report = ResolutionReport {
        scale: Ok(Scale::Whole),
        target_ms: Err("not_reported"),
        ..ResolutionReport::default()
    };
    report.gpu_ms[Scale::Whole.index()] = Some(999.99);
    report.gaps[Scale::Double.index()] = Some("too_large");
    report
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
        resolution: &refused_doubles(),
        rate: Ok(2_000.0),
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
        ("Settings", "Settings  [^] 1-9 of 10  [v]"),
        ("> Display", "> Display < Adaptive  >"),
        ("Volume", "Volume  < [========] 100% >"),
        ("ROM", "ROM  eur AJRP"),
        ("Model", "Model  < ..r/m000b.nsbmd >"),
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
    let (quads, _) = menu(7, classic, SMALLEST);
    assert_eq!(line(&quads, "Display"), "Display < Classic DS  >");
    assert_eq!(line(&quads, "Up/Down"), "Up/Down row  Enter open a ROM");
    let unlocked = settings.with(SettingChange::Vsync(VsyncMode::Unlocked));
    let shaped = settings.with(SettingChange::Format(PictureFormat::Window));
    let (quads, panel) = menu(1, shaped, SMALLEST);
    assert_readable(&quads, panel);
    assert_eq!(line(&quads, "> Format"), "> Format  < Window  >");
    assert_eq!(line(&quads, "Shift"), "Shift+arrows set any x:y");
    let paced = settings.with(SettingChange::Vsync(VsyncMode::Auto));
    let (quads, panel) = menu(5, paced, SMALLEST);
    assert_readable(&quads, panel);
    assert_eq!(line(&quads, "> Max FPS"), "> Max FPS < Unlimited  >");
    assert_eq!(line(&quads, "Reached"), "Reached: 2000.00 FPS");
    assert_eq!(line(&quads, "VSync follows"), "VSync follows the screen");
    let (quads, panel) = menu(4, unlocked, SMALLEST);
    assert_readable(&quads, panel);
    assert_eq!(line(&quads, "> VSync"), "> VSync  < Unlocked n/a  >");
    assert_eq!(line(&quads, "* Unlocked"), "* Unlocked  n/a (fifo only)");
}

#[test]
fn the_rows_scroll_and_the_resolution_reads_whole_at_240_by_160() {
    let settings = Settings::default();
    let rows = [
        "Display", "Format", "Quality", "Render", "VSync", "Max FPS", "Volume", "ROM", "Model",
        "Music",
    ];
    for (selected, row) in rows.into_iter().enumerate() {
        let (quads, panel) = menu(selected, settings, SMALLEST);
        assert_readable(&quads, panel);
        let shown = line(&quads, &format!("> {row}"));
        assert!(shown.starts_with(&format!("> {row}")), "{}", text(&quads));
    }
    let (quads, _) = menu(9, settings, SMALLEST);
    assert_eq!(line(&quads, "Settings"), "Settings  [^] 2-10 of 10 [v]");
    assert_eq!(line(&quads, "> Music"), "> Music  < n/a (no rom)  >");
    assert_eq!(line(&quads, "Format"), "Format  < Auto  >");
    let double = settings.with(SettingChange::Resolution(Resolution::Fixed(Scale::Double)));
    let (quads, panel) = menu(3, double, SMALLEST);
    assert_readable(&quads, panel);
    for (start, expected) in [
        ("> Render", "> Render  < 200% n/a  >"),
        ("* 200%", "* 200% n/a (too large)"),
        ("100%", "100%  999.99"),
        ("Menus", "Menus keep the screen size"),
    ] {
        assert_eq!(line(&quads, start), expected, "{}", text(&quads));
    }
    let (quads, panel) = menu(3, settings, SMALLEST);
    assert_readable(&quads, panel);
    let aim = "Auto at 100%: not reported";
    assert_eq!(line(&quads, "Auto at"), aim, "{}", text(&quads));
    let (quads, _) = menu(3, settings, (320, 240));
    assert_eq!(line(&quads, "Settings"), "Settings  [^] 1-5 of 10  [v]");
    let (quads, _) = menu(3, settings, (320, 480));
    assert_eq!(line(&quads, "Settings"), "Settings");
}

#[test]
fn the_home_panel_reads_whole_and_names_the_drop_only_where_it_works() {
    let start = "Open a Dragon Quest Monsters: Joker ROM file (.nds) to start \
                 Press Enter or Ctrl+O, or click";
    let drops = ", or drop the file on this window";
    let sizes = [SMALLEST, (320, 240), (1_280, 720)];
    for (size, takes_drops) in sizes.into_iter().flat_map(|s| [(s, true), (s, false)]) {
        let grid = home::layout(size);
        let mut painter = Painter::new(FontAtlas::embedded());
        let view = HomeView {
            stage: RomStage::Refused("this is another game: ABCD"),
            loaded: false,
            takes_drops,
        };
        view.draw(&mut painter, &grid);
        assert_readable(painter.quads(), grid.panel);
        let shown = text(painter.quads()).replace('\n', " ");
        assert!(shown.contains(start), "{size:?} {shown}");
        assert_eq!(shown.contains(drops), takes_drops, "{size:?} {shown}");
        assert!(shown.contains("The file was not opened this is another game: ABCD"));
        assert!(shown.ends_with("Esc settings F3 diagnostics"), "{shown}");
    }
}
