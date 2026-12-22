use playdqmj1_engine::diagnostics::{
    Costs, EventLog, FramePeriods, LineCosts, Metric, ModelStats, OptionCost,
};
use playdqmj1_engine::{
    DisplayMode, DrawnPicture, FrameLimit, Key, KeyPress, MasterVolume, PictureFormat,
    PlatformReport, QualityPreset, Ratio, RenderedFrame, Session, SettingChange, SettingKind,
    Settings, VsyncMode,
};
use playdqmj1_gfx::overlay::{OverlayQuad, changed_range};
use playdqmj1_ui::f3_panel::draw_panel;
use playdqmj1_ui::palette::MUTED;
use playdqmj1_ui::{
    BANNER_MS, ChartsLayout, EscMenu, F3Chord, F3Shortcut, FontAtlas, FrameTiming, Frontend,
    MenuAction, MenuLayout, MenuRow, MenuView, Painter, UiEvent,
};

fn cartridge() -> Vec<u8> {
    let mut rom = vec![0; 0x209];
    for (offset, bytes) in [
        (0x00C, &b"AJRP"[..]),
        (0x040, &[0x00, 0x02, 0x00, 0x00, 0x09]),
        (0x15C, &[0x55, 0xE1, 0xD8, 0xDC]),
        (0x200, &[0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01]),
    ] {
        rom[offset..offset + bytes.len()].copy_from_slice(bytes);
    }
    rom
}

fn insert(ui: &mut Frontend) {
    let loaded = ui.session.load_rom(Box::new(cartridge()));
    assert!(loaded.is_ok(), "{loaded:?}");
    assert!(ui.session.finish_loading());
}

fn frontend() -> Frontend {
    let mut ui = Frontend::new(Session::new(0));
    insert(&mut ui);
    ui.session.log.clear();
    ui
}

#[test]
fn escape_opens_the_menu_at_once_when_the_page_explains_the_refusal() {
    for (mut ui, opened) in [
        (Frontend::new(Session::new(0)), false),
        (Frontend::in_page(Session::new(0)), true),
    ] {
        insert(&mut ui);
        ui.session.refuse_rom("not a regular file (x)");
        ui.key_down(Key::Escape);
        assert_eq!(ui.menu.open, opened);
    }
}

fn report() -> PlatformReport {
    PlatformReport::new("native", "tick_frame")
}

const fn timing(dt_ms: f32, cpu_ms: f32) -> FrameTiming {
    FrameTiming {
        dt_ms,
        cpu_ms,
        acquire_ms: None,
    }
}

const TIMING: FrameTiming = timing(20.0, 2.0);

fn rendered(gpu_ms: f32) -> RenderedFrame {
    RenderedFrame {
        gpu_ms: Ok(gpu_ms),
        ..RenderedFrame::default()
    }
}

fn draw(ui: &mut Frontend) {
    ui.begin_frame(TIMING, (1280, 720), report);
}

fn press_f3(ui: &mut Frontend, chord: Option<Key>) {
    ui.key_down(Key::F3);
    if let Some(key) = chord {
        ui.key_down(key);
    }
    ui.key_up(Key::F3);
}

fn run_frames(ui: &mut Frontend, hz: u32, frames: u32) -> u32 {
    let timing = timing(1000.0 / hz as f32, 1.0);
    let mut reports = 0;
    for _ in 0..frames {
        ui.begin_frame(timing, (1280, 720), || {
            reports += 1;
            report()
        });
        ui.end_frame((1280, 720), rendered(0.5));
    }
    reports
}

