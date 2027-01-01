use playdqmj1_engine::contract::PointerTarget;
use playdqmj1_engine::{Key, PlatformReport, Session};
use playdqmj1_ui::menu_word::{WORD, WORD_MS};
use playdqmj1_ui::painter::pixels;
use playdqmj1_ui::{FrameTiming, Frontend, Rect, UiEvent};

use crate::reader::{runs, text};

const WINDOW: (u32, u32) = (1_280, 720);
const LOGICAL_SIZES: [(u32, u32); 12] = [
    (320, 240),
    (320, 568),
    (390, 844),
    (640, 240),
    (640, 480),
    (700, 260),
    (720, 1_280),
    (844, 390),
    WINDOW,
    (1_920, 1_080),
    (3_440, 1_440),
    (3_840, 2_160),
];

struct Screen {
    ui: Frontend,
    size: (u32, u32),
    reports: u32,
}

impl Screen {
    fn at_home(size: (u32, u32)) -> Self {
        Self {
            ui: Frontend::new(Session::new(0)),
            size,
            reports: 0,
        }
    }

    fn in_game(size: (u32, u32)) -> Self {
        Self {
            ui: Frontend::in_page(Session::new(0)),
            ..Self::at_home(size)
        }
    }

    fn draw(&mut self, dt_ms: f32) {
        let timing = FrameTiming {
            dt_ms,
            cpu_ms: 1.0,
            acquire_ms: None,
        };
        self.ui.begin_frame(timing, self.size, || {
            self.reports += 1;
            PlatformReport::new("native", "tick_frame")
        });
    }

    fn call_word(&mut self) -> Rect {
        let (x, y) = self.ui.menu.pointer.unwrap_or_default();
        self.ui.pointer_moved(Some((x + 1, y)));
        self.draw(16.0);
        self.word()
            .unwrap_or_else(|| unreachable!("no word in {:?}", self.size))
    }

    fn word(&self) -> Option<Rect> {
        let quads = self.ui.overlay();
        let runs = runs(quads);
        let run = runs.iter().find(|run| run.text == WORD)?;
        let holds = |quad: &[i32; 4]| {
            let [x, y, width, height] = *quad;
            let is_around = x < run.x && y < run.y;
            is_around && x + width > run.right && y + height > run.y
        };
        let frames = quads.iter().map(|quad| quad.rect.map(i32::from));
        let [x, y, width, height] = frames.rev().find(holds)?;
        Some(Rect {
            x,
            y,
            width,
            height,
        })
    }

    fn press(&mut self, at: (i32, i32)) -> Option<UiEvent> {
        self.ui.pointer_moved(Some(at));
        self.ui.pointer_down()
    }
}

const fn middle(zone: Rect) -> (i32, i32) {
    (zone.x + zone.width / 2, zone.y + zone.height / 2)
}

#[test]
fn the_word_lasts_three_seconds_after_the_last_move_whatever_the_frame_rate() {
    for frame_ms in [4.0, 16.0, 100.0, 750.0] {
        let mut screen = Screen::in_game(WINDOW);
        screen.draw(frame_ms);
        assert_eq!(screen.ui.overlay().len(), 0);
        for at in [(5, 5), (6, 5)] {
            screen.ui.pointer_moved(Some(at));
            screen.draw(60_000.0);
            let mut shown_ms = 0.0;
            while screen.word().is_some() {
                screen.ui.pointer_moved(Some(at));
                screen.draw(frame_ms);
                shown_ms += frame_ms;
                assert!(shown_ms < WORD_MS * 2.0, "the word never leaves");
            }
            assert!((shown_ms - WORD_MS).abs() < frame_ms, "{shown_ms}");
        }
    }
}

