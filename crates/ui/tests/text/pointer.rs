use playdqmj1_engine::diagnostics::{Costs, FramePeriods};
use playdqmj1_engine::{
    FIFO_ONLY, FrameLimit, Key, PictureFormat, PlatformReport, QualityPreset, Resolution,
    ResolutionReport, Scale, Session, SettingChange, SettingKind, Settings,
};
use playdqmj1_ui::painter::pixels;
use playdqmj1_ui::palette::HOVER;
use playdqmj1_ui::{
    EscMenu, FrameTiming, Frontend, MenuLayout, MenuRow, MenuTarget, MenuView, Rect, UiEvent, Zone,
};

use crate::reader::{line, runs};

const WINDOW: (u32, u32) = (1_280, 720);
const SMALLEST: (u32, u32) = (320, 240);
const ROWS: usize = 10;

fn view<'a>(
    settings: Settings,
    resolution: &'a ResolutionReport,
    (costs, periods): &'a (Costs, FramePeriods),
) -> MenuView<'a> {
    MenuView {
        settings,
        costs,
        periods,
        resolution,
        rate: Ok(60.0),
        picture: None,
        unlocked_gap: None,
        rom: None,
        model: None,
        music: None,
    }
}

fn overlap(one: Rect, other: Rect) -> bool {
    let apart = one.x + one.width <= other.x
        || other.x + other.width <= one.x
        || one.y + one.height <= other.y
        || other.y + other.height <= one.y;
    !apart
}

#[test]
fn every_zone_is_24_pixels_wide_at_the_scale_of_the_window_and_touches_no_other() {
    let measures = (Costs::default(), FramePeriods::default());
    let report = ResolutionReport::default();
    let sizes = [
        SMALLEST,
        (640, 240),
        (320, 568),
        (390, 844),
        (640, 480),
        (844, 390),
        WINDOW,
        (1_920, 1_080),
        (3_840, 2_160),
    ];
    for (size, quarters) in sizes
        .into_iter()
        .flat_map(|s| [4, 5, 6, 8, 12].map(|q| (s, q)))
    {
        let size = (size.0 * quarters / 4, size.1 * quarters / 4);
        let least = (24 * quarters / 4).cast_signed();
        let layout = MenuLayout::with_targets(size, least);
        for index in 0..ROWS {
            let mut menu = EscMenu::default();
            menu.select(index);
            let view = view(Settings::default(), &report, &measures);
            let zones = menu.zones(view, &layout);
            for (position, (target, zone)) in zones.iter().enumerate() {
                let shown = format!("{size:?} {least} {target:?} {zone:?}");
                assert!(zone.width >= least && zone.height >= least, "{shown}");
                let panel = layout.grid.panel;
                assert!(zone.x >= panel.x && zone.y >= panel.y, "{shown}");
                assert!(zone.x + zone.width <= panel.x + panel.width, "{shown}");
                assert!(zone.y + zone.height <= panel.y + panel.height, "{shown}");
                for (_, other) in &zones[position + 1..] {
                    assert!(!overlap(*zone, *other), "{shown} {other:?}");
                }
            }
        }
    }
}

struct Mouse {
    ui: Frontend,
    size: (u32, u32),
}

impl Mouse {
    fn new(size: (u32, u32)) -> Self {
        let mut ui = Frontend::new(Session::new(0));
        ui.key_down(Key::Escape);
        let mut mouse = Self { ui, size };
        mouse.draw();
        mouse
    }

    fn draw(&mut self) {
        let timing = FrameTiming {
            dt_ms: 20.0,
            cpu_ms: 1.0,
            acquire_ms: None,
        };
        let report = || PlatformReport {
            unlocked_mode: Ok("mailbox"),
            ..PlatformReport::new("native", "tick_frame")
        };
        self.ui.begin_frame(timing, self.size, report);
    }

    fn zones(&self) -> Vec<Zone> {
        let measures = (Costs::default(), FramePeriods::default());
        let session = &self.ui.session;
        let view = view(*session.settings(), &session.resolution, &measures);
        self.ui
            .menu
            .zones(view, &MenuLayout::for_surface(self.size))
    }

