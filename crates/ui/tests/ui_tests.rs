use playdqmj1_engine::diagnostics::CostTable;
use playdqmj1_engine::{
    DisplayMode, Key, PlatformReport, QualityPreset, Session, SettingChange, SettingKind, Settings,
    VsyncMode,
};
use playdqmj1_ui::{
    EscMenu, F3Chord, F3Shortcut, FontAtlas, Frontend, GLYPH_SIZE, MenuAction, MenuRow, Painter,
    UiEvent,
};

fn frontend() -> Frontend {
    Frontend::new(Session::new(0))
}

fn report() -> PlatformReport {
    PlatformReport {
        target: "native",
        cpu_scope: "tick_frame",
        gpu: None,
        surface: None,
        memory_bytes: None,
    }
}

#[test]
fn embedded_atlas_holds_ascii_latin_and_a_solid_cell() {
    let atlas = FontAtlas::embedded();
    let image = atlas.image();
    assert_eq!(image.width, 16 * GLYPH_SIZE);
    assert_eq!(image.height, 13 * GLYPH_SIZE);
    assert_eq!(image.coverage.len(), (image.width * image.height) as usize);
    let covered = |uv: playdqmj1_ui::GlyphUv| {
        let x0 = (uv.min[0] * image.width as f32) as u32;
        let y0 = (uv.min[1] * image.height as f32) as u32;
        (0..GLYPH_SIZE)
            .flat_map(|dy| (0..GLYPH_SIZE).map(move |dx| (dx, dy)))
            .filter(|(dx, dy)| image.coverage[((y0 + dy) * image.width + x0 + dx) as usize] > 0)
            .count()
    };
    assert_eq!(covered(atlas.glyph(' ')), 0);
    assert!(covered(atlas.glyph('A')) > 10);
    assert!(covered(atlas.glyph('\u{e9}')) > 5);
    assert_eq!(atlas.glyph('\u{3042}'), atlas.glyph('?'));
    let solid = atlas.solid();
    assert_eq!(solid.min, solid.max);
}

#[test]
fn painter_emits_two_triangles_per_visible_glyph_and_rect() {
    let mut painter = Painter::new(FontAtlas::embedded());
    painter.scale = 2.0;
    let width = painter.text(4.0, 4.0, "F3 ok", [255; 4]);
    assert!((width - 5.0 * 16.0).abs() < f32::EPSILON);
    assert_eq!(painter.vertices().len(), 4 * 6);
    painter.rect(
        playdqmj1_ui::Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        },
        [0, 0, 0, 128],
    );
    assert_eq!(painter.vertices().len(), 5 * 6);
    painter.clear();
    assert_eq!(painter.vertices().len(), 0);
}

#[test]
fn f3_alone_toggles_and_f3_chords_do_not() {
    let mut chord = F3Chord::default();
    chord.press();
    assert!(chord.release());
    chord.press();
    assert_eq!(
        chord.combine(Key::Letter(b'P')),
        Some(F3Shortcut::ToggleGraphs)
    );
    assert!(!chord.release());
    assert_eq!(chord.combine(Key::Letter(b'P')), None);
    chord.press();
    assert_eq!(chord.combine(Key::Letter(b'Z')), None);
    assert!(chord.release());
}

#[test]
fn frontend_routes_f3_shortcuts_and_draws_only_when_visible() {
    let mut ui = frontend();
    ui.session.log.push("boot");
    ui.build_overlay(None, (1280, 720));
    assert_eq!(ui.overlay().len(), 0);
    assert_eq!(ui.key_down(Key::F3), None);
    ui.key_up(Key::F3);
    assert!(ui.flags.visible);
    let snapshot = ui.session.snapshot(report());
    ui.build_overlay(Some(&snapshot), (1280, 720));
    let panel = ui.overlay().len();
    assert!(panel > 0);
    ui.key_down(Key::F3);
    assert_eq!(ui.key_down(Key::Letter(b'C')), Some(UiEvent::CopySnapshot));
    assert_eq!(ui.key_down(Key::Letter(b'P')), None);
    assert_eq!(ui.key_down(Key::Letter(b'D')), None);
    ui.key_up(Key::F3);
    assert!(ui.flags.visible);
    assert!(ui.flags.show_graphs);
    assert!(ui.session.log.is_empty());
    ui.session.advance(16.0, 1.0);
    ui.build_overlay(Some(&snapshot), (1280, 720));
    let with_graph = ui.overlay().len();
    ui.key_down(Key::F3);
    ui.key_down(Key::Letter(b'P'));
    ui.key_up(Key::F3);
    ui.build_overlay(Some(&snapshot), (1280, 720));
    assert!(ui.overlay().len() < with_graph);
    assert!(ui.overlay().len() < panel);
}

