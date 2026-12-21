use playdqmj1_engine::diagnostics::{CostConditions, CostTable, FrameCost};
use playdqmj1_engine::{
    DisplayMode, FrameStats, Key, PlatformReport, QualityPreset, Session, SettingChange,
    SettingKind, Settings, VsyncMode,
};
use playdqmj1_gfx::overlay::{OverlayQuad, changed_range};
use playdqmj1_ui::{
    EscMenu, F3Chord, F3Shortcut, FontAtlas, FrameTiming, Frontend, GLYPH_SIZE, MenuAction,
    MenuLayout, MenuRow, MenuView, Painter, UiEvent,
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
    let covered = |texels: playdqmj1_ui::GlyphTexels| {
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
        playdqmj1_ui::Rect {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
        },
        [0, 0, 0, 128],
    );
    assert_eq!(painter.quads().len(), 5);
    painter.clear();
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
    painter.clear();
    painter.print((0, 0), 80, [255; 4], format_args!("steady 23"));
    assert_eq!(changed_range(&before, painter.quads()), Some(6..8));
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

const SURFACES: [(u32, u32); 5] = [
    (320, 480),
    (1080, 2340),
    (1280, 720),
    (1920, 1080),
    (3840, 2160),
];

fn bounds(quads: &[OverlayQuad]) -> [i32; 4] {
    quads
        .iter()
        .fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |edges, quad| {
            let [x, y, width, height] = quad.rect.map(i32::from);
            [
                edges[0].min(x),
                edges[1].min(y),
                edges[2].max(x + width),
                edges[3].max(y + height),
            ]
        })
}

fn measured_costs(cpu_ms: f32, gpu_ms: Option<f32>) -> CostTable {
    let mut costs = CostTable::default();
    for frame_index in 0..100 {
        let frame = FrameCost {
            frame_index,
            dt_ms: 20.0,
            cpu_ms,
            gpu_ms: gpu_ms.map(|ms| ms - frame_index as f32 / 1000.0),
        };
        costs.record(Settings::default(), CostConditions::default(), frame);
    }
    assert!(costs.get(Settings::default()).is_some());
    costs
}

fn assert_menu_bounds(menu: &EscMenu, view: MenuView<'_>, size: (u32, u32)) {
    let layout = MenuLayout::for_surface(size);
    let panel = layout.panel;
    let mut painter = Painter::new(FontAtlas::embedded());
    menu.draw(&mut painter, view, &layout);
    let edges = [
        panel.x,
        panel.y,
        panel.x + panel.width,
        panel.y + panel.height,
    ];
    assert_eq!(bounds(painter.quads()), edges, "{size:?} {menu:?} {view:?}");
    assert!(edges[0] >= 0 && edges[1] >= 0, "{size:?}");
    assert!(
        edges[2] <= size.0.cast_signed() && edges[3] <= size.1.cast_signed(),
        "{size:?} {edges:?}"
    );
}

#[test]
fn menu_panel_is_identical_for_every_selection_value_cost_and_name() {
    let measured = measured_costs(999.99, Some(999.99));
    let partial = measured_costs(0.01, None);
    let long = "data/monster/".repeat(20);
    for size in SURFACES {
        for costs in [&CostTable::default(), &measured, &partial] {
            for name in [None, Some("m"), Some(long.as_str())] {
                let mut menu = EscMenu::default();
                for _ in 0..5 {
                    for display in DisplayMode::ALL {
                        for quality in QualityPreset::ALL {
                            let view = MenuView {
                                settings: Settings {
                                    display,
                                    quality,
                                    vsync: VsyncMode::Unlocked,
                                },
                                costs,
                                model: name,
                                music: name,
                            };
                            assert_menu_bounds(&menu, view, size);
                        }
                    }
                    menu.handle(Key::Down, Settings::default());
                }
            }
        }
    }
}

#[test]
fn menu_keeps_the_end_of_long_names_and_every_label_whole() {
    let layout = MenuLayout::for_surface((320, 480));
    let costs = CostTable::default();
    let view = |model| MenuView {
        settings: Settings::default(),
        costs: &costs,
        model: Some(model),
        music: None,
    };
    let glyphs = |model| {
        let mut painter = Painter::new(FontAtlas::embedded());
        EscMenu::default().draw(&mut painter, view(model), &layout);
        painter.quads().to_vec()
    };
    let long = format!("{}/m000b.nsbmd", "directory".repeat(9));
    let clipped = format!("..{}", &long[long.len() - (layout.value_columns - 2)..]);
    assert_eq!(glyphs(&long), glyphs(&clipped));
    for display in DisplayMode::ALL {
        assert!(display.label().len() < layout.value_columns.min(19));
    }
}

#[test]
fn costs_are_measured_only_while_the_menu_is_open() {
    let mut ui = frontend();
    let timing = FrameTiming {
        dt_ms: 20.0,
        cpu_ms: 2.0,
    };
    let run = |ui: &mut Frontend, frames: u32| {
        for _ in 0..frames {
            ui.begin_frame(timing, (1280, 720), report);
            ui.end_frame(timing, (1280, 720), FrameStats::default(), Ok(1.0));
        }
    };
    run(&mut ui, 100);
    let settings = *ui.session.settings();
    assert_eq!(ui.session.costs.get(settings), None);
    ui.key_down(Key::Escape);
    run(&mut ui, 30);
    assert_eq!(ui.session.costs.get(settings), None);
    run(&mut ui, 1);
    let cost = ui.session.costs.get(settings).map(|c| (c.frames, c.cpu_ms));
    assert_eq!(cost, Some((1, 2.0)));
}