#[test]
fn a_closed_overlay_collects_nothing_but_the_history() {
    let mut ui = frontend();
    assert_eq!(run_frames(&mut ui, 60, 1_000), 0);
    assert_eq!(ui.overlay().len(), 0);
    let mut columns = Vec::new();
    ui.session.history.columns(Metric::Cpu, 1, &mut columns);
    assert!(columns.iter().all(|bucket| bucket.count > 0));
    press_f3(&mut ui, None);
    assert_eq!(run_frames(&mut ui, 60, 1), 1);
    press_f3(&mut ui, None);
    assert_eq!(run_frames(&mut ui, 60, 1_000), 0);
    assert_eq!(ui.overlay().len(), 0);
}

#[test]
fn open_text_is_rebuilt_five_times_per_second_in_the_same_buffer() {
    for hz in [60, 144, 240, 1_000] {
        let mut ui = frontend();
        press_f3(&mut ui, None);
        run_frames(&mut ui, hz, 12 * hz);
        let buffer = ui.overlay().as_ptr();
        let reports = run_frames(&mut ui, hz, 10 * hz);
        assert!((40..=51).contains(&reports), "{hz} Hz {reports}");
        assert_eq!(ui.overlay().as_ptr(), buffer, "{hz} Hz");
    }
}

#[test]
fn charts_move_between_two_text_refreshes_without_touching_the_text() {
    let mut ui = frontend();
    press_f3(&mut ui, None);
    for dt_ms in [20.0, 90.0, 20.0, 40.0] {
        ui.begin_frame(timing(dt_ms, 1.0), (1280, 720), report);
    }
    let before = ui.overlay().to_vec();
    ui.begin_frame(timing(36.0, 9.0), (1280, 720), report);
    let top = ChartsLayout::for_surface((1280, 720), 1).top;
    let changed = changed_range(&before, ui.overlay()).map_or(0, |range| range.start);
    let text = before
        .iter()
        .take_while(|quad| i32::from(quad.rect[1]) < top)
        .count();
    assert!(text > 100);
    assert!((text..before.len()).contains(&changed), "{changed} {text}");
}

#[test]
fn the_panel_text_stays_inside_its_space_on_every_surface() {
    let session = Session::new(0);
    let mut snapshot = session.snapshot(report());
    snapshot.model = Ok(ModelStats {
        path: "data/monster/".repeat(20),
        triangles: u32::MAX,
        textures: u32::MAX,
        camera_target: [0.0; 3],
        ignored_commands: u32::MAX,
        textures_missing: u32::MAX,
        textures_failed: u32::MAX,
    });
    let mut log = EventLog::default();
    for line in 0..20 {
        log.push(format!("line {line} {}", "error ".repeat(40)));
    }
    for (width, height) in [(320, 144), (656, 396), (1080, 1600)] {
        let mut painter = Painter::new(FontAtlas::embedded());
        let mut scratch = String::new();
        draw_panel(&mut painter, &mut scratch, &snapshot, &log, (width, height));
        let edges = bounds(painter.quads());
        assert!(edges[0] >= 0 && edges[1] >= 0, "{edges:?}");
        assert!(edges[2] <= width && edges[3] <= height, "{edges:?}");
    }
}

#[test]
fn the_last_message_shows_for_five_seconds_without_f3() {
    let mut ui = frontend();
    assert_eq!(run_frames(&mut ui, 60, 10), 0);
    assert_eq!(ui.overlay().len(), 0);
    ui.session.log.push("surface lost");
    assert_eq!(run_frames(&mut ui, 60, 1), 0);
    let banner = ui.overlay().to_vec();
    assert_eq!(banner.len(), 1 + "surfacelost".len());
    ui.session.log.push("model index 7 out of range");
    run_frames(&mut ui, 60, 1);
    assert_ne!(ui.overlay(), banner);
    let frames = (BANNER_MS / 1000.0) as u32 * 60;
    run_frames(&mut ui, 60, frames - 2);
    assert_ne!(ui.overlay().len(), 0);
    run_frames(&mut ui, 60, 4);
    assert_eq!(ui.overlay().len(), 0);
}

