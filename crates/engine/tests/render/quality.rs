use std::rc::Rc;

use playdqmj1_engine::{
    Display, DisplayMode, DrawnPicture, Instance, OutputLimits, OutputMode, Overlays,
    PictureFormat, QualityPreset, Scale, Scene, SettingChange, Settings, Sizing, effective_quality,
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
    let sizing = Sizing::Fixed(Scale::Double);
    let window = |samples| OutputMode::Window { samples, sizing };
    let plain = OutputLimits {
        multisampling: false,
        ..LIMITS
    };
    for (quality, limits, expected) in [
        (QualityPreset::Classic, LIMITS, OutputMode::Classic),
        (QualityPreset::High, LIMITS, window(1)),
        (QualityPreset::Ultra, LIMITS, window(4)),
        (QualityPreset::Ultra, plain, window(1)),
    ] {
        assert_eq!(output_mode(quality, limits, sizing), expected);
    }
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
            sizing: Sizing::Auto(Scale::Whole)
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
