use std::rc::Rc;

use playdqmj1_engine::{
    Display, DisplayMode, DrawnPicture, Instance, Load, OutputLimits, OutputMode, Overlays,
    PictureFormat, QualityPreset, Scene, SettingChange, Settings, Supersampling, effective_quality,
    output_mode,
};
use playdqmj1_gfx::{Mat4, ModelId};

use crate::models::{Quad, RED, WHITE, camera, model, scene};
use crate::support::{Picture, Screen, display, picture};

const ID: ModelId = ModelId { rom: 1, index: 0 };
const LIMITS: OutputLimits = OutputLimits {
    multisampling: true,
    max_texture_size: 8_192,
};

#[test]
fn each_quality_has_its_own_output() {
    let mode = |quality, limits, double| output_mode(quality, limits, double);
    let window = |samples, scale| OutputMode::Window { samples, scale };
    let plain = OutputLimits {
        multisampling: false,
        ..LIMITS
    };
    assert_eq!(
        mode(QualityPreset::Classic, LIMITS, true),
        OutputMode::Classic
    );
    assert_eq!(mode(QualityPreset::High, LIMITS, true), window(1, 1));
    assert_eq!(mode(QualityPreset::Ultra, LIMITS, false), window(4, 1));
    assert_eq!(mode(QualityPreset::Ultra, LIMITS, true), window(4, 2));
    assert_eq!(mode(QualityPreset::Ultra, plain, false), window(1, 1));
    let classic_screens = Settings::default().with(SettingChange::Display(DisplayMode::ClassicDs));
    assert_eq!(effective_quality(classic_screens), QualityPreset::Classic);
}

#[test]
fn a_drawn_picture_tells_its_size_its_samples_and_its_scaling() {
    let picture = |drawn, samples, shown| DrawnPicture {
        drawn,
        samples,
        shown,
    };
    for (picture, text) in [
        (
            picture((256, 192), 1, (768, 576)),
            "256x192, enlarged to 768x576",
        ),
        (picture((1_280, 720), 1, (1_280, 720)), "1280x720"),
        (picture((1_280, 720), 4, (1_280, 720)), "1280x720x4"),
        (
            picture((2_560, 1_440), 4, (1_280, 720)),
            "2560x1440x4, reduced to 1280x720",
        ),
    ] {
        assert_eq!(picture.to_string(), text);
    }
}

#[test]
fn supersampling_is_bounded_by_the_picture_and_the_texture_size() {
    assert!(LIMITS.allows_supersampling((1_920, 1_080)));
    assert!(!LIMITS.allows_supersampling((2_560, 1_440)));
    let small = OutputLimits {
        max_texture_size: 2_048,
        ..LIMITS
    };
    assert!(small.allows_supersampling((1_024, 768)));
    assert!(!small.allows_supersampling((1_280, 720)));
}

fn trial(costs: [f32; 2]) -> (bool, u64) {
    let load = Load {
        sizes: [Some((1_280, 720)), None],
        triangles: Some(700),
    };
    let mut trial = Supersampling::default();
    let mut samples = 0;
    trial.observe(load, samples, None);
    while trial.is_measuring() {
        samples += 1;
        assert!(samples < 1_000);
        trial.observe(load, samples, Some(costs[usize::from(trial.is_on())]));
        trial.observe(load, samples, Some(f32::MAX));
    }
    let settled = trial.is_on();
    let heavier = Load {
        triangles: Some(1_000),
        ..load
    };
    trial.observe(heavier, samples, None);
    assert!(!trial.is_measuring());
    trial.observe(
        Load {
            triangles: Some(1_100),
            ..load
        },
        samples,
        None,
    );
    assert!(trial.is_measuring());
    assert_eq!(trial.is_on(), settled);
    (settled, samples)
}

#[test]
fn supersampling_stays_only_when_the_gpu_keeps_its_budget() {
    assert_eq!(trial([1.0, 3.5]), (true, 82));
    assert_eq!(trial([1.0, 4.5]), (false, 82));
    assert_eq!(trial([2.5, 1.0]), (false, 41));
}

const SIZES: [Option<(u32, u32)>; 2] = [Some((1_280, 720)), None];

const fn weighing(triangles: u32) -> Load {
    Load {
        sizes: SIZES,
        triangles: Some(triangles),
    }
}

fn settle(trial: &mut Supersampling, load: Load, samples: &mut u64, costs: [f32; 2]) -> u64 {
    let start = *samples;
    trial.observe(load, *samples, None);
    while trial.is_measuring() && *samples < start + 1_000 {
        *samples += 1;
        let cost = costs[usize::from(trial.is_on())];
        trial.observe(load, *samples, Some(cost));
    }
    *samples - start
}

