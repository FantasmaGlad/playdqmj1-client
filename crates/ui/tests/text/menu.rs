use playdqmj1_engine::diagnostics::{
    Costs, FramePeriods, LineCosts, OptionCost, PeriodConditions, Reading,
};
use playdqmj1_engine::{
    DisplayMode, DrawnPicture, FIFO_ONLY, FrameLimit, FrameRate, Key, PlatformReport,
    QualityPreset, RenderedFrame, Resolution, ResolutionReport, Scale, Session, SettingChange,
    SettingKind, Settings, VsyncMode,
};
use playdqmj1_gfx::OverlayQuad;
use playdqmj1_ui::{
    EscMenu, FontAtlas, FrameTiming, Frontend, MenuLayout, MenuView, Painter, REFUSED,
};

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
        resolution: &ResolutionReport::default(),
        rate: Ok(2_000.0),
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

const TIMING: FrameTiming = FrameTiming {
    dt_ms: 20.0,
    cpu_ms: 1.0,
    acquire_ms: None,
};

const fn report_of_the_platform() -> PlatformReport {
    PlatformReport::new("native", "tick_frame")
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
fn vsync_shows_the_period_of_a_frame_and_no_cost() {
    let unlocked = Settings::default().with(SettingChange::Vsync(VsyncMode::Unlocked));
    let costs = costs(Ok(1.11), Ok(2.22));
    let mut periods = FramePeriods::default();
    for frame_index in 0..2_000 {
        let conditions = PeriodConditions::default();
        periods.record(unlocked, conditions, frame_index, Ok(0.5));
    }
    let quads = drawn_in(unlocked, &costs, &periods, 4);
    assert_eq!(line(&quads, "Auto"), "Auto  not measured");
    assert_eq!(line(&quads, "* Unlocked"), "* Unlocked  0.50");
    let limit = |settings: Settings| text(&drawn_in(settings, &costs, &periods, 5));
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
    for _ in 0..4 {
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
        for _ in 0..4 {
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

fn resolutions(settings: Settings, resolution: &ResolutionReport) -> Vec<OverlayQuad> {
    let view = MenuView {
        settings,
        costs: &Costs::default(),
        periods: &FramePeriods::default(),
        resolution,
        rate: Ok(2_000.0),
        picture: Some(PICTURE),
        unlocked_gap: None,
        rom: None,
        model: None,
        music: None,
    };
    let mut painter = Painter::new(FontAtlas::embedded());
    let mut menu = EscMenu::default();
    for _ in 0..3 {
        menu.handle(Key::Down, settings);
    }
    menu.draw(&mut painter, view, &MenuLayout::for_surface((1_280, 720)));
    painter.quads().to_vec()
}

#[test]
fn the_resolution_shows_its_picture_its_time_and_the_values_the_gpu_refuses() {
    let fixed = |scale| {
        let change = SettingChange::Resolution(Resolution::Fixed(scale));
        Settings::default().with(change)
    };
    let mut report = ResolutionReport {
        scale: Ok(Scale::OneAndHalf),
        target_ms: Err("fixed_resolution"),
        ..ResolutionReport::default()
    };
    report.gpu_ms[Scale::Whole.index()] = Some(1.25);
    report.gpu_ms[Scale::OneAndHalf.index()] = Some(2.75);
    report.gaps[Scale::Double.index()] = Some("out_of_memory");
    let quads = resolutions(fixed(Scale::OneAndHalf), &report);
    for (start, expected) in [
        ("> Render", "> Render  < 150%  >"),
        ("Render", "Render  GPU ms"),
        ("75%", "75%  not measured"),
        ("100%", "100%  1.25"),
        ("* 150%", "* 150%  2.75"),
        ("200%", "200% n/a (out of memory)"),
        ("Menus keep", "Menus keep the screen size"),
        ("256x192,", "256x192, enlarged to 768x576"),
    ] {
        assert_eq!(line(&quads, start), expected, "{}", text(&quads));
    }
    let gray = quads.iter().filter(|quad| quad.color == REFUSED).count();
    assert_eq!(gray, "200%n/a(outofmemory)".len());
    let quads = resolutions(fixed(Scale::Double), &report);
    assert_eq!(
        line(&quads, "> Render"),
        "> Render  < 200% n/a (out of memory)  >"
    );
}

#[test]
fn auto_shows_its_step_and_its_target_or_why_it_does_not_move() {
    let auto = |scale, target_ms| {
        let report = ResolutionReport {
            scale,
            target_ms,
            ..ResolutionReport::default()
        };
        let quads = resolutions(Settings::default(), &report);
        (line(&quads, "> Render"), text(&quads))
    };
    let (row, shown) = auto(Ok(Scale::TwoThirds), Ok(10.0));
    assert_eq!(row, "> Render  < Auto 67%  >");
    assert!(shown.contains("Auto aims at 100.00 FPS"), "{shown}");
    for cause in ["unsupported", "not reported", "pending"] {
        let (row, shown) = auto(
            Ok(Scale::Whole),
            Err(match cause {
                "not reported" => "not_reported",
                cause => cause,
            }),
        );
        assert_eq!(row, "> Render  < Auto 100%  >");
        assert!(shown.contains(&format!("Auto at 100%: {cause}")), "{shown}");
    }
}

#[test]
fn a_console_picture_refuses_every_resolution_and_shows_its_own_time() {
    let classic = SettingChange::Quality(QualityPreset::Classic);
    let console = SettingChange::Display(DisplayMode::ClassicDs);
    let double = SettingChange::Resolution(Resolution::Fixed(Scale::Double));
    let mut report = ResolutionReport {
        scale: Err("console_picture"),
        target_ms: Err("console_picture"),
        ..ResolutionReport::default()
    };
    for (change, way_out) in [
        (classic, "Another Quality frees it"),
        (console, "Another Display frees it"),
    ] {
        let settings = Settings::default().with(change);
        report.console_gpu_ms = None;
        let quads = resolutions(settings, &report);
        assert_eq!(line(&quads, "* Classic"), "* Classic  not measured");
        report.console_gpu_ms = Some(0.25);
        let quads = resolutions(settings.with(double), &report);
        for (start, expected) in [
            ("> Render", "> Render  < 200% n/a (console picture)  >"),
            ("Render", "Render  GPU ms"),
            ("* Classic", "* Classic  0.25"),
            ("Classic keeps", "Classic keeps console pixels"),
            ("Another", way_out),
        ] {
            assert_eq!(line(&quads, start), expected, "{}", text(&quads));
        }
        assert!(!text(&quads).contains("150%"), "{}", text(&quads));
        let gray = quads.iter().filter(|quad| quad.color == REFUSED).count();
        assert_eq!(gray, "200%n/a(consolepicture)".len());
    }
}

#[test]
fn a_console_picture_names_each_setting_that_keeps_it() {
    let settings = Settings::default()
        .with(SettingChange::Quality(QualityPreset::Classic))
        .with(SettingChange::Display(DisplayMode::ClassicDs));
    let quads = resolutions(settings, &ResolutionReport::default());
    let shown = text(&quads);
    assert!(shown.contains("Change Display and Quality"), "{shown}");
    assert!(!shown.contains("frees it"), "{shown}");
}

#[test]
fn a_console_picture_keeps_the_resolution_chosen_for_the_others() {
    let mut ui = Frontend::new(Session::new(0));
    let chosen = Resolution::Fixed(Scale::OneAndHalf);
    ui.session.apply(SettingChange::Resolution(chosen));
    ui.session
        .apply(SettingChange::Quality(QualityPreset::Classic));
    ui.key_down(Key::Escape);
    for _ in 0..3 {
        ui.key_down(Key::Down);
    }
    for key in [Key::Left, Key::Right, Key::Enter] {
        assert_eq!(ui.key_down(key), None);
        assert_eq!(ui.session.settings().resolution, chosen);
    }
    ui.session
        .apply(SettingChange::Quality(QualityPreset::High));
    assert!(ui.key_down(Key::Right).is_some());
    let next = Resolution::Fixed(Scale::Double);
    assert_eq!(ui.session.settings().resolution, next);
}

#[test]
fn auto_without_a_target_shows_no_time_as_its_own() {
    let mut report = ResolutionReport {
        scale: Ok(Scale::Whole),
        target_ms: Ok(16.0),
        ..ResolutionReport::default()
    };
    report.gpu_ms[Scale::Whole.index()] = Some(1.25);
    let auto = |report: &ResolutionReport| {
        let quads = resolutions(Settings::default(), report);
        line(&quads, "* Auto")
    };
    assert_eq!(auto(&report), "* Auto  1.25");
    report.target_ms = Err("not_reported");
    assert_eq!(auto(&report), "* Auto  not measured");
}

#[test]
fn a_refused_resolution_gives_the_previous_one_back_to_the_menu() {
    let mut ui = Frontend::new(Session::new(0));
    let resolution = |scale| SettingChange::Resolution(Resolution::Fixed(scale));
    ui.session.apply(resolution(Scale::Double));
    ui.key_down(Key::Escape);
    for _ in 0..3 {
        ui.key_down(Key::Down);
    }
    let mut report = ResolutionReport::default();
    report.gaps[Scale::Double.index()] = Some("out_of_memory");
    ui.follow_resolution(report, Some(Resolution::Fixed(Scale::Whole)));
    ui.begin_frame(TIMING, (1_280, 720), report_of_the_platform);
    assert_eq!(line(ui.overlay(), "> Render"), "> Render  < 100%  >");
    let refused = "200% n/a (out of memory)";
    assert_eq!(line(ui.overlay(), "200%"), refused);
    ui.follow_resolution(report, None);
    let kept = Resolution::Fixed(Scale::Whole);
    assert_eq!(ui.session.settings().resolution, kept);
}

#[test]
fn the_rate_reached_is_the_one_of_the_images_presented() {
    let mut ui = Frontend::new(Session::new(0));
    ui.key_down(Key::Escape);
    for _ in 0..5 {
        ui.key_down(Key::Down);
    }
    for _ in 0..100 {
        ui.begin_frame(TIMING, (1_280, 720), report_of_the_platform);
        let mut frame = RenderedFrame::default();
        frame.stats.overlay_triangles = Some(1);
        ui.end_frame((1_280, 720), frame);
    }
    assert_eq!(line(ui.overlay(), "Reached"), "Reached: 50.00 FPS");
}

#[test]
fn the_period_of_another_resolution_is_measured_again() {
    let mut ui = Frontend::new(Session::new(0));
    ui.key_down(Key::Escape);
    for _ in 0..4 {
        ui.key_down(Key::Down);
    }
    let mut run = |scale, frames| {
        let change = SettingChange::Resolution(Resolution::Fixed(scale));
        ui.session.apply(change);
        for _ in 0..frames {
            ui.begin_frame(TIMING, (1_280, 720), report_of_the_platform);
            ui.end_frame((1_280, 720), RenderedFrame::default());
        }
        ui.session.periods.get(VsyncMode::Auto)
    };
    assert_eq!(run(Scale::Half, 40), Some(20.0));
    assert_eq!(run(Scale::Double, 1), None);
    assert_eq!(run(Scale::Double, 40), Some(20.0));
}

#[test]
fn the_arrows_step_over_the_values_the_gpu_refuses() {
    let mut ui = Frontend::new(Session::new(0));
    ui.key_down(Key::Escape);
    for _ in 0..3 {
        ui.key_down(Key::Down);
    }
    for scale in [Scale::Half, Scale::OneAndHalf, Scale::Double] {
        ui.session.resolution.gaps[scale.index()] = Some("too_large");
    }
    let mut chosen = |key| {
        ui.key_down(key);
        ui.session.settings().resolution
    };
    let fixed = Resolution::Fixed;
    assert_eq!(chosen(Key::Left), fixed(Scale::Whole));
    assert_eq!(chosen(Key::Right), Resolution::Auto);
    assert_eq!(chosen(Key::Right), fixed(Scale::TwoThirds));
    assert_eq!(chosen(Key::Left), Resolution::Auto);
}

#[test]
fn the_limit_shows_the_rate_reached_and_the_one_stable_holds() {
    let stable = |vsync| {
        Settings::default()
            .with(SettingChange::Vsync(vsync))
            .with(SettingChange::Limit(FrameLimit::Stable))
    };
    let shown = |settings: Settings, rate, is_gpu_timed, unlocked_gap| {
        let report = ResolutionReport {
            stable: FrameRate::new(480).ok_or("other_limit"),
            is_gpu_timed,
            ..ResolutionReport::default()
        };
        let view = MenuView {
            settings,
            costs: &Costs::default(),
            periods: &FramePeriods::default(),
            resolution: &report,
            rate,
            picture: Some(PICTURE),
            unlocked_gap,
            rom: None,
            model: None,
            music: None,
        };
        let mut painter = Painter::new(FontAtlas::embedded());
        let mut menu = EscMenu::default();
        for _ in 0..5 {
            menu.handle(Key::Down, settings);
        }
        menu.draw(&mut painter, view, &MenuLayout::for_surface((1_280, 720)));
        painter.quads().to_vec()
    };
    let free = stable(VsyncMode::Unlocked);
    let quads = shown(free, Ok(476.5), true, None);
    assert_eq!(line(&quads, "> Max FPS"), "> Max FPS < Stable  >");
    assert_eq!(line(&quads, "Reached"), "Reached: 476.50 FPS");
    assert_eq!(line(&quads, "Stable holds"), "Stable holds 480 FPS");
    assert!(!text(&quads).contains("GPU not timed"));
    let quads = shown(free, Err("not_enough_frames"), false, None);
    assert_eq!(line(&quads, "Reached"), "Reached: not measured");
    assert!(text(&quads).contains("GPU not timed: CPU time only"));
    for (vsync, gap, reason) in [
        (VsyncMode::Auto, None, "vsync on"),
        (VsyncMode::Unlocked, Some(FIFO_ONLY), "fifo only"),
    ] {
        let quads = shown(stable(vsync), Ok(60.0), true, gap);
        let row = line(&quads, "> Max FPS");
        assert_eq!(row, format!("> Max FPS < Stable n/a ({reason})  >"));
        assert!(text(&quads).contains("Stable needs VSync off"));
        let gray = quads.iter().filter(|quad| quad.color == REFUSED).count();
        assert!(gray > "StableneedsVSyncoff".len(), "{gray}");
    }
}