#[test]
fn a_message_on_every_frame_does_not_speed_up_the_open_panel() {
    let mut ui = frontend();
    press_f3(&mut ui, None);
    let mut reports = 0;
    for _ in 0..600 {
        ui.session.log.push("surface validation error");
        reports += run_frames(&mut ui, 60, 1);
    }
    assert!((40..=51).contains(&reports), "{reports}");
}

#[test]
fn an_open_panel_or_a_cleared_log_hides_the_banner() {
    let mut ui = frontend();
    ui.session.log.push("surface lost");
    draw(&mut ui);
    assert_ne!(ui.overlay().len(), 0);
    press_f3(&mut ui, Some(Key::Letter(b'D')));
    draw(&mut ui);
    assert_eq!(ui.overlay().len(), 0);
    ui.session.log.push("x".repeat(500));
    draw(&mut ui);
    let width = ChartsLayout::for_surface((1280, 720), 1).width;
    assert_eq!(bounds(ui.overlay())[2], width);
    ui.key_down(Key::Escape);
    draw(&mut ui);
    let with_menu = ui.overlay().len();
    ui.session.log.clear();
    draw(&mut ui);
    assert!(ui.overlay().len() < with_menu);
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

fn logged_glyphs(ui: &Frontend) -> usize {
    let separator = FontAtlas::glyph('|');
    let top = ChartsLayout::for_surface((1280, 720), 1).top;
    let panel = ui.overlay().iter().filter(|q| i32::from(q.rect[1]) < top);
    let muted = panel.filter(|quad| quad.color == MUTED);
    muted.filter(|quad| quad.texels != separator).count()
}

#[test]
fn frontend_routes_f3_shortcuts_and_draws_only_when_visible() {
    let mut ui = frontend();
    draw(&mut ui);
    assert_eq!(ui.overlay().len(), 0);
    ui.session.log.push("boot");
    assert_eq!(ui.key_down(Key::F3), None);
    ui.key_up(Key::F3);
    assert!(ui.flags.visible);
    draw(&mut ui);
    assert_eq!(logged_glyphs(&ui), "boot".len());
    ui.key_down(Key::F3);
    assert_eq!(ui.key_down(Key::Letter(b'C')), Some(UiEvent::CopySnapshot));
    assert_eq!(ui.key_down(Key::Letter(b'D')), None);
    ui.key_up(Key::F3);
    assert!(ui.flags.visible);
    assert!(ui.flags.show_graphs);
    assert!(ui.session.log.is_empty());
    draw(&mut ui);
    let with_graph = ui.overlay().len();
    ui.key_down(Key::F3);
    ui.key_down(Key::Letter(b'P'));
    ui.key_up(Key::F3);
    draw(&mut ui);
    assert!(ui.overlay().len() < with_graph);
    assert_eq!(logged_glyphs(&ui), 0);
}

fn volume_id(event: UiEvent) -> String {
    match event {
        UiEvent::SettingChanged(change) if change.kind() == SettingKind::Volume => {
            change.value_id().to_string()
        }
        _ => String::from("another event"),
    }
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
    assert_eq!(ui.menu.selected(), MenuRow::Setting(SettingKind::Format));
    assert_eq!(
        ui.key_down(Key::Right),
        Some(UiEvent::SettingChanged(SettingChange::Format(
            PictureFormat::Window
        )))
    );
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
            VsyncMode::Auto
        )))
    );
    assert_eq!(ui.key_down(Key::Down), None);
    assert_eq!(
        ui.key_down(Key::Right),
        Some(UiEvent::SettingChanged(SettingChange::Limit(
            FrameLimit::DsNative
        )))
    );
    assert_eq!(ui.key_down(Key::Down), None);
    assert_eq!(ui.key_down(Key::Left).map(volume_id).as_deref(), Some("95"));
    assert_eq!(
        ui.key_down(Key::Right).map(volume_id).as_deref(),
        Some("100")
    );
    assert_eq!(ui.key_down(Key::Down), None);
    assert_eq!(ui.menu.selected(), MenuRow::Rom);
    assert_eq!(ui.key_down(Key::Right), None);
    assert_eq!(ui.key_down(Key::Enter), Some(UiEvent::OpenRom));
    assert_eq!(ui.key_down(Key::Down), None);
    assert_eq!(ui.menu.selected(), MenuRow::Model);
    assert_eq!(ui.key_down(Key::Right), None);
    assert_eq!(ui.session.model_index(), None);
    assert_eq!(ui.key_down(Key::Down), None);
    assert_eq!(ui.key_down(Key::Down), None);
    assert_eq!(ui.menu.selected(), MenuRow::Setting(SettingKind::Display));
    draw(&mut ui);
    assert_ne!(ui.overlay().len(), 0);
    assert_eq!(ui.key_down(Key::Escape), None);
    assert!(!ui.menu.open);
}

