use std::rc::Rc;

use playdqmj1_engine::{
    Display, Instance, LoadedModel, Overlays, QualityPreset, Scene, SettingChange, Settings,
};
use playdqmj1_gfx::{
    AdapterChoice, AddressMode, DsPipeline, FilterMode, GpuContext, GpuModel, Mat4, ModelId,
    TextureCache, UpscaleBudget, wgpu,
};

use crate::models::{Quad, WHITE, camera, model, scene, texture};
use crate::support::{FORMAT, Picture, Screen, display, finish, picture};

const ID: ModelId = ModelId { rom: 1, index: 0 };
const PIXEL_ALIGNED_DISTANCE: f32 = 3.621_32;
const TEXEL_PIXELS: usize = 8;

fn draw(quad: Quad, clear: f64, quality: QualityPreset) -> Result<(Display, Picture), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (256, 192))?;
    display.insert_model(ID, &model(&[quad])?);
    let mut scene: Scene = scene(Some(camera(PIXEL_ALIGNED_DISTANCE)), None);
    scene.params.clear = [clear; 3];
    scene.instances.push(Instance::new(ID, Mat4::IDENTITY));
    let settings = Settings::default().with(SettingChange::Quality(quality));
    display.acquire(16.0);
    display.render(&scene, settings, Overlays::default());
    let picture = picture(&display, &screen)?;
    assert_eq!(display.take_events(), Vec::<String>::new());
    Ok((display, picture))
}

fn pattern(size: u16, texel: impl Fn(u16, u16) -> [u8; 4]) -> Vec<u8> {
    let rows = (0..size).flat_map(|y| (0..size).map(move |x| (x, y)));
    rows.flat_map(|(x, y)| texel(x, y)).collect()
}

