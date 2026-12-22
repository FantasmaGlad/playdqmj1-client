use playdqmj1_engine::{Key, PlatformReport, RomProgress, RomStage, Session};
use playdqmj1_ui::text_flow::wrapped;
use playdqmj1_ui::{FontAtlas, FrameTiming, Frontend, HomeView, Painter, UiEvent, home};

const SURFACES: [(u32, u32); 7] = [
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
    };
    ui.begin_frame(timing, (1280, 720), || PlatformReport {
        target: "native",
        cpu_scope: "tick_frame",
        gpu: None,
        surface: None,
        memory_bytes: None,
    });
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
                HomeView { stage, loaded }.draw(&mut painter, &grid);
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
fn long_reasons_wrap_between_words_and_split_only_what_cannot_fit() {
    let lines = |text, columns| wrapped(text, columns).collect::<Vec<&str>>();
    assert_eq!(lines("", 5), Vec::<&str>::new());
    assert_eq!(lines("one two three", 7), ["one two", "three"]);
    assert_eq!(lines("one two three", 6), ["one", "two", "three"]);
    assert_eq!(lines("abcdefgh ij", 5), ["abcde", "fgh", "ij"]);
    assert_eq!(
        lines("\u{e9}\u{e9}\u{e9} \u{e9}", 3),
        ["\u{e9}\u{e9}\u{e9}", "\u{e9}"]
    );
}