#[test]
fn shift_and_an_arrow_set_any_format_without_leaving_the_row() {
    let settings = Settings::default();
    let mut menu = EscMenu::default();
    let press = |key, shift| KeyPress {
        shift,
        ..KeyPress::from(key)
    };
    assert_eq!(menu.handle(press(Key::Down, true), settings), None);
    assert_eq!(menu.selected(), MenuRow::Setting(SettingKind::Format));
    let mut shaped = settings;
    for (key, expected) in [
        (Key::Right, "5:3"),
        (Key::Up, "5:4"),
        (Key::Left, "4:4"),
        (Key::Down, "4:3"),
    ] {
        let action = menu.handle(press(key, true), shaped);
        let Some(MenuAction::Setting(change)) = action else {
            panic!("{key:?} {action:?}");
        };
        shaped.apply(change);
        assert_eq!(shaped.format.id().to_string(), expected);
        assert_eq!(menu.selected(), MenuRow::Setting(SettingKind::Format));
    }
    assert_eq!(menu.handle(press(Key::Down, false), shaped), None);
    assert_eq!(menu.selected(), MenuRow::Setting(SettingKind::Quality));
    for _ in 0..2 {
        assert_eq!(menu.handle(Key::Down, shaped), None);
    }
    let sixty = FrameLimit::from_id("60").map(SettingChange::Limit);
    let limited = sixty.map_or(shaped, |change| shaped.with(change));
    for (key, expected) in [
        (Key::Right, "61"),
        (Key::Left, "59"),
        (Key::Up, "70"),
        (Key::Down, "50"),
    ] {
        let expected = FrameLimit::from_id(expected).map(SettingChange::Limit);
        let action = menu.handle(press(key, true), limited);
        assert_eq!(action, expected.map(MenuAction::Setting), "{key:?}");
    }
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
    assert_eq!(menu.selected(), MenuRow::Rom);
    assert_eq!(menu.handle(Key::Up, settings), None);
    assert_eq!(menu.selected(), MenuRow::Setting(SettingKind::Volume));
    assert_eq!(menu.handle(Key::Up, settings), None);
    assert_eq!(menu.selected(), MenuRow::Setting(SettingKind::Limit));
    assert_eq!(menu.handle(Key::Up, settings), None);
    assert_eq!(menu.selected(), MenuRow::Setting(SettingKind::Vsync));
    assert_eq!(
        menu.handle(Key::Left, settings),
        Some(MenuAction::Setting(SettingChange::Vsync(VsyncMode::Auto)))
    );
    assert_eq!(
        settings.cycled(SettingKind::Display, false),
        SettingChange::Display(DisplayMode::DualWindow)
    );
}