fn near(a: [u8; 3], b: [u8; 3], tolerance: u8) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= tolerance)
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn transparent_texels_leave_no_dark_edge_in_any_quality() -> Result<(), String> {
    let disc = pattern(16, |x, y| {
        let (dx, dy) = (i32::from(x) * 2 - 15, i32::from(y) * 2 - 15);
        if dx * dx + dy * dy < 140 {
            [255; 4]
        } else {
            [0; 4]
        }
    });
    for quality in QualityPreset::ALL {
        let mut quad = Quad::plain(WHITE, 31);
        quad.texture = Some(texture(1, 16, &disc));
        let (_, over_white) = draw(quad.clone(), 1.0, quality)?;
        let dark = over_white
            .pixels
            .iter()
            .filter(|[red, green, blue, _]| *red.min(green).min(blue) < 253)
            .count();
        assert_eq!(dark, 0, "{quality:?}");
        let (_, over_black) = draw(quad, 0.0, quality)?;
        assert_eq!(over_black.at(128, 96), [255; 3], "{quality:?}");
        assert_eq!(over_black.at(66, 34), [0; 3], "{quality:?}");
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn an_upscaled_texture_continues_across_its_repeated_border() -> Result<(), String> {
    let stripes = pattern(8, |x, y| {
        if (x + y) % 4 < 2 {
            [240, 40, 40, 255]
        } else {
            [40, 40, 240, 255]
        }
    });
    let mut quad = Quad::plain(WHITE, 31);
    quad.material.address_s = AddressMode::Repeat;
    quad.material.address_t = AddressMode::Repeat;
    quad.texture = Some(texture(1, 8, &stripes));
    let (_, repeated) = draw(quad.clone(), 0.0, QualityPreset::Ultra)?;
    quad.material.address_s = AddressMode::Clamp;
    let (_, clamped) = draw(quad, 0.0, QualityPreset::Ultra)?;
    let mut torn = 0;
    for y in 40..150 {
        for x in 66..126 {
            let shifted = |picture: &Picture| near(picture.at(x, y), picture.at(x + 64, y), 3);
            assert!(shifted(&repeated), "{x} {y}");
            torn += u32::from(!shifted(&clamped));
        }
    }
    assert!(torn > 50, "{torn}");
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn an_upscaled_diagonal_is_sharp_and_a_ramp_stays_smooth() -> Result<(), String> {
    let diagonal = pattern(16, |x, y| if x > y { [255; 4] } else { [0, 0, 0, 255] });
    let mut quad = Quad::plain(WHITE, 31);
    quad.texture = Some(texture(1, 16, &diagonal));
    let (_, high) = draw(quad.clone(), 0.0, QualityPreset::High)?;
    let (_, ultra) = draw(quad.clone(), 0.0, QualityPreset::Ultra)?;
    let widest = |picture: &Picture| {
        let blurred = |y: u32| {
            (66..190)
                .filter(|x| (13..=242).contains(&picture.at(*x, y)[0]))
                .count()
        };
        (60..130).map(blurred).max()
    };
    let (high, ultra) = (widest(&high), widest(&ultra));
    assert!(
        high > Some(TEXEL_PIXELS) && ultra < Some(TEXEL_PIXELS),
        "{high:?} {ultra:?}"
    );
    let ramp = pattern(16, |x, _| {
        let level = (x * 16) as u8;
        [level, level, level, 255]
    });
    quad.texture = Some(texture(2, 16, &ramp));
    let (_, ramp) = draw(quad, 0.0, QualityPreset::Ultra)?;
    for x in 72..180 {
        let step = ramp.at(x + 1, 96)[0].abs_diff(ramp.at(x, 96)[0]);
        assert!(step <= 5, "{x}: {step}");
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn textures_are_upscaled_only_once_the_detailed_filter_is_set() -> Result<(), String> {
    const COST: u64 = 1 << 20;
    let request =
        GpuContext::request_adapter(GpuContext::new_instance(), None, AdapterChoice::Software);
    let ctx = finish(request).map_err(|err| err.to_string())?;
    let mut pipeline = DsPipeline::new(&ctx.device, FORMAT);
    let mut cache = TextureCache::new(&ctx);
    let mut quad = Quad::plain(WHITE, 31);
    quad.texture = Some(texture(1, 8, &pattern(8, |x, _| [x as u8, 0, 0, 255])));
    let loaded = model(&[quad])?;
    let images = &loaded.textures.images;
    let mut model = GpuModel::upload(&ctx, &mut cache, 1, &loaded.mesh, images).ok_or("empty")?;
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for (filter, upscales) in [
        (None, false),
        (Some(FilterMode::LinearSmooth), false),
        (Some(FilterMode::Detailed), true),
        (Some(FilterMode::Detailed), false),
    ] {
        if let Some(filter) = filter {
            model.add_filter(&ctx, &mut pipeline, filter);
        }
        let mut budget = UpscaleBudget {
            cost: COST,
            bytes: u64::MAX,
            may_grow: false,
        };
        let shared = (&mut pipeline, &mut cache);
        model.upscale_textures(&ctx, shared, &mut encoder, &mut budget);
        assert_eq!(budget.cost < COST, upscales, "{filter:?}");
        let bound = |filter| model.material_group(0, filter).is_some();
        assert!(filter.is_none_or(bound), "{filter:?}");
        assert_eq!(FilterMode::ALL.into_iter().any(bound), filter.is_some());
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn textures_are_upscaled_over_several_frames_and_once() -> Result<(), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (64, 48))?;
    let gray = pattern(256, |x, y| [(x ^ y) as u8, 0, 0, 255]);
    let quads: Vec<Quad> = (0..4)
        .map(|id| {
            let mut quad = Quad::plain(WHITE, 31);
            quad.texture = Some(texture(id, 256, &gray));
            quad
        })
        .collect();
    display.insert_model(ID, &model(&quads)?);
    let mut scene = scene(Some(camera(4.0)), None);
    scene.instances.push(Instance::new(ID, Mat4::IDENTITY));
    let mut textures = Vec::new();
    for _ in 0..6 {
        display.acquire(16.0);
        display.render(&scene, Settings::default(), Overlays::default());
        textures.push(display.report().ok_or("report")?.memory.textures);
    }
    let first = textures[0];
    assert_eq!(textures, [0, 1, 2, 3, 3, 3].map(|more| first + more));
    Ok(())
}

const LARGE: u16 = 512;
const MODES: [AddressMode; 3] = [AddressMode::Clamp, AddressMode::Repeat, AddressMode::Mirror];

fn every_way_to_repeat(index: u32, count: usize) -> Result<LoadedModel, String> {
    let pixels = vec![255; usize::from(LARGE) * usize::from(LARGE) * 4];
    let quads: Vec<Quad> = (0..count)
        .map(|n| {
            let mut quad = Quad::plain(WHITE, 31);
            quad.material.address_s = MODES[n / 3];
            quad.material.address_t = MODES[n % 3];
            quad.texture = Some(texture(index as usize, LARGE, &pixels));
            quad
        })
        .collect();
    model(&quads)
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn upscaled_copies_stop_at_the_memory_of_the_models_and_say_so() -> Result<(), String> {
    const BUDGET: u64 = 128 << 20;
    let copy: u64 = (0..12)
        .map(|level| (2_048 >> level) * (2_048 >> level) * 4)
        .sum();
    let mut display = display(&Rc::new(Screen::default()), (64, 48))?;
    let bytes = |display: &Display| display.report().map_or(0, |r| r.memory.allocated_bytes);
    let mut scene = scene(Some(camera(4.0)), None);
    for (index, ways, copies) in [(0, 9, 5), (1, 5, 5), (2, 1, 1)] {
        let id = ModelId { rom: 1, index };
        display.insert_model(id, &every_way_to_repeat(index, ways)?);
        scene.instances = vec![Instance::new(id, Mat4::IDENTITY)];
        let mut most = 0;
        for _ in 0..12 {
            display.acquire(16.0);
            let stats = display.render(&scene, Settings::default(), Overlays::default());
            assert_eq!(
                stats.scene.map(|scene| scene.triangles),
                Some(2 * ways as u32)
            );
            most = most.max(bytes(&display));
        }
        assert!(most < BUDGET + (1 << 20), "{index}: {most}");
        assert!(
            bytes(&display) > copies * copy,
            "{index}: {}",
            bytes(&display)
        );
        let expected = (ways as u64 > copies).then(|| {
            String::from(
                "model 0 of rom 1: 4 materials without an upscaled texture, \
                 the models would take more than 128 MiB",
            )
        });
        assert_eq!(display.take_events(), Vec::from_iter(expected), "{index}");
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn one_texture_is_upscaled_apart_for_each_way_to_repeat_it() -> Result<(), String> {
    let split = pattern(8, |x, y| {
        [[255, 0, 0, 255], [0, 0, 255, 255]][usize::from(x < 4 || y < 4)]
    });
    let quad = |s, t| {
        let mut quad = Quad::plain(WHITE, 31);
        (quad.material.address_s, quad.material.address_t) = (s, t);
        quad.texture = Some(texture(1, 8, &split));
        quad
    };
    let ways = MODES.map(|s| MODES.map(|t| (s, t)));
    let ways = ways.as_flattened();
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (256, 192))?;
    let mut scene = scene(Some(camera(PIXEL_ALIGNED_DISTANCE)), None);
    let mut shared = Vec::new();
    for (index, (s, t)) in (0..).zip(ways) {
        let id = ModelId { rom: 1, index };
        display.insert_model(id, &model(&[quad(*s, *t)])?);
        scene.instances = vec![Instance::new(id, Mat4::IDENTITY)];
        display.acquire(16.0);
        display.render(&scene, Settings::default(), Overlays::default());
        shared.push(picture(&display, &screen)?.pixels);
    }
    for ((s, t), shared) in ways.iter().zip(&shared) {
        let (_, alone) = draw(quad(*s, *t), 0.0, QualityPreset::Ultra)?;
        assert!(alone.pixels == *shared, "{s:?} {t:?}");
    }
    assert!(shared[0] != shared[4], "the border must depend on the mode");
    Ok(())
}

fn far_away(quads: &[Quad], distance: f32, clear: f64, frames: u32) -> Result<Picture, String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (256, 192))?;
    display.insert_model(ID, &model(quads)?);
    let mut scene = scene(Some(camera(distance)), None);
    scene.params.clear = [clear; 3];
    scene.instances.push(Instance::new(ID, Mat4::IDENTITY));
    for _ in 0..frames {
        display.acquire(16.0);
        let settings = Settings::default().with(SettingChange::Quality(QualityPreset::Ultra));
        display.render(&scene, settings, Overlays::default());
    }
    assert_eq!(display.take_events(), Vec::<String>::new());
    picture(&display, &screen)
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_fine_pattern_seen_from_far_away_is_its_mean() -> Result<(), String> {
    let checks = pattern(64, |x, y| {
        [[0, 0, 0, 255], [255; 4]][usize::from((x + y) % 2 == 0)]
    });
    let mut quad = Quad::plain(WHITE, 31);
    quad.texture = Some(texture(1, 64, &checks));
    for distance in [14.0, 23.7, 31.3] {
        let picture = far_away(&[quad.clone()], distance, 0.0, 3)?;
        let lit = |(x, y): &(u32, u32)| picture.at(*x, *y) != [0; 3];
        let cells = (0..192).flat_map(|y| (0..256).map(move |x| (x, y)));
        let lit: Vec<(u32, u32)> = cells.filter(lit).collect();
        let side = lit.iter().map(|(x, _)| x.abs_diff(128)).max().unwrap_or(0);
        assert!(side > 4, "{distance}: {side}");
        for (x, y) in (0..side - 1).flat_map(|x| (0..side - 1).map(move |y| (x, y))) {
            let [red, ..] = picture.at(128 + x, 96 + y);
            assert!((108..=148).contains(&red), "{distance} {x} {y}: {red}");
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_cut_out_that_waits_for_its_upscaled_copy_has_no_false_color() -> Result<(), String> {
    let gray = pattern(256, |_, _| [128, 128, 128, 255]);
    let fence = pattern(64, |x, y| {
        if x % 4 < 2 || y % 4 < 2 {
            [128, 128, 128, 255]
        } else {
            [0; 4]
        }
    });
    let textured = |id: usize, size: u16, texels: &[u8], depth: f32| {
        let mut quad = Quad::plain(WHITE, 31).at_depth(depth);
        quad.texture = Some(texture(id, size, texels));
        quad
    };
    let quads = [
        textured(1, 256, &gray, 0.0),
        textured(2, 256, &gray, 0.0),
        textured(3, 64, &fence, 0.1),
    ];
    for step in 8..80u8 {
        let distance = f32::from(step) / 2.0;
        let picture = far_away(&quads, distance, 128.0 / 255.0, 1)?;
        for [red, _, _, alpha] in &picture.pixels {
            assert_eq!(*alpha, 255, "{distance}");
            assert!(red.abs_diff(128) <= 8, "{distance}: {red}");
        }
    }
    Ok(())
}
