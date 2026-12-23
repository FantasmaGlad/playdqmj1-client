use playdqmj1_engine::diagnostics::{Costs, FramePeriods};
use playdqmj1_engine::{
    FIFO_ONLY, FrameLimit, Key, PictureFormat, PlatformReport, ResolutionReport, Scale, Session,
    SettingChange, SettingKind, Settings,
};
use playdqmj1_ui::palette::HOVER;
use playdqmj1_ui::{
    EscMenu, FrameTiming, Frontend, MenuLayout, MenuRow, MenuTarget, MenuView, Rect, UiEvent, Zone,
};

use crate::reader::line;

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
            let shown = self
                .zones()
                .into_iter()
                .filter_map(|(target, _)| match target {
                    MenuTarget::Row(row) => Some(row),
                    _ => None,
                });
            let nearest = shown.min_by_key(|row| row.abs_diff(index));
            let nearest = nearest.unwrap_or_else(|| unreachable!("no row"));
            assert_eq!(self.click(MenuTarget::Row(nearest)), None);
            assert_eq!(self.ui.menu.index(), nearest);
            if nearest == index {
                return;
            }
        }
        unreachable!("row {index} is never reached");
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
    for index in [0, 2, 3, 4] {
        mouse.select(index);
        let MenuRow::Setting(kind) = mouse.ui.menu.selected() else {
            unreachable!("row {index}");
        };
        for change in kind.changes().iter().chain(kind.changes().iter().rev()) {
            let is_new = mouse.ui.session.settings().with(*change) != *mouse.ui.session.settings();
            let expected = is_new.then_some(UiEvent::SettingChanged(*change));
            assert_eq!(mouse.click(MenuTarget::Choice(*change)), expected);
            assert_eq!(mouse.ui.menu.index(), index);
            let value = mouse.ui.session.settings().value_label(kind).to_string();
            let marked = line(mouse.ui.overlay(), "* ");
            assert!(marked.starts_with(&format!("* {value}")), "{marked}");
        }
    }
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
