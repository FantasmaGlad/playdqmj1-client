use playdqmj1_engine::diagnostics::{
    Costs, FramePeriods, LineCosts, OptionCost, PeriodConditions, Reading,
};
use playdqmj1_engine::{
    DrawnPicture, FIFO_ONLY, Key, PlatformReport, RenderedFrame, Session, SettingChange,
    SettingKind, Settings, VsyncMode,
};
use playdqmj1_gfx::OverlayQuad;
use playdqmj1_ui::{EscMenu, FontAtlas, FrameTiming, Frontend, MenuLayout, MenuView, Painter};

use crate::reader::{line, runs, text};

pub const PICTURE: DrawnPicture = DrawnPicture {
    drawn: (256, 192),
    samples: 1,
    shown: (768, 576),
};

pub const fn cost(cpu_ms: Reading, gpu_ms: Reading) -> OptionCost {
    OptionCost {
        cpu_ms,
        gpu_ms,
        picture: PICTURE,
    }
}

pub fn costs(cpu_ms: Reading, gpu_ms: Reading) -> Costs {
    let mut line = LineCosts::default();
    line.values[0] = Some(Ok(cost(cpu_ms, gpu_ms)));
    Costs {
        display: Some(line),
        quality: Some(line),
    }
}

fn drawn_with(costs: &Costs, periods: &FramePeriods, row: usize) -> Vec<OverlayQuad> {
    drawn_in(Settings::default(), costs, periods, row)
}

fn drawn_in(
    settings: Settings,
    costs: &Costs,
    periods: &FramePeriods,
    row: usize,
) -> Vec<OverlayQuad> {
    let view = MenuView {
        settings,
        costs,
        periods,
        picture: Some(PICTURE),
        unlocked_gap: None,
        rom: None,
        model: None,
        music: None,
    };
    let mut painter = Painter::new(FontAtlas::embedded());
    let layout = MenuLayout::for_surface((1_280, 720));
    let mut menu = EscMenu::default();
    for _ in 0..row {
        menu.handle(Key::Down, settings);
    }
    menu.draw(&mut painter, view, &layout);
    painter.quads().to_vec()
}

fn drawn(costs: &Costs) -> Vec<OverlayQuad> {
    drawn_with(costs, &FramePeriods::default(), 0)
}

fn menu(costs: &Costs) -> String {
    text(&drawn(costs))
}

#[test]
fn each_option_shows_its_own_times_and_its_picture_under_their_titles() {
    let mut costs = costs(Ok(1.11), Ok(2.22));
    if let Some(line) = costs.display.as_mut() {
        line.values[1] = Some(Ok(cost(Ok(3.33), Ok(4.44))));
        line.values[3] = Some(Err("no_window"));
    }
    let quads = drawn(&costs);
    for (start, expected) in [
        ("* Adaptive", "* Adaptive  1.11  2.22  256x192 to 768x576"),
        (
            "Classic DS 256x192",
            "Classic DS 256x192  3.33  4.44  256x192 to 768x576",
        ),
        ("Split Screen", "Split Screen  not measured"),
        ("Dual Window", "Dual Window  n/a (no window)"),
        ("256x192, enlarged", "256x192, enlarged to 768x576"),
    ] {
        assert_eq!(line(&quads, start), expected);
    }
    let titles = runs(&quads);
    let right = |name: &str| titles.iter().find(|run| run.text == name).map(|r| r.right);
    for (title, times) in [("CPU ms", ["1.11", "3.33"]), ("GPU ms", ["2.22", "4.44"])] {
        for time in times {
            assert_eq!(right(time), right(title), "{time} under {title}");
        }
    }
}

#[test]
fn ultra_tells_why_it_is_not_supersampled() {
    let mut costs = costs(Ok(1.11), Ok(2.22));
    let shown = |costs: &Costs| text(&drawn_with(costs, &FramePeriods::default(), 2));
    assert!(!shown(&costs).contains("Ultra 2x"));
    for (cause, note) in [
        ("over_gpu_budget", "Ultra 2x: over gpu budget"),
        ("picture_too_large", "Ultra 2x: picture too large"),
    ] {
        if let Some(line) = costs.quality.as_mut() {
            line.supersampling_gap = Some(cause);
        }
        assert!(shown(&costs).contains(note), "{}", shown(&costs));
    }
}