#[test]
fn esc_menu_cycles_settings_and_reports_each_change() {
    let mut ui = frontend();
    assert_eq!(ui.key_down(Key::Right), None);
    assert_eq!(ui.key_down(Key::Escape), None);
    assert!(ui.menu.open);
    assert_eq!(
        ui.key_down(Key::Right),
        Some(UiEvent::SettingChanged(SettingChange::Display(
            DisplayMode::ClassicDs
        )))
    );
    assert_eq!(ui.session.settings().display, DisplayMode::ClassicDs);
    assert_eq!(ui.key_down(Key::Down), None);
    assert_eq!(
        ui.key_down(Key::Left),
        Some(UiEvent::SettingChanged(SettingChange::Quality(
            QualityPreset::High
        )))
    );
    assert_eq!(ui.key_down(Key::Down), None);
    assert_eq!(
        ui.key_down(Key::Enter),
        Some(UiEvent::SettingChanged(SettingChange::Vsync(
            VsyncMode::Unlocked
        )))
    );
    assert_eq!(ui.key_down(Key::Down), None);
    assert_eq!(ui.menu.selected(), MenuRow::Model);
    assert_eq!(ui.key_down(Key::Right), None);
    assert_eq!(ui.session.model_index(), None);
    assert_eq!(ui.key_down(Key::Down), None);
    assert_eq!(ui.key_down(Key::Down), None);
    assert_eq!(ui.menu.selected(), MenuRow::Setting(SettingKind::Display));
    ui.build_overlay(None, (1280, 720));
    assert_ne!(ui.overlay().len(), 0);
    assert_eq!(ui.key_down(Key::Escape), None);
    assert!(!ui.menu.open);
}

#[test]
fn menu_wraps_both_directions() {
    let mut menu = EscMenu::default();
    let settings = Settings::default();
    assert_eq!(menu.handle(Key::Up, settings), None);
    assert_eq!(menu.selected(), MenuRow::Music);
    assert_eq!(
        menu.handle(Key::Left, settings),
        Some(MenuAction::Music { forward: false })
    );
    assert_eq!(menu.handle(Key::Up, settings), None);
    assert_eq!(menu.handle(Key::Up, settings), None);
    assert_eq!(menu.selected(), MenuRow::Setting(SettingKind::Vsync));
    assert_eq!(
        menu.handle(Key::Left, settings),
        Some(MenuAction::Setting(SettingChange::Vsync(
            VsyncMode::Unlocked
        )))
    );
    assert_eq!(
        settings.cycled(SettingKind::Display, false),
        SettingChange::Display(DisplayMode::DualWindow)
    );
}

#[test]
fn option_costs_follow_the_active_values_only() {
    let mut costs = CostTable::default();
    let mut settings = Settings::default();
    for _ in 0..10 {
        costs.record(&settings, 2.0, Some(1.0));
    }
    settings.apply(SettingChange::Quality(QualityPreset::Classic));
    costs.record(&settings, 4.0, None);
    let ultra = costs
        .get(SettingKind::Quality, "ultra")
        .map(|c| (c.frames, c.cpu_ms, c.gpu_ms));
    assert_eq!(ultra, Some((10, 2.0, Some(1.0))));
    let classic = costs
        .get(SettingKind::Quality, "classic")
        .map(|c| (c.frames, c.cpu_ms, c.gpu_ms));
    assert_eq!(classic, Some((1, 4.0, None)));
    assert_eq!(costs.get(SettingKind::Quality, "high"), None);
    let adaptive = costs
        .get(SettingKind::Display, "adaptive")
        .map(|c| c.frames);
    assert_eq!(adaptive, Some(11));
}