#[test]
fn a_verdict_is_kept_for_each_load_and_an_unknown_load_keeps_the_picture() {
    let (light, other, heavy) = (weighing(700), weighing(1_500), weighing(5_000));
    let mut trial = Supersampling::default();
    let samples = &mut 0;
    assert_eq!(settle(&mut trial, light, samples, [1.0, 3.0]), 82);
    trial.observe(other, *samples, None);
    assert!(trial.is_on() && trial.is_measuring());
    assert_eq!(settle(&mut trial, other, samples, [9.0, 3.5]), 41);
    assert!(trial.is_on());
    assert_eq!(settle(&mut trial, heavy, samples, [9.0, 4.5]), 41);
    assert!(!trial.is_on());
    for (load, double) in [(light, true), (heavy, false), (other, true), (heavy, false)] {
        assert_eq!(settle(&mut trial, load, samples, [9.0; 2]), 0);
        assert_eq!(trial.is_on(), double, "{load:?}");
    }
    trial.stop();
    trial.observe(light, *samples, None);
    assert!(trial.is_measuring() && !trial.is_on());
}

#[test]
fn a_gpu_that_gave_no_time_is_asked_again_for_the_next_load() {
    let mut trial = Supersampling::default();
    let (first, second) = (weighing(700), weighing(1_500));
    trial.observe(first, 0, None);
    for reading in 1..=31 {
        trial.observe(first, reading, None);
    }
    assert!(trial.has_failed());
    trial.observe(second, 31, None);
    trial.observe(first, 31, None);
    assert!(trial.is_measuring() && !trial.is_on());
}

#[test]
fn a_doubled_picture_stops_at_the_sizes_the_limits_allow() {
    let mut trial = Supersampling::default();
    settle(&mut trial, weighing(700), &mut 0, [1.0, 1.0]);
    assert!(trial.is_on());
    for (sizes, doubled) in [
        (SIZES, true),
        ([Some((1_920, 1_080)), None], true),
        ([Some((2_100, 1_100)), None], false),
        ([Some((1_280, 720)), Some((2_100, 1_100))], false),
        ([Some((4_097, 8)), None], false),
    ] {
        assert_eq!(trial.doubles(LIMITS, sizes), doubled, "{sizes:?}");
    }
}

#[test]
fn another_picture_size_is_another_load() {
    let load = |main, second| Load {
        sizes: [Some(main), second],
        triangles: Some(700),
    };
    let settled = load((1_280, 720), None);
    let mut trial = Supersampling::default();
    trial.observe(settled, 0, None);
    assert!(trial.is_trying(settled));
    for other in [
        load((1_280, 721), None),
        load((1_281, 720), None),
        load((1_280, 720), Some((256, 192))),
    ] {
        assert!(!trial.is_trying(other), "{other:?}");
    }
}

#[test]
fn a_trial_ends_when_as_many_readings_fail_as_it_needs() {
    let load = Load {
        sizes: [Some((1_280, 720)), None],
        triangles: Some(700),
    };
    let run = |reading: fn(u64) -> Option<f32>| {
        let mut trial = Supersampling::default();
        let mut readings = 0;
        trial.observe(load, readings, None);
        while trial.is_measuring() && readings < 1_000 {
            readings += 1;
            trial.observe(load, readings, reading(readings));
            trial.observe(load, readings, None);
        }
        (readings, trial.is_on(), trial.has_failed())
    };
    assert_eq!(run(|_| None), (31, false, true));
    assert_eq!(run(|n| (n > 60).then_some(1.0)), (31, false, true));
    assert_eq!(run(|n| (n % 4 != 0).then_some(1.0)), (109, true, false));
}

fn frames(display: &mut Display, scene: &Scene, settings: Settings, count: u32) {
    for _ in 0..count {
        display.acquire(16.0);
        display.render(scene, settings, Overlays::default());
    }
}

