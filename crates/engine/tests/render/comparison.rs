use std::rc::Rc;
use std::time::Instant;

use playdqmj1_engine::diagnostics::{LineCosts, OptionCost};
use playdqmj1_engine::{
    Display, DisplayMode, Instance, Overlays, QualityPreset, Resolution, Scale, Scene,
    SettingChange, SettingKind, Settings, Stopwatch, Window,
};
use playdqmj1_gfx::{Mat4, ModelId, TimingState};

use crate::models::{Quad, WHITE, camera, model, scene, texture};
use crate::support::{Fault, Screen, display, picture, source};

const ID: ModelId = ModelId { rom: 1, index: 0 };
const MOST_FRAMES: u32 = 2_000;

fn layered(display: &mut Display, id: ModelId, layers: u8) -> Result<Scene, String> {
    let gray: Vec<u8> = (0..64 * 64).flat_map(|n| [n as u8, 90, 200, 255]).collect();
    let quads: Vec<Quad> = (0..layers)
        .map(|layer| {
            let mut quad = Quad::plain(WHITE, if layer == 0 { 31 } else { 16 });
            quad.texture = Some(texture(id.index as usize, 64, &gray));
            quad.at_depth(f32::from(layer) / 256.0)
        })
        .collect();
    display.insert_model(id, &model(&quads)?);
    let mut scene = scene(Some(camera(1.0)), Some(camera(1.0)));
    scene.instances.push(Instance::new(id, Mat4::IDENTITY));
    Ok(scene)
}

fn filled(display: &mut Display, id: ModelId) -> Result<Scene, String> {
    layered(display, id, 1)
}

fn with(quality: QualityPreset) -> Settings {
    Settings::default().with(SettingChange::Quality(quality))
}

fn frame(display: &mut Display, scene: &Scene, settings: Settings, line: Option<SettingKind>) {
    display.acquire(16.0);
    display.compare(line);
    display.render(scene, settings, Overlays::default());
}

fn compared(
    display: &mut Display,
    scene: &Scene,
    settings: Settings,
    kind: SettingKind,
) -> Result<(LineCosts, u32), String> {
    for frames in 1..MOST_FRAMES {
        frame(display, scene, settings, Some(kind));
        if let Some(line) = display.costs().line(kind) {
            return Ok((*line, frames));
        }
        std::thread::yield_now();
    }
    Err(format!("no costs, {:?}", display.take_events()))
}

fn memory(display: &Display) -> Option<(u32, u64)> {
    let memory = display.report()?.memory;
    Some((memory.textures, memory.allocated_bytes))
}