    fn click(&mut self, wanted: MenuTarget) -> Option<UiEvent> {
        let mut zones = self.zones().into_iter();
        let zone = zones.find(|(target, _)| *target == wanted);
        let (_, zone) = zone.unwrap_or_else(|| unreachable!("{wanted:?} is not shown"));
        let corners = [
            (zone.x, zone.y),
            (zone.x + zone.width - 1, zone.y + zone.height - 1),
        ];
        let settings = *self.ui.session.settings();
        for corner in corners {
            self.ui.pointer_moved(Some(corner));
            self.draw();
            assert_eq!(*self.ui.session.settings(), settings);
        }
        let event = self.ui.pointer_down();
        self.draw();
        event
    }

    fn select(&mut self, index: usize) {
        for _ in 0..ROWS {
            let rows = self
                .zones()
                .into_iter()
                .filter_map(|(target, _)| match target {
                    MenuTarget::Row(row) => Some(row),
                    _ => None,
                });
            let last = rows.clone().max().unwrap_or(0);
            if rows.into_iter().any(|row| row == index) {
                assert_eq!(self.click(MenuTarget::Row(index)), None);
                assert_eq!(self.ui.menu.index(), index);
                return;
            }
            let down = index > last;
            assert_eq!(self.click(MenuTarget::Scroll { down }), None);
        }
        unreachable!("row {index} is never reached");
    }

    fn aimed(&self) -> Option<MenuTarget> {
        let pointer = self.ui.menu.pointer?;
        let mut zones = self.zones().into_iter();
        zones.find_map(|(target, zone)| zone.contains(pointer).then_some(target))
    }

    fn click_text(&mut self, wanted: &str) -> Option<UiEvent> {
        let runs = runs(self.ui.overlay());
        let found = runs
            .iter()
            .find_map(|run| Some((run, run.text.find(wanted)?)));
        let (run, column) = found.unwrap_or_else(|| unreachable!("{wanted} is not written"));
        let advance = (run.right - run.x) / pixels(run.text.len());
        let half = pixels(column * 2 + wanted.len()) * advance / 2;
        let middle = (run.x + half, run.y + 4);
        self.ui.pointer_moved(Some(middle));
        let event = self.ui.pointer_down();
        self.draw();
        event
    }
}

#[test]
fn every_row_is_reached_by_clicks_alone_in_the_smallest_window() {
    let mut mouse = Mouse::new(SMALLEST);
    assert!(mouse.zones().len() < ROWS * 3);
    for index in [9, 0, 8, 3, 9, 6, 0] {
        mouse.select(index);
    }
    let rom = MenuTarget::Press(7, Key::Enter);
    mouse.select(8);
    assert_eq!(mouse.click(rom), Some(UiEvent::OpenRom));
    assert_eq!(mouse.ui.menu.selected(), MenuRow::Rom);
}

#[test]
fn the_arrows_of_a_row_give_every_value_the_keyboard_gives() {
    for (index, kind) in SettingKind::ALL.into_iter().enumerate() {
        for key in [Key::Left, Key::Right] {
            let (mut mouse, mut keyboard) = (Mouse::new(SMALLEST), Mouse::new(SMALLEST));
            mouse.select(index);
            for _ in 0..index {
                keyboard.ui.key_down(Key::Down);
            }
            for _ in 0..=kind.changes().len() {
                let clicked = mouse.click(MenuTarget::Press(index, key));
                assert_eq!(clicked, keyboard.ui.key_down(key), "{kind:?}");
                let settings = mouse.ui.session.settings();
                assert_eq!(settings, keyboard.ui.session.settings());
            }
        }
    }
}

#[test]
fn a_click_on_a_listed_value_sets_it_and_a_refused_one_cannot_be_clicked() {
    let mut mouse = Mouse::new(WINDOW);
    for index in [0, 3, 4, 2] {
        mouse.select(index);
        let MenuRow::Setting(kind) = mouse.ui.menu.selected() else {
            unreachable!("row {index}");
        };
        let forward = kind.changes().iter().map(|change| (change, Key::Right));
        let back = kind
            .changes()
            .iter()
            .rev()
            .map(|change| (change, Key::Left));
        for (change, key) in forward.chain(back) {
            let is_new = mouse.ui.session.settings().with(*change) != *mouse.ui.session.settings();
            let expected = is_new.then_some(UiEvent::SettingChanged(*change));
            let choice = MenuTarget::Choice(*change);
            let is_shown = mouse.zones().iter().any(|(target, _)| *target == choice);
            let target = if is_shown {
                choice
            } else {
                MenuTarget::Press(index, key)
            };
            assert_eq!(mouse.click(target), expected);
            assert_eq!(mouse.ui.menu.index(), index);
            let value = mouse.ui.session.settings().value_label(kind).to_string();
            let marked = line(mouse.ui.overlay(), "* ");
            assert!(marked.starts_with(&format!("* {value}")), "{marked}");
        }
    }
    let high = SettingChange::Quality(QualityPreset::High);
    mouse.ui.session.apply(high);
    mouse.select(3);
    let settings = *mouse.ui.session.settings();
    mouse.ui.session.resolution.gaps[Scale::Half.index()] = Some("out_of_memory");
    let measures = (Costs::default(), FramePeriods::default());
    let mut refusing = view(settings, &mouse.ui.session.resolution, &measures);
    refusing.unlocked_gap = Some(FIFO_ONLY);
    let layout = MenuLayout::for_surface(WINDOW);
    for index in [3, 4] {
        mouse.ui.menu.select(index);
        let zones = mouse.ui.menu.zones(refusing, &layout);
        let is_choice = |zone: &&Zone| matches!(zone.0, MenuTarget::Choice(_));
        let open = zones.iter().filter(is_choice).count();
        assert_eq!(open, if index == 3 { 3 } else { 1 });
    }
}