const SURFACES: [(u32, u32); 7] = [
    (240, 160),
    (300, 200),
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

const PICTURE: DrawnPicture = DrawnPicture {
    drawn: (3_840, 2_160),
    samples: 4,
    shown: (1_920, 1_080),
};

fn measured_costs(cpu_ms: f32, gpu_ms: Option<f32>) -> Costs {
    let cost = OptionCost {
        cpu_ms: Ok(cpu_ms),
        gpu_ms: gpu_ms.ok_or("pending"),
        picture: PICTURE,
    };
    let line = LineCosts {
        values: [
            Some(Ok(cost)),
            Some(Ok(cost)),
            Some(Ok(cost)),
            Some(Err("no_window")),
        ],
        supersampling_gap: Some("picture_too_large"),
    };
    Costs {
        display: Some(line),
        quality: Some(line),
    }
}

const VOLUMES: [MasterVolume; 3] = [MasterVolume::MUTE, HALF_VOLUME, MasterVolume::FULL];
const HALF_VOLUME: MasterVolume = match MasterVolume::from_step(10) {
    Some(volume) => volume,
    None => MasterVolume::MUTE,
};

fn assert_menu_bounds(menu: &EscMenu, view: MenuView<'_>, size: (u32, u32)) {
    let layout = MenuLayout::for_surface(size);
    let panel = layout.grid.panel;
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
    let periods = FramePeriods::default();
    let long = "data/monster/".repeat(20);
    let widest = Ratio::new(99, 98).map_or(PictureFormat::Window, PictureFormat::Fixed);
    let formats = [PictureFormat::Auto, PictureFormat::Window, widest];
    for size in SURFACES {
        for costs in [&Costs::default(), &measured, &partial] {
            for name in [None, Some("m"), Some(long.as_str())] {
                let mut menu = EscMenu::default();
                for _ in 0..9 {
                    for display in DisplayMode::ALL {
                        let looks = QualityPreset::ALL.into_iter().zip(formats);
                        for ((quality, format), volume) in looks.zip(VOLUMES) {
                            let view = MenuView {
                                settings: Settings {
                                    display,
                                    format,
                                    quality,
                                    vsync: VsyncMode::Unlocked,
                                    limit: FrameLimit::DsNative,
                                    volume,
                                },
                                costs,
                                periods: &periods,
                                picture: Some(PICTURE),
                                unlocked_gap: None,
                                rom: name,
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
fn the_volume_bar_fills_with_the_volume_and_stops_before_the_arrow() {
    const VOLUME_LINE: usize = 6;
    const VALUE_COLUMN: usize = 12;
    let costs = Costs::default();
    let periods = FramePeriods::default();
    for size in SURFACES {
        let layout = MenuLayout::for_surface(size);
        let (arrow, top) = layout
            .grid
            .cell(VOLUME_LINE, VALUE_COLUMN + layout.value_columns + 1);
        let glyphs = |volume| {
            let mut painter = Painter::new(FontAtlas::embedded());
            let view = MenuView {
                settings: Settings::default().with(SettingChange::Volume(volume)),
                costs: &costs,
                periods: &periods,
                picture: None,
                unlocked_gap: None,
                rom: None,
                model: None,
                music: None,
            };
            EscMenu::default().draw(&mut painter, view, &layout);
            let row = painter.quads().iter().copied();
            row.filter(|quad| i32::from(quad.rect[1]) == top)
                .collect::<Vec<OverlayQuad>>()
        };
        let rows = VOLUMES.map(glyphs);
        for row in &rows {
            let beyond = row.iter().filter(|q| i32::from(q.rect[0]) >= arrow - 1);
            assert_eq!(beyond.count(), 1, "{size:?}");
        }
        assert_ne!(rows[0], rows[1], "{size:?}");
        assert_ne!(rows[1], rows[2], "{size:?}");
    }
}

#[test]
fn menu_keeps_the_end_of_long_names_and_every_label_whole() {
    let layout = MenuLayout::for_surface((320, 480));
    let costs = Costs::default();
    let periods = FramePeriods::default();
    let view = |model| MenuView {
        settings: Settings::default(),
        costs: &costs,
        periods: &periods,
        picture: None,
        unlocked_gap: None,
        rom: None,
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
