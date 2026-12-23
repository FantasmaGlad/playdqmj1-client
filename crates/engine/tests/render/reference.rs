use std::path::Path;
use std::rc::Rc;

use playdqmj1_engine::{
    Fog, Instance, Light, Overlays, QualityPreset, Scene, SettingChange, Settings,
};
use playdqmj1_gfx::{AddressMode, Mat4, ModelId, OverlayQuad, Vec3};

use crate::models::{Quad, WHITE, camera, model, scene, texture};
use crate::support::{Picture, Screen, display, picture};

const DRAWN_BY: &str = "Mesa lavapipe";
const FARTHEST_PIXEL: u8 = 8;
const BLOCK: usize = 4;
const FARTHEST_BLOCK: u32 = 2 * (BLOCK * BLOCK) as u32;

fn checker() -> Vec<u8> {
    let texels = (0..8u8).flat_map(|y| (0..8u8).map(move |x| (x, y)));
    texels
        .flat_map(|(x, y)| {
            if (x + y) % 4 < 2 {
                [230, 60, 40, 255]
            } else {
                [40, 90 + x * 8, 200, 255]
            }
        })
        .collect()
}

fn cut_out() -> Vec<u8> {
    let texels = (0..8i32).flat_map(|y| (0..8i32).map(move |x| (x * 2 - 7, y * 2 - 7)));
    texels
        .flat_map(|(x, y)| {
            if x * x + y * y < 40 {
                [250, 220, 60, 255]
            } else {
                [0; 4]
            }
        })
        .collect()
}

fn mist() -> Vec<u8> {
    (0..64u8).flat_map(|i| [120, 255, 160, i * 4]).collect()
}

fn quads() -> [Quad; 4] {
    let mut lit = Quad::plain([24, 20, 31], 31);
    lit.lit = true;
    lit.material.lights = 0b0011;
    lit.material.ambient = [6, 6, 8];
    lit.material.specular = [16, 16, 16];
    lit.material.address_s = AddressMode::Repeat;
    lit.material.address_t = AddressMode::Repeat;
    lit.texture = Some(texture(1, 8, &checker()));
    let mut disc = Quad::plain(WHITE, 31);
    disc.texture = Some(texture(2, 8, &cut_out()));
    let mut cloud = Quad::plain(WHITE, 31);
    cloud.texture = Some(texture(3, 8, &mist()));
    cloud.material.fog = true;
    [lit, disc, cloud, Quad::plain([31, 8, 20], 16)]
}