#[test]
fn a_console_picture_offers_no_resolution_to_click() {
    let measures = (Costs::default(), FramePeriods::default());
    let report = ResolutionReport::default();
    let layout = MenuLayout::for_surface(WINDOW);
    let mut menu = EscMenu::default();
    menu.select(3);
    let choices = |change| {
        let settings = Settings::default().with(change);
        let zones = menu.zones(view(settings, &report, &measures), &layout);
        let is_choice = |(target, _): &&Zone| matches!(target, MenuTarget::Choice(_));
        zones.iter().filter(is_choice).count()
    };
    assert_eq!(choices(SettingChange::Quality(QualityPreset::High)), 4);
    assert_eq!(choices(SettingChange::Quality(QualityPreset::Classic)), 0);
}

#[test]
fn the_steps_set_any_format_and_any_limit_without_a_keyboard() {
    let mut mouse = Mouse::new(SMALLEST);
    mouse.select(1);
    for (key, expected) in [
        (Key::Right, "5:3"),
        (Key::Up, "5:4"),
        (Key::Left, "4:4"),
        (Key::Down, "4:3"),
    ] {
        let format = PictureFormat::from_id(expected).map(SettingChange::Format);
        let event = mouse.click(MenuTarget::Step(key));
        assert_eq!(event, format.map(UiEvent::SettingChanged));
    }
    mouse.select(5);
    let sixty = FrameLimit::from_id("60").map(SettingChange::Limit);
    sixty.map_or_else(
        || unreachable!("60"),
        |change| mouse.ui.session.apply(change),
    );
    mouse.draw();
    for (key, expected) in [
        (Key::Up, "70"),
        (Key::Right, "71"),
        (Key::Down, "61"),
        (Key::Left, "60"),
    ] {
        let limit = FrameLimit::from_id(expected).map(SettingChange::Limit);
        let event = mouse.click(MenuTarget::Step(key));
        assert_eq!(event, limit.map(UiEvent::SettingChanged));
        let row = line(mouse.ui.overlay(), "> Max FPS");
        assert_eq!(row, format!("> Max FPS < {expected}  >"));
    }
    let steps = line(mouse.ui.overlay(), "[-10]");
    assert_eq!(steps, "[-10]  [-1]  [+1]  [+10]");
}

#[test]
fn each_button_does_what_it_says() {
    let set = |id: &str| {
        let format = PictureFormat::from_id(id).map(SettingChange::Format);
        format.or_else(|| FrameLimit::from_id(id).map(SettingChange::Limit))
    };
    for size in [SMALLEST, WINDOW] {
        let mut mouse = Mouse::new(size);
        for (row, from, label, expected) in [
            (1, "16:9", "[x-1]", "15:9"),
            (1, "16:9", "[x+1]", "17:9"),
            (1, "16:9", "[y-1]", "16:8"),
            (1, "16:9", "[y+1]", "16:10"),
            (5, "100", "[-10]", "90"),
            (5, "100", "[-1]", "99"),
            (5, "100", "[+1]", "101"),
            (5, "100", "[+10]", "110"),
        ] {
            mouse.select(row);
            let from = set(from).unwrap_or_else(|| unreachable!("{from}"));
            mouse.ui.session.apply(from);
            mouse.draw();
            let event = mouse.click_text(label);
            assert_eq!(event, set(expected).map(UiEvent::SettingChanged), "{label}");
        }
    }
    let mut mouse = Mouse::new(SMALLEST);
    for (label, shown) in [
        ("[v]", "[^] 5-9 of 10 [v]"),
        ("[v]", "[^] 6-10 of 10 [v]"),
        ("[v]", "[^] 6-10 of 10 [v]"),
        ("[^]", "[^] 2-6 of 10 [v]"),
        ("[^]", "[^] 1-5 of 10 [v]"),
    ] {
        assert_eq!(mouse.click_text(label), None);
        let title = line(mouse.ui.overlay(), "Settings");
        let title: Vec<&str> = title.split_whitespace().collect();
        assert_eq!(title.join(" "), format!("Settings {shown}"));
    }
}