fn seen(settings: Settings, size: (u32, u32)) -> Result<(Display, Picture), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, size)?;
    display.insert_model(ID, &model(&[Quad::plain(RED, 31)])?);
    let mut scene = scene(Some(camera(4.0)), None);
    let (sin, cos) = 0.4f32.sin_cos();
    let turned = Mat4([
        [cos, sin, 0.0, 0.0],
        [-sin, cos, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);
    scene.instances.push(Instance::new(ID, turned));
    frames(&mut display, &scene, settings, 1);
    let picture = picture(&display, &screen)?;
    Ok((display, picture))
}

fn framed(quality: QualityPreset, format: PictureFormat) -> Settings {
    Settings::default()
        .with(SettingChange::Quality(quality))
        .with(SettingChange::Format(format))
}

fn slanted(quality: QualityPreset, size: (u32, u32)) -> Result<(Display, Picture), String> {
    seen(framed(quality, PictureFormat::Auto), size)
}

fn shades(picture: &Picture) -> usize {
    let mut reds: Vec<u8> = picture.pixels.iter().map(|[red, ..]| *red).collect();
    reds.sort_unstable();
    reds.dedup();
    reds.len()
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn classic_draws_256_by_192_pixels_and_repeats_them() -> Result<(), String> {
    let (_, native) = slanted(QualityPreset::Classic, (256, 192))?;
    let (_, large) = slanted(QualityPreset::Classic, (600, 400))?;
    assert_eq!(shades(&native), 2);
    for y in 0..384 {
        for x in 0..512 {
            let (small, big) = (native.at(x / 2, y / 2), large.at(44 + x, 8 + y));
            assert_eq!(small, big, "{x} {y}");
        }
    }
    assert_eq!(large.at(43, 200), [0, 0, 0]);
    Ok(())
}

fn fixed(id: &str) -> Result<PictureFormat, String> {
    PictureFormat::from_id(id).ok_or_else(|| format!("{id} is refused"))
}

fn wide_scene(settings: Settings, size: (u32, u32)) -> Result<Picture, String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, size)?;
    display.insert_model(ID, &model(&[Quad::plain(RED, 31)])?);
    let mut scene = scene(Some(camera(6.0)), None);
    let (sin, cos) = 0.4f32.sin_cos();
    for step in -9i8..=9 {
        let (x, y) = (f32::from(step) * 2.3, f32::from(step % 4) * 1.4);
        let placed = Mat4([
            [cos, sin, 0.0, 0.0],
            [-sin, cos, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [x, y, 0.0, 1.0],
        ]);
        scene.instances.push(Instance::new(ID, placed));
    }
    frames(&mut display, &scene, settings, 1);
    picture(&display, &screen)
}

fn lit(picture: &Picture, columns: core::ops::Range<u32>, rows: core::ops::Range<u32>) -> usize {
    let cells = rows.flat_map(|y| columns.clone().map(move |x| (x, y)));
    cells.filter(|(x, y)| picture.at(*x, *y) != [0; 3]).count()
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_classic_format_adds_scene_around_the_exact_picture_of_the_console() -> Result<(), String> {
    let console = wide_scene(
        framed(QualityPreset::Classic, PictureFormat::Auto),
        (256, 192),
    )?;
    for (id, (width, height)) in [
        ("16:9", (342, 192)),
        ("21:9", (448, 192)),
        ("32:9", (682, 192)),
        ("1:1", (256, 256)),
        ("9:16", (256, 456)),
    ] {
        let settings = framed(QualityPreset::Classic, fixed(id)?);
        let picture = wide_scene(settings, (width, height))?;
        let (left, top) = ((width - 256) / 2, (height - 192) / 2);
        for y in 0..192 {
            for x in 0..256 {
                let (here, there) = (picture.at(left + x, top + y), console.at(x, y));
                assert_eq!(here, there, "{id} {x} {y}");
            }
        }
        let whole = lit(&picture, 0..width, 0..height);
        assert!(whole > lit(&console, 0..256, 0..192), "{id} adds nothing");
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_fixed_format_leaves_the_rest_of_the_window_dark_at_every_quality() -> Result<(), String> {
    for quality in QualityPreset::ALL {
        let settings = framed(quality, fixed("4:3")?);
        let picture = wide_scene(settings, (1_024, 384))?;
        assert_eq!(lit(&picture, 0..256, 0..384), 0, "{quality:?}");
        assert_eq!(lit(&picture, 768..1_024, 0..384), 0, "{quality:?}");
        assert!(lit(&picture, 256..300, 0..384) > 0, "{quality:?}");
        assert!(lit(&picture, 724..768, 0..384) > 0, "{quality:?}");
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn ultra_smooths_the_edges_that_high_leaves_sharp() -> Result<(), String> {
    let (_, high) = slanted(QualityPreset::High, (256, 192))?;
    let (display, ultra) = slanted(QualityPreset::Ultra, (256, 192))?;
    assert_eq!(shades(&high), 2);
    assert_eq!(shades(&ultra), 5);
    assert_eq!(
        display.output(),
        Some(OutputMode::Window {
            samples: 4,
            scale: 1
        })
    );
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_quality_change_keeps_the_model_loaded() -> Result<(), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (256, 192))?;
    let quad = Quad::plain(WHITE, 31).textured(0, &[[255; 4]; 4]);
    display.insert_model(ID, &model(&[quad])?);
    let mut scene = scene(Some(camera(1.0)), None);
    scene.instances.push(Instance::new(ID, Mat4::IDENTITY));
    for quality in QualityPreset::ALL {
        frames(
            &mut display,
            &scene,
            framed(quality, PictureFormat::Auto),
            2,
        );
        assert!(display.has_model(ID));
        assert_eq!(picture(&display, &screen)?.at(128, 96), [255; 3]);
    }
    assert_eq!(display.take_events(), Vec::<String>::new());
    Ok(())
}