#[test]
fn a_finger_that_only_lands_calls_the_word_and_its_leaving_keeps_it() {
    let mut screen = Screen::in_game(WINDOW);
    assert_eq!(screen.press((600, 300)), None);
    screen.draw(16.0);
    assert!(screen.word().is_some());
    screen.ui.pointer_moved(None);
    screen.draw(WORD_MS - 1.0);
    assert!(screen.word().is_some());
    screen.draw(16.0);
    assert_eq!(screen.word(), None);
    screen.press((600, 300));
    screen.draw(16.0);
    assert!(screen.word().is_some());
}

#[test]
fn a_hidden_word_draws_nothing_asks_nothing_and_cannot_be_pressed() {
    let mut screen = Screen::in_game(WINDOW);
    let at = middle(screen.call_word());
    screen.ui.pointer_moved(Some(at));
    assert_eq!(screen.ui.pointer_target(), PointerTarget::MenuWord);
    screen.draw(16.0);
    screen.draw(WORD_MS);
    for _ in 0..600 {
        screen.draw(16.0);
        assert_eq!(screen.ui.overlay().len(), 0);
    }
    assert_eq!(screen.reports, 0);
    assert_eq!(screen.ui.pointer_target(), PointerTarget::Game);
    assert_eq!(screen.ui.pointer_down(), None);
    assert!(!screen.ui.menu.open);
    let mut home = Screen::at_home(WINDOW);
    home.draw(16.0);
    assert_eq!(home.press(at), Some(UiEvent::OpenRom));
}

#[test]
fn a_press_on_the_word_opens_the_menu_and_nothing_else() {
    for mut screen in [Screen::at_home(WINDOW), Screen::in_game(WINDOW)] {
        let settings = *screen.ui.session.settings();
        let zone = screen.call_word();
        let corners = [
            (zone.x, zone.y),
            (zone.x + zone.width - 1, zone.y + zone.height - 1),
        ];
        for corner in corners {
            screen.call_word();
            assert_eq!(screen.press(corner), None);
            assert!(screen.ui.menu.open);
            assert_eq!(screen.ui.pointer_target(), PointerTarget::Menu);
            for _ in 0..3 {
                screen.draw(100.0);
                assert_eq!(screen.word(), None);
                assert_eq!(screen.ui.pointer_down(), None);
                assert!(screen.ui.menu.open, "a second press closed the menu");
            }
            screen.draw(500.0);
            assert_eq!(screen.ui.pointer_down(), None);
            assert!(!screen.ui.menu.open);
            screen.draw(16.0);
            assert_eq!(screen.ui.pointer_down(), None);
            assert!(!screen.ui.menu.open, "a second press opened it again");
            screen.ui.pointer_moved(Some((640, 360)));
        }
        assert_eq!(*screen.ui.session.settings(), settings);
    }
}

#[test]
fn a_pointer_beside_the_word_reaches_the_home_screen_only() {
    let around = |zone: Rect| {
        let (x, y) = middle(zone);
        [
            (zone.x - 1, y),
            (zone.x + zone.width, y),
            (x, zone.y - 1),
            (x, zone.y + zone.height),
        ]
    };
    let mut game = Screen::in_game(WINDOW);
    for at in around(game.call_word()) {
        game.ui.pointer_moved(Some(at));
        assert_eq!(game.ui.pointer_target(), PointerTarget::Game);
        assert_eq!(game.ui.pointer_down(), None);
        assert!(!game.ui.menu.open);
    }
    let mut home = Screen::at_home(WINDOW);
    for at in around(home.call_word()) {
        assert_eq!(home.press(at), Some(UiEvent::OpenRom));
        assert!(!home.ui.menu.open);
    }
}

fn physical((width, height): (u32, u32), quarters: u32) -> (u32, u32) {
    (width * quarters / 4, height * quarters / 4)
}