const FROM_THE_SMALLEST_TO_FULL_HD: [(u32, u32); 7] = [
    SMALLEST,
    (400, 280),
    (640, 336),
    (640, 480),
    WINDOW,
    (1_366, 768),
    (1_920, 1_080),
];

#[test]
fn ten_clicks_at_one_point_act_ten_times_on_what_was_aimed_at() {
    for size in FROM_THE_SMALLEST_TO_FULL_HD {
        for (row, scale) in (0..ROWS).flat_map(|row| Scale::ALL.map(|scale| (row, scale))) {
            if row != 3 && scale != Scale::Whole {
                continue;
            }
            let start = || {
                let mut mouse = Mouse::new(size);
                let fixed = Resolution::Fixed(scale);
                mouse.ui.session.apply(SettingChange::Resolution(fixed));
                for _ in 0..row {
                    mouse.ui.key_down(Key::Down);
                }
                mouse.draw();
                mouse
            };
            for (target, zone) in start().zones() {
                let mut mouse = start();
                let middle = (zone.x + zone.width / 2, zone.y + zone.height / 2);
                mouse.ui.pointer_moved(Some(middle));
                let mut before = *mouse.ui.session.settings();
                for click in 0..10 {
                    let shown = format!("{size:?} {row} {scale:?} {target:?} {click}");
                    if target == MenuTarget::Close {
                        assert_eq!(mouse.ui.menu.open, click == 0, "{shown}");
                    } else {
                        assert_eq!(mouse.aimed(), Some(target), "{shown}");
                    }
                    let event = mouse.ui.pointer_down();
                    mouse.draw();
                    let after = *mouse.ui.session.settings();
                    let changed = SettingKind::ALL.map(|k| before.value_id(k) != after.value_id(k));
                    let changed = changed.into_iter().filter(|changed| *changed).count();
                    let expected = match target {
                        MenuTarget::Press(7, _) => event == Some(UiEvent::OpenRom) && changed == 0,
                        MenuTarget::Press(index, _) => {
                            changed <= 1 && mouse.ui.menu.index() == index
                        }
                        MenuTarget::Choice(change) => before.with(change) == after,
                        MenuTarget::Step(_) => changed <= 1,
                        _ => event.is_none() && changed == 0,
                    };
                    assert!(expected, "{shown} {event:?}");
                    before = after;
                }
            }
        }
    }
}

#[test]
fn the_keyboard_always_shows_the_line_and_the_resolution_it_chooses() {
    let mut mouse = Mouse::new(SMALLEST);
    let names = [
        "Display", "Format", "Quality", "Render", "VSync", "Max FPS", "Volume", "ROM", "Model",
        "Music",
    ];
    mouse.click(MenuTarget::Scroll { down: true });
    for key in [Key::Down; 23].into_iter().chain([Key::Up; 23]) {
        mouse.ui.key_down(key);
        mouse.draw();
        let name = names[mouse.ui.menu.index()];
        let row = line(mouse.ui.overlay(), &format!("> {name}"));
        assert!(row.starts_with(&format!("> {name}")), "{name}");
    }
    let mut mouse = Mouse::new(WINDOW);
    mouse.select(3);
    mouse.click(MenuTarget::Choice(SettingKind::Resolution.changes()[2]));
    for key in [Key::Right; 9].into_iter().chain([Key::Left; 9]) {
        mouse.ui.key_down(key);
        mouse.draw();
        let resolution = mouse.ui.session.settings().resolution.label();
        let marked = line(mouse.ui.overlay(), "* ");
        assert!(marked.starts_with(&format!("* {resolution}")), "{marked}");
    }
}