fn turned(angle: f32) -> Mat4 {
    let (sin, cos) = angle.sin_cos();
    Mat4([
        [cos, 0.0, -sin, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [sin, 0.0, cos, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

fn reference_scene() -> Scene {
    let mut scene = scene(Some(camera(4.2)), None);
    scene.params.clear = [0.1, 0.12, 0.2];
    scene.params.fog = Some(Fog {
        color: [0.8, 0.7, 0.6],
        start: 2.0,
        end: 8.0,
    });
    scene.params.lights[0] = Light {
        toward: Vec3::new(0.4, 0.5, 1.0),
        color: [1.0, 0.9, 0.8],
    };
    scene.params.lights[1] = Light {
        toward: Vec3::new(-1.0, 0.2, 0.3),
        color: [0.2, 0.3, 0.6],
    };
    let places = [
        (-0.9, 0.5, -0.4, 0.7),
        (0.9, 0.5, 0.0, -0.4),
        (0.3, -0.3, 0.6, 0.2),
        (-0.6, -0.8, 0.3, -0.6),
    ];
    for (index, (x, y, z, angle)) in (0..).zip(places) {
        let transform = Mat4::translation(x, y, z) * turned(angle) * Mat4::uniform_scale(0.8);
        let id = ModelId { rom: 1, index };
        scene.instances.push(Instance::new(id, transform));
    }
    scene
}

const fn size(quality: QualityPreset) -> (u32, u32) {
    match quality {
        QualityPreset::Classic => (256, 192),
        QualityPreset::High | QualityPreset::Ultra => (128, 96),
    }
}

fn render(quality: QualityPreset) -> Result<(Picture, String), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, size(quality))?;
    for (index, quad) in (0..).zip(quads()) {
        display.insert_model(ModelId { rom: 1, index }, &model(&[quad])?);
    }
    let overlay = [OverlayQuad {
        rect: [4, 84, 40, 8],
        texels: [0, 0, 8, 8],
        color: [255, 255, 255, 160],
    }];
    let settings = Settings::default().with(SettingChange::Quality(quality));
    display.acquire(16.0);
    let overlays = Overlays {
        main: &overlay,
        secondary: &[],
    };
    display.render(&reference_scene(), settings, overlays);
    let adapter = display.adapter().ok_or("no gpu device")?.name.clone();
    Ok((picture(&display, &screen)?, adapter))
}

fn encoded(picture: &Picture) -> Vec<u8> {
    let (width, pixels) = (picture.width, picture.pixels.len());
    let height = pixels / width as usize;
    let mut bytes = format!("P6 {width} {height} 255\n").into_bytes();
    let colors = picture.pixels.iter();
    bytes.extend(colors.flat_map(|[red, green, blue, _]| [*red, *green, *blue]));
    bytes
}

fn distance(actual: &[u8], expected: &[u8], width: usize) -> Option<(u8, u32)> {
    if actual.len() != expected.len() {
        return None;
    }
    let rows = actual.len() / 3 / width;
    let mut blocks = vec![[0_i32; 3]; width.div_ceil(BLOCK) * rows.div_ceil(BLOCK)];
    let mut pixel = 0;
    for (index, (a, b)) in actual.iter().zip(expected).enumerate() {
        let (x, y) = (index / 3 % width, index / 3 / width);
        let block = &mut blocks[y / BLOCK * width.div_ceil(BLOCK) + x / BLOCK];
        block[index % 3] += i32::from(*a) - i32::from(*b);
        pixel = pixel.max(a.abs_diff(*b));
    }
    let sums = blocks.iter().flatten().map(|sum| sum.unsigned_abs());
    Some((pixel, sums.max().unwrap_or(0)))
}

fn matches_reference(quality: QualityPreset) -> Result<(), String> {
    let name = format!("{}.ppm", quality.id());
    let (picture, adapter) = render(quality)?;
    let actual = encoded(&picture);
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/render/reference");
    let expected = std::fs::read(folder.join(&name)).map_err(|err| err.to_string());
    let colors = actual.len() - picture.pixels.len() * 3;
    let far = expected.as_ref().ok().and_then(|expected| {
        let same_size = expected.get(..colors)? == &actual[..colors];
        let width = picture.width as usize;
        same_size.then(|| distance(&actual[colors..], &expected[colors..], width))?
    });
    if far.is_some_and(|(pixel, block)| pixel <= FARTHEST_PIXEL && block <= FARTHEST_BLOCK) {
        return Ok(());
    }
    let written = Path::new(env!("CARGO_TARGET_TMPDIR")).join(&name);
    std::fs::write(&written, actual).map_err(|err| err.to_string())?;
    let cause = match (expected, far) {
        (Err(err), _) => err,
        (_, None) => String::from("the size differs"),
        (_, Some((pixel, block))) => {
            format!("a pixel is {pixel} levels away, the sum of a block {block}")
        }
    };
    let written = written.display();
    Err(format!(
        "{name}: {cause}; expected from {DRAWN_BY}, drawn by {adapter} as {written}"
    ))
}

#[test]
fn a_scattered_rounding_is_near_and_a_shade_or_a_lost_pixel_is_far() {
    let (width, height) = (16, 8);
    let plain = vec![100; width * height * 3];
    let near = |changed: &[u8]| {
        let far = distance(changed, &plain, width);
        far.is_some_and(|(pixel, block)| pixel <= FARTHEST_PIXEL && block <= FARTHEST_BLOCK)
    };
    let rounded = (0..plain.len()).map(|n| if n % 2 == 0 { 104 } else { 96 });
    assert!(near(&rounded.collect::<Vec<u8>>()));
    let shaded = |by: u8| plain.iter().map(|level| level + by).collect::<Vec<u8>>();
    assert!(near(&shaded(2)) && !near(&shaded(3)));
    let mut lost = plain.clone();
    lost[3 * width + 5] = 91;
    assert!(!near(&lost));
    assert_eq!(distance(&plain[3..], &plain, width), None);
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn classic_matches_its_reference_picture() -> Result<(), String> {
    matches_reference(QualityPreset::Classic)
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn high_matches_its_reference_picture() -> Result<(), String> {
    matches_reference(QualityPreset::High)
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn ultra_matches_its_reference_picture() -> Result<(), String> {
    matches_reference(QualityPreset::Ultra)
}
