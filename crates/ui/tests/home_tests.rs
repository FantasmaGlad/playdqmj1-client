use playdqmj1_engine::{Key, KeyPress, PlatformReport, RomProgress, RomStage, Session};
use playdqmj1_ui::text_flow::wrapped;
use playdqmj1_ui::{FontAtlas, FrameTiming, Frontend, HomeView, Painter, UiEvent, home};

const SURFACES: [(u32, u32); 8] = [
    (240, 160),
    (320, 240),
    (320, 480),
    (640, 400),
    (1080, 2340),
    (1280, 720),
    (1920, 1080),
    (3840, 2160),
];

fn draw(ui: &mut Frontend) -> usize {
    let timing = FrameTiming {
        dt_ms: 20.0,
        cpu_ms: 2.0,
        acquire_ms: None,
    };
    let report = || PlatformReport::new("native", "tick_frame");
    ui.begin_frame(timing, (1280, 720), report);
    ui.overlay().len()
}

fn stages(reason: &str) -> [RomStage<'_>; 6] {
    let progress = |done| RomProgress { done, total: 100 };
    [
        RomStage::Empty,
        RomStage::Reading(progress(0)),
        RomStage::Reading(progress(100)),
        RomStage::Indexing(progress(50)),
        RomStage::Refused("short"),
        RomStage::Refused(reason),
    ]
}

#[test]
fn the_home_panel_keeps_its_size_and_holds_its_text_on_every_surface() {
    let reason = "not a regular file ".repeat(30);
    for size in SURFACES {
        let grid = home::layout(size);
        let panel = grid.panel;
        assert!(panel.x >= 0 && panel.y >= 0, "{size:?}");
        assert!(panel.x + panel.width <= size.0.cast_signed(), "{size:?}");
        assert!(panel.y + panel.height <= size.1.cast_signed(), "{size:?}");
        for stage in stages(&reason) {
            for loaded in [false, true] {
                let mut painter = Painter::new(FontAtlas::embedded());
                let view = HomeView {
                    stage,
                    loaded,
                    takes_drops: loaded,
                };
                view.draw(&mut painter, &grid);
                for quad in painter.quads() {
                    let [x, y, width, height] = quad.rect.map(i32::from);
                    assert!(x >= panel.x && y >= panel.y, "{size:?} {stage:?}");
                    assert!(x + width <= panel.x + panel.width, "{size:?} {stage:?}");
                    assert!(y + height <= panel.y + panel.height, "{size:?} {stage:?}");
                }
            }
        }
    }
    assert_eq!(home::layout((320, 480)).scale, 1);
    assert_eq!(home::layout((3840, 2160)).scale, 8);
}

#[test]
fn the_home_screen_shows_without_a_rom_and_asks_for_one() {
    let mut ui = Frontend::new(Session::new(0));
    let empty = draw(&mut ui);
    assert_ne!(empty, 0);
    assert_eq!(ui.key_down(Key::Enter), Some(UiEvent::OpenRom));
    assert_eq!(ui.pointer_down(), Some(UiEvent::OpenRom));
    ui.key_down(Key::Escape);
    assert!(ui.menu.open);
    assert_eq!(ui.pointer_down(), None);
    ui.key_down(Key::Escape);
    assert!(!ui.menu.open);
    assert_eq!(draw(&mut ui), empty);
}

#[test]
fn a_refused_file_is_explained_once_until_it_is_dismissed() {
    let mut ui = Frontend::new(Session::new(0));
    let empty = draw(&mut ui);
    ui.session.refuse_rom("not a regular file (x)");
    let refused = draw(&mut ui);
    let shown = "Thefilewasnotopenednotaregularfile(x)".len();
    assert_eq!(refused, empty + shown);
    ui.session.rom_reading(1, 2);
    ui.key_down(Key::Up);
    assert_eq!(draw(&mut ui), empty + "Readingthefile50%".len() + 2);
}

#[test]
fn a_page_that_holds_the_home_screen_is_never_covered_by_another_one() {
    let mut ui = Frontend::in_page(Session::new(0));
    assert_eq!(draw(&mut ui), 0);
    assert_eq!(ui.key_down(Key::Enter), None);
    assert_eq!(ui.pointer_down(), None);
    ui.session.refuse_rom("not a regular file (x)");
    assert_eq!(draw(&mut ui), 0);
    ui.session.log.push("texture 3 rejected");
    assert_ne!(draw(&mut ui), 0);
    ui.key_down(Key::Escape);
    assert!(ui.menu.open);
}

#[test]
fn long_reasons_wrap_between_words_and_split_only_what_cannot_fit() {
    let lines = |text, columns| wrapped(text, columns).collect::<Vec<&str>>();
    assert_eq!(lines("", 5), Vec::<&str>::new());
    assert_eq!(lines("one two three", 7), ["one two", "three"]);
    assert_eq!(lines("one two three", 6), ["one", "two", "three"]);
    assert_eq!(lines("abcdefgh ij", 5), ["abcde", "fgh", "ij"]);
    let narrowest: Vec<&str> = wrapped("one", 0).take(4).collect();
    assert_eq!(narrowest, ["o", "n", "e"]);
    assert_eq!(
        lines("\u{e9}\u{e9}\u{e9} \u{e9}", 3),
        ["\u{e9}\u{e9}\u{e9}", "\u{e9}"]
    );
}

#[test]
fn ctrl_o_asks_for_a_rom_everywhere_and_a_held_key_asks_once() {
    let press = |letter, repeat| KeyPress {
        key: Key::Letter(letter),
        repeat,
        command: true,
        shift: false,
    };
    let held = |key| KeyPress {
        key,
        repeat: true,
        command: false,
        shift: false,
    };
    let mut ui = Frontend::new(Session::new(0));
    assert_eq!(ui.key_down(held(Key::Enter)), None);
    ui.key_down(Key::Escape);
    ui.key_down(held(Key::Escape));
    assert!(ui.menu.open);
    assert_eq!(ui.key_down(press(b'O', false)), Some(UiEvent::OpenRom));
    assert_eq!(ui.key_down(press(b'O', true)), None);
    assert_eq!(ui.key_down(press(b'C', false)), None);
    ui.key_down(Key::F3);
    for _ in 0..3 {
        assert_eq!(ui.key_down(held(Key::F3)), None);
    }
    assert_eq!(ui.key_down(Key::Letter(b'P')), None);
    assert_eq!(ui.key_down(held(Key::Letter(b'P'))), None);
    ui.key_up(Key::F3);
    assert!(!ui.flags.show_graphs);
    assert!(!ui.flags.visible);
    ui.key_down(Key::F3);
    ui.focus_lost();
    assert_eq!(ui.key_down(Key::Letter(b'P')), None);
    ui.key_up(Key::F3);
    assert!(!ui.flags.show_graphs);
    assert!(!ui.flags.visible);
}

#[test]
fn a_new_rom_closes_the_menu_when_its_reading_starts_or_fails() {
    let mut ui = Frontend::new(Session::new(0));
    ui.key_down(Key::Escape);
    ui.rom_reading(0, 8);
    assert!(!ui.menu.open);
    ui.key_down(Key::Escape);
    ui.rom_reading(4, 8);
    assert!(ui.menu.open);
    ui.refuse_rom("not a regular file (x)");
    assert!(!ui.menu.open);
    assert_eq!(
        ui.session.rom_stage(),
        RomStage::Refused("not a regular file (x)")
    );
}