#[test]
fn a_name_is_written_in_the_middle_of_its_line() {
    for size in FROM_THE_SMALLEST_TO_FULL_HD {
        let mouse = Mouse::new(size);
        let layout = MenuLayout::for_surface(size);
        let row = layout.row(1);
        let runs = runs(mouse.ui.overlay());
        let name = runs.iter().find(|run| run.text.starts_with("Format"));
        let y = name.map_or(0, |run| run.y);
        let (above, height) = (y - row.y, 8 * layout.grid.scale);
        let below = row.y + row.height - y - height;
        assert!(above >= 0 && below >= 0, "{size:?} {above} {below}");
        assert!((above - below).abs() <= 3 * layout.grid.scale, "{size:?}");
    }
}

#[test]
fn a_scale_the_system_gets_wrong_still_gives_zones_that_can_be_clicked() {
    let scales = [
        (0.25, 24),
        (-2.0, 24),
        (f32::NAN, 24),
        (f32::INFINITY, 24),
        (1.25, 30),
        (1.0e9, 192),
    ];
    let sizes = [WINDOW, (3_840, 2_160)].into_iter();
    for (size, (dpi_scale, target)) in sizes.flat_map(|size| scales.map(|scale| (size, scale))) {
        let mut mouse = Mouse::new(size);
        mouse.ui.dpi_scale = dpi_scale;
        mouse.draw();
        let row = MenuLayout::with_targets(size, target).row(1);
        mouse
            .ui
            .pointer_moved(Some((row.x + 4, row.y + row.height - 1)));
        assert_eq!(mouse.ui.pointer_down(), None);
        assert_eq!(mouse.ui.menu.index(), 1, "{dpi_scale}");
        mouse
            .ui
            .pointer_moved(Some((row.x + 4, row.y + row.height)));
        mouse.ui.pointer_down();
        assert_eq!(mouse.ui.menu.index(), 2, "{dpi_scale}");
    }
}

#[test]
fn what_the_pointer_is_over_is_lit_and_nothing_else_changes() {
    let mut mouse = Mouse::new(WINDOW);
    let lit = |mouse: &Mouse| {
        let quads = mouse.ui.overlay().iter();
        let lit = quads.filter(|quad| quad.color == HOVER);
        lit.map(|quad| quad.rect.map(i32::from)).collect::<Vec<_>>()
    };
    assert_eq!(lit(&mouse), Vec::<[i32; 4]>::new());
    let settings = *mouse.ui.session.settings();
    for (_, zone) in mouse.zones() {
        let middle = (zone.x + zone.width / 2, zone.y + zone.height / 2);
        mouse.ui.pointer_moved(Some(middle));
        mouse.draw();
        assert_eq!(lit(&mouse), [[zone.x, zone.y, zone.width, zone.height]]);
        assert_eq!(mouse.ui.menu.index(), 0);
        assert_eq!(*mouse.ui.session.settings(), settings);
    }
    mouse.ui.key_down(Key::Down);
    assert_eq!(mouse.ui.menu.index(), 1);
    mouse.ui.pointer_moved(None);
    mouse.draw();
    assert_eq!(lit(&mouse), Vec::<[i32; 4]>::new());
    assert_eq!(mouse.ui.pointer_down(), None);
    assert!(mouse.ui.menu.open);
}

#[test]
fn a_click_on_the_hints_or_beside_the_panel_closes_the_menu() {
    let mut mouse = Mouse::new(WINDOW);
    assert_eq!(mouse.click(MenuTarget::Close), None);
    assert!(!mouse.ui.menu.open);
    mouse.ui.key_down(Key::Escape);
    mouse.draw();
    mouse.ui.pointer_moved(Some((2, 2)));
    mouse.draw();
    assert_eq!(mouse.ui.pointer_down(), None);
    assert!(!mouse.ui.menu.open);
    mouse.ui.pointer_moved(None);
    mouse.ui.pointer_moved(Some((12, 9)));
    assert_eq!(mouse.ui.pointer_down(), None);
    mouse.ui.pointer_moved(Some((40, 2)));
    assert_eq!(mouse.ui.pointer_down(), Some(UiEvent::OpenRom));
}

#[test]
fn a_dense_window_scales_its_zones_with_its_pixels() {
    let mut mouse = Mouse::new(WINDOW);
    mouse.ui.dpi_scale = 2.0;
    mouse.draw();
    let layout = MenuLayout::with_targets(WINDOW, 48);
    let row = layout.row(1);
    assert_eq!(row.height, 48);
    mouse.ui.pointer_moved(Some((row.x + 4, row.y + 47)));
    assert_eq!(mouse.ui.pointer_down(), None);
    assert_eq!(mouse.ui.menu.index(), 1);
}