fn cost(line: &LineCosts, index: usize) -> Result<OptionCost, String> {
    let value = line.values[index].ok_or("not measured")?;
    value.map_err(str::to_owned)
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn qualities_are_measured_side_by_side_whichever_is_shown() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), (640, 480))?;
    let start = Instant::now();
    display.set_stopwatch(Stopwatch::new(move || {
        start.elapsed().as_secs_f64() * 1_000.0
    }));
    let kind = SettingKind::Quality;
    let light = filled(&mut display, ID)?;
    let heavy = layered(&mut display, ModelId { rom: 1, index: 1 }, 12)?;
    let scenes = [(&light, 1), (&heavy, 0)];
    let shown = QualityPreset::ALL.into_iter();
    for (shown, (scene, cheapest)) in shown.flat_map(|q| scenes.map(|scene| (q, scene))) {
        display.resize(Window::Main, 640, 479);
        frame(&mut display, scene, with(shown), Some(kind));
        assert_eq!(display.costs().quality, None);
        display.resize(Window::Main, 640, 480);
        let (line, _) = compared(&mut display, scene, with(shown), kind)?;
        let costs = [cost(&line, 0)?, cost(&line, 1)?, cost(&line, 2)?];
        let gpu_ms = costs.map(|cost| cost.gpu_ms.unwrap_or(f32::NAN));
        assert!(gpu_ms[cheapest..].is_sorted(), "{shown:?} {gpu_ms:?}");
        assert!(costs.iter().all(|cost| cost.cpu_ms.is_ok()), "{costs:?}");
        let pictures = costs.map(|cost| cost.picture.to_string());
        assert_eq!(pictures[0], "256x192, enlarged to 512x384");
        assert_eq!(pictures[1], "640x480");
        assert_eq!(pictures[2], "640x480x4");
    }
    assert_eq!(display.take_events(), Vec::<String>::new());
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_comparison_changes_no_pixel_and_returns_its_memory() -> Result<(), String> {
    for shown in QualityPreset::ALL {
        let screen = Rc::new(Screen::default());
        let mut display = display(&screen, (320, 240))?;
        let scene = filled(&mut display, ID)?;
        let settings = with(shown);
        for _ in 0..3 {
            frame(&mut display, &scene, settings, None);
        }
        for _ in 0..MOST_FRAMES {
            if display.gpu_timing() == Some(TimingState::Idle) {
                break;
            }
            frame(&mut display, &scene, settings, None);
            std::thread::yield_now();
        }
        let (before, reference) = (memory(&display), picture(&display, &screen)?);
        for stopped in [Some(5), None] {
            let mut most = before;
            for frames in 0..MOST_FRAMES {
                if display.costs().quality.is_some() || Some(frames) == stopped {
                    break;
                }
                frame(&mut display, &scene, settings, Some(SettingKind::Quality));
                most = most.max(memory(&display));
                let shown = picture(&display, &screen)?;
                assert_eq!(shown.pixels, reference.pixels, "frame {frames}");
            }
            assert!(most > before, "{most:?} {before:?}");
            assert_eq!(display.costs().quality.is_some(), stopped.is_none());
            frame(&mut display, &scene, settings, None);
            assert_eq!(memory(&display), before, "{shown:?} {stopped:?}");
        }
        assert_eq!(display.take_events(), Vec::<String>::new());
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_line_is_measured_again_only_when_its_picture_changes() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), (320, 240))?;
    let first = filled(&mut display, ID)?;
    let second = filled(&mut display, ModelId { rom: 1, index: 1 })?;
    let line = SettingKind::Quality;
    let high = with(QualityPreset::High);
    let (costs, _) = compared(&mut display, &first, high, line)?;
    let same = [
        with(QualityPreset::Classic),
        high.with(SettingChange::Vsync(playdqmj1_engine::VsyncMode::Unlocked)),
        high,
    ];
    for settings in same {
        frame(&mut display, &first, settings, Some(line));
        frame(&mut display, &first, settings, None);
        assert_eq!(display.costs().quality, Some(costs));
    }
    let split = high.with(SettingChange::Display(DisplayMode::SplitScreen));
    for (scene, settings, size) in [
        (&second, high, (320, 240)),
        (&second, split, (320, 240)),
        (&second, split, (300, 240)),
    ] {
        display.resize(Window::Main, size.0, size.1);
        frame(&mut display, scene, settings, Some(line));
        assert_eq!(display.costs().quality, None, "{settings:?} {size:?}");
        compared(&mut display, scene, settings, line)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_line_is_measured_again_at_another_resolution() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), (320, 240))?;
    let scene = filled(&mut display, ID)?;
    let line = SettingKind::Quality;
    let at = |scale| {
        let change = SettingChange::Resolution(Resolution::Fixed(scale));
        with(QualityPreset::High).with(change)
    };
    let drawn = |line: &LineCosts| cost(line, 1).map(|cost| cost.picture.drawn);
    let (costs, _) = compared(&mut display, &scene, at(Scale::Whole), line)?;
    assert_eq!(drawn(&costs), Ok((320, 240)));
    for _ in 0..MOST_FRAMES {
        frame(&mut display, &scene, at(Scale::Half), Some(line));
        if display.costs().quality != Some(costs) {
            break;
        }
        std::thread::yield_now();
    }
    let (costs, _) = compared(&mut display, &scene, at(Scale::Half), line)?;
    assert_eq!(drawn(&costs), Ok((160, 120)));
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn dual_window_costs_what_both_windows_cost_or_says_that_one_is_missing() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), (640, 480))?;
    let scene = filled(&mut display, ID)?;
    let line = SettingKind::Display;
    let high = with(QualityPreset::High);
    let (costs, _) = compared(&mut display, &scene, high, line)?;
    assert_eq!(costs.values[3], Some(Err("no_window")));
    display
        .attach(
            Window::Secondary,
            source(&Rc::new(Screen::default())),
            (640, 480),
        )
        .map_err(|err| err.to_string())?;
    let dual = high.with(SettingChange::Display(DisplayMode::DualWindow));
    let (costs, _) = compared(&mut display, &scene, dual, line)?;
    let (one, two) = (cost(&costs, 0)?.gpu_ms, cost(&costs, 3)?.gpu_ms);
    assert!(one.is_ok_and(|one| two.is_ok_and(|two| two > one)));
    let classic = with(QualityPreset::Classic);
    let (costs, _) = compared(&mut display, &scene, classic, line)?;
    let equal = [0, 1, 2].map(|index| cost(&costs, index).map(|cost| cost.picture.drawn));
    assert_eq!(equal, [(); 3].map(|()| Ok((256, 192))));
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn values_that_draw_the_same_picture_share_one_measure() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), (320, 240))?;
    let scene = filled(&mut display, ID)?;
    let stacked = Settings::default().with(SettingChange::Display(DisplayMode::ClassicDs));
    let (line, _) = compared(&mut display, &scene, stacked, SettingKind::Quality)?;
    assert_eq!(line.values[0], line.values[1]);
    assert_eq!(line.values[0], line.values[2]);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_gpu_time_that_always_fails_ends_the_comparison_with_its_cause() -> Result<(), String> {
    const WIDER_THAN_A_TEXTURE: u16 = 40_000;
    for shown in [QualityPreset::High, QualityPreset::Ultra] {
        let mut display = display(&Rc::new(Screen::default()), (64, 48))?;
        let mut quad = Quad::plain(WHITE, 31);
        let texels = vec![255; usize::from(WIDER_THAN_A_TEXTURE) * 4];
        quad.texture = Some(texture(0, WIDER_THAN_A_TEXTURE, &texels));
        display.insert_model(ID, &model(&[quad])?);
        let mut scene = scene(Some(camera(1.0)), None);
        scene.instances.push(Instance::new(ID, Mat4::IDENTITY));
        frame(&mut display, &scene, with(shown), None);
        let before = memory(&display);
        let (line, frames) = compared(&mut display, &scene, with(shown), SettingKind::Quality)?;
        assert!(frames < 300, "{shown:?} {frames}");
        for index in 0..QualityPreset::ALL.len() {
            assert_eq!(cost(&line, index)?.gpu_ms, Err("failed"), "{shown:?}");
        }
        for _ in 0..5 {
            frame(
                &mut display,
                &scene,
                with(shown),
                Some(SettingKind::Quality),
            );
            assert_eq!(memory(&display), before, "{shown:?}");
        }
        assert_eq!(display.gpu_timing(), Some(TimingState::Idle));
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_comparison_returns_its_memory_once_no_image_is_shown() -> Result<(), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (320, 240))?;
    let scene = filled(&mut display, ID)?;
    let high = with(QualityPreset::High);
    let line = Some(SettingKind::Quality);
    frame(&mut display, &scene, high, None);
    let before = memory(&display);
    let compare = |display: &mut Display| {
        frame(display, &scene, high, line);
        memory(display) > before
    };
    let skip = |count| {
        let mut faults = screen.faults.borrow_mut();
        faults.extend([Fault::Skipped].repeat(count));
    };
    for _ in 0..3 {
        assert!(compare(&mut display));
        display.resize(Window::Main, 0, 0);
        assert_eq!(memory(&display), before);
        assert!(!compare(&mut display));
        display.resize(Window::Main, 320, 240);
        assert!(compare(&mut display));
        skip(2);
        assert!(compare(&mut display) && compare(&mut display));
        assert!(compare(&mut display));
        skip(3);
        assert!(compare(&mut display) && compare(&mut display));
        assert!(!compare(&mut display));
    }
    assert_eq!(display.costs().quality, None);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_window_lost_during_a_comparison_delays_it_and_does_not_block_it() -> Result<(), String> {
    let screens = [Rc::new(Screen::default()), Rc::new(Screen::default())];
    let mut display = display(&screens[0], (64, 48))?;
    display
        .attach(Window::Secondary, source(&screens[1]), (64, 48))
        .map_err(|err| err.to_string())?;
    let scene = filled(&mut display, ID)?;
    let settings = with(QualityPreset::High).with(SettingChange::Display(DisplayMode::DualWindow));
    let line = SettingKind::Display;
    frame(&mut display, &scene, settings, Some(line));
    screens[0].faults.borrow_mut().push_back(Fault::Lost);
    screens[0].refused_openings.set(8);
    let (costs, frames) = compared(&mut display, &scene, settings, line)?;
    assert_eq!(screens[0].refused_openings.get(), 0);
    assert!(frames > 100, "{frames}");
    for index in 0..4 {
        assert!(cost(&costs, index)?.gpu_ms.is_ok(), "{index}");
    }
    Ok(())
}