fn assert_clear(screen: &Screen, least: i32) {
    let shown = format!("{:?} {least}", screen.size);
    let zone = screen.word();
    let zone = zone.unwrap_or_else(|| unreachable!("{shown} has no word"));
    let (width, height) = (screen.size.0.cast_signed(), screen.size.1.cast_signed());
    assert!(zone.width >= least && zone.height >= least, "{shown}");
    assert!(zone.x >= 0 && zone.y >= 0, "{shown} {zone:?}");
    assert!(zone.x + zone.width <= width, "{shown} {zone:?}");
    assert!(zone.y + zone.height <= height, "{shown} {zone:?}");
    let glyphs = screen.ui.overlay().iter().filter(|q| q.texels[2] > 0);
    let covered = glyphs.filter(|quad| {
        let [x, y, width, height] = quad.rect.map(i32::from);
        let is_across = x < zone.x + zone.width && zone.x < x + width;
        is_across && y < zone.y + zone.height && zone.y < y + height
    });
    assert_eq!(covered.count(), WORD.len(), "{shown} {zone:?}");
}

#[test]
fn the_word_covers_no_text_and_can_be_pressed_at_every_size_and_scale() {
    let quarters = [4, 5, 6, 7, 8, 10, 12, 14, 16, 32];
    let cases = LOGICAL_SIZES
        .into_iter()
        .flat_map(|size| quarters.map(|quarters| (size, quarters)))
        .filter(|(size, quarters)| size.0 * quarters <= 4 * 7_680);
    for (size, quarters) in cases {
        let size = physical(size, quarters);
        let least = (24 * quarters / 4).cast_signed();
        let prepared = |mut screen: Screen| {
            screen.ui.dpi_scale = quarters as f32 / 4.0;
            screen
        };
        let mut home = prepared(Screen::at_home(size));
        home.call_word();
        assert_clear(&home, least);
        home.ui.refuse_rom("not a regular file ".repeat(30));
        home.call_word();
        assert_clear(&home, least);
        home.ui.flags.visible = true;
        home.draw(250.0);
        home.call_word();
        assert_clear(&home, least);
        let mut game = prepared(Screen::in_game(size));
        game.ui.session.log.push("surface error ".repeat(60));
        game.call_word();
        assert_clear(&game, least);
        for graphs in [true, false] {
            game.ui.flags.visible = true;
            game.ui.flags.show_graphs = graphs;
            for _ in 0..3 {
                game.draw(250.0);
                game.call_word();
                assert_clear(&game, least);
            }
        }
    }
}

#[test]
fn the_letters_of_the_word_are_never_smaller_than_the_scale_asks() {
    for quarters in [4, 5, 6, 7, 8, 10, 12, 14, 16, 32] {
        let mut screen = Screen::in_game(physical(WINDOW, quarters));
        screen.ui.dpi_scale = quarters as f32 / 4.0;
        screen.call_word();
        let runs = runs(screen.ui.overlay());
        let word = runs.iter().find(|run| run.text == WORD);
        let width = word.map_or(0, |run| run.right - run.x);
        let least = pixels(WORD.len()) * 8 * quarters.cast_signed() / 4;
        assert!(width >= least, "{quarters}: {width} under {least}");
    }
}

#[test]
fn the_debug_text_gives_its_last_lines_to_the_word_only_while_it_shows() {
    let mut screen = Screen::in_game((320, 240));
    screen.ui.key_down(Key::F3);
    screen.ui.key_up(Key::F3);
    screen.draw(16.0);
    let whole = text(screen.ui.overlay());
    screen.call_word();
    let shorter = text(screen.ui.overlay());
    assert!(
        shorter.contains("more lines in a larger window"),
        "{shorter}"
    );
    assert!(shorter.lines().count() < whole.lines().count());
    screen.draw(WORD_MS);
    screen.draw(16.0);
    let lines = |shown: &str| shown.lines().count();
    assert_eq!(lines(&text(screen.ui.overlay())), lines(&whole));
}

#[test]
fn the_word_is_absent_from_a_window_without_a_pixel() {
    let mut screen = Screen::in_game((0, 720));
    screen.ui.pointer_moved(Some((3, 3)));
    screen.draw(16.0);
    assert_eq!(screen.ui.overlay().len(), 0);
    assert_eq!(screen.ui.pointer_target(), PointerTarget::Game);
}
