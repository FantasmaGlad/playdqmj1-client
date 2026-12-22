use playdqmj1_engine::diagnostics::{CostConditions, CostTable, FrameCost, GpuReading, Reading};
use playdqmj1_engine::{
    DisplayMode, FIFO_ONLY, Key, PlatformReport, Session, SettingChange, Settings,
};
use playdqmj1_gfx::OverlayQuad;
use playdqmj1_ui::{EscMenu, FontAtlas, FrameTiming, Frontend, MenuLayout, MenuView, Painter};

use crate::reader::{line, runs, text};

fn measure(costs: &mut CostTable, settings: Settings, cpu_ms: Reading, gpu_ms: Reading) {
    for frame_index in 0..100 {
        let frame = FrameCost {
            frame_index,
            dt_ms: 20.0,
            cpu_ms,
            gpu: GpuReading {
                ms: gpu_ms,
                sample: frame_index,
            },
        };
        costs.record(settings, CostConditions::default(), frame);
    }
}

fn costs(cpu_ms: Reading, gpu_ms: Reading) -> CostTable {
    let mut costs = CostTable::default();
    measure(&mut costs, Settings::default(), cpu_ms, gpu_ms);
    costs
}

fn drawn(costs: &CostTable) -> Vec<OverlayQuad> {
    let view = MenuView {
        settings: Settings::default(),
        costs,
        cpu_scope: "tick_frame",
        unlocked_gap: None,
        rom: None,
        model: None,
        music: None,
    };
    let mut painter = Painter::new(FontAtlas::embedded());
    let layout = MenuLayout::for_surface((1_280, 720));
    EscMenu::default().draw(&mut painter, view, &layout);
    painter.quads().to_vec()
}

fn menu(costs: &CostTable) -> String {
    text(&drawn(costs))
}

#[test]
fn each_option_shows_its_own_times_under_their_titles() {
    let classic = SettingChange::Display(DisplayMode::ClassicDs);
    let mut costs = costs(Ok(1.11), Ok(2.22));
    let settings = Settings::default().with(classic);
    measure(&mut costs, settings, Ok(3.33), Ok(4.44));
    let quads = drawn(&costs);
    for (start, expected) in [
        ("* Adaptive", "* Adaptive  1.11  2.22"),
        ("Classic DS 256x192", "Classic DS 256x192  3.33  4.44"),
        ("Split Screen", "Split Screen  not measured yet"),
        ("Dual Window", "Dual Window  not measured yet"),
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
fn an_unlocked_mode_the_surface_refuses_is_shown_with_its_reason() {
    let timing = FrameTiming {
        dt_ms: 20.0,
        cpu_ms: 1.0,
        acquire_ms: None,
    };
    for (unlocked_mode, value, option) in [
        (Ok("mailbox"), "Unlocked", "Unlocked  not measured yet"),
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
        ui.key_down(Key::Escape);
        ui.key_down(Key::Down);
        ui.key_down(Key::Down);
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
    assert!(shown.contains("CPU: tick frame\nGPU: unsupported"));
}