#[test]
fn vsync_shows_the_period_of_a_frame_and_no_cost() {
    let unlocked = Settings::default().with(SettingChange::Vsync(VsyncMode::Unlocked));
    let costs = costs(Ok(1.11), Ok(2.22));
    let mut periods = FramePeriods::default();
    for frame_index in 0..2_000 {
        let conditions = PeriodConditions::default();
        periods.record(unlocked, conditions, frame_index, Ok(0.5));
    }
    let quads = drawn_in(unlocked, &costs, &periods, 3);
    assert_eq!(line(&quads, "Auto"), "Auto  not measured");
    assert_eq!(line(&quads, "* Unlocked"), "* Unlocked  0.50");
    let limit = |settings: Settings| text(&drawn_in(settings, &costs, &periods, 4));
    assert!(limit(Settings::default()).contains("VSync follows the screen"));
    let shown = limit(unlocked);
    assert!(shown.contains("Reached: 2000.00 FPS"), "{shown}");
    assert!(shown.contains("Shift+arrows by 1 or 10"), "{shown}");
    assert!(!shown.contains("VSync follows the screen"), "{shown}");
    let shown = text(&quads);
    assert!(shown.contains("Frame ms"), "{shown}");
    assert!(shown.contains("VSync changes the period only"), "{shown}");
    assert!(
        !shown.contains("GPU ms") && !shown.contains("1.11"),
        "{shown}"
    );
}

#[test]
fn the_period_is_measured_only_while_the_menu_shows_it() {
    let mut ui = Frontend::new(Session::new(0));
    let timing = FrameTiming {
        dt_ms: 20.0,
        cpu_ms: 1.0,
        acquire_ms: None,
    };
    let run = |ui: &mut Frontend, frames: u32| {
        for _ in 0..frames {
            let report = || PlatformReport::new("native", "tick_frame");
            ui.begin_frame(timing, (1_280, 720), report);
            ui.end_frame((1_280, 720), RenderedFrame::default());
        }
    };
    let period = |ui: &Frontend| ui.session.periods.get(ui.session.settings().vsync);
    run(&mut ui, 100);
    ui.key_down(Key::Escape);
    run(&mut ui, 100);
    assert_eq!(ui.menu.selected_setting(), Some(SettingKind::Display));
    assert_eq!(period(&ui), None);
    for _ in 0..3 {
        ui.key_down(Key::Down);
    }
    run(&mut ui, 30);
    assert_eq!(period(&ui), None);
    run(&mut ui, 1);
    assert_eq!(period(&ui), Some(20.0));
    ui.key_down(Key::Escape);
    assert_eq!(ui.menu.selected_setting(), None);
}

#[test]
fn an_unlocked_mode_the_surface_refuses_is_shown_with_its_reason() {
    let timing = FrameTiming {
        dt_ms: 20.0,
        cpu_ms: 1.0,
        acquire_ms: None,
    };
    for (unlocked_mode, value, option) in [
        (Ok("mailbox"), "Unlocked", "Unlocked  not measured"),
        (
            Err(FIFO_ONLY),
            "Unlocked n/a (fifo only)",
            "Unlocked  n/a (fifo only)",
        ),
    ] {
        let report = || PlatformReport {
            unlocked_mode,
            ..PlatformReport::new("native", "tick_frame")
        };
        let mut ui = Frontend::new(Session::new(0));
        ui.session.apply(SettingChange::Vsync(VsyncMode::Auto));
        ui.key_down(Key::Escape);
        for _ in 0..3 {
            ui.key_down(Key::Down);
        }
        ui.begin_frame(timing, (1_280, 720), report);
        assert_eq!(line(ui.overlay(), "> VSync"), "> VSync  < Auto  >");
        assert!(line(ui.overlay(), "Unlocked").ends_with(option));
        ui.key_down(Key::Right);
        ui.begin_frame(timing, (1_280, 720), report);
        let row = line(ui.overlay(), "> VSync");
        assert_eq!(row, format!("> VSync  < {value}  >"));
        assert_eq!(line(ui.overlay(), "* Unlocked"), format!("* {option}"));
        ui.key_down(Key::Right);
        ui.begin_frame(timing, (1_280, 720), report);
        assert_eq!(line(ui.overlay(), "> VSync"), "> VSync  < Auto  >");
    }
}

#[test]
fn a_cost_the_clock_did_not_see_is_never_shown_as_zero() {
    let unseen = Err("below_clock_resolution");
    let shown = menu(&costs(unseen, unseen));
    assert!(!shown.contains("0.00"), "{shown}");
    assert!(shown.contains("n/a\nn/a"), "{shown}");
    for note in ["CPU: below clock resolution", "GPU: below clock resolution"] {
        assert!(shown.contains(note), "{note} missing from {shown}");
    }
    let shown = menu(&costs(Ok(0.004), Err("unsupported")));
    assert!(shown.contains("<0.01\nn/a"), "{shown}");
    assert!(shown.contains("CPU: scene encoding\nGPU: unsupported"));
}
