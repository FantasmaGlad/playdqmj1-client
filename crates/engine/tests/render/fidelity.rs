use std::rc::Rc;

use playdqmj1_engine::{
    Instance, Light, LoadedModel, Overlays, QualityPreset, SceneParams, SettingChange, Settings,
};
use playdqmj1_gfx::{AddressMode, CullMode, Joint, Mat4, ModelId, Vec3};

use crate::models::{Quad, RED, WHITE, camera, jointed, model, scene};
use crate::support::{Screen, display, picture};

const ID: ModelId = ModelId { rom: 1, index: 0 };
const BLUE: [u8; 3] = [0, 0, 31];

fn center(model: &LoadedModel, lights: [Light; 4]) -> Result<[u8; 3], String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (256, 192))?;
    let mut scene = scene(Some(camera(1.5)), None);
    scene.params = SceneParams {
        lights,
        ..scene.params
    };
    scene.instances.push(Instance::new(ID, Mat4::IDENTITY));
    display.insert_model(ID, model);
    display.acquire(16.0);
    let settings = Settings::default().with(SettingChange::Quality(QualityPreset::Classic));
    display.render(&scene, settings, Overlays::default());
    assert_eq!(display.take_events(), Vec::<String>::new());
    Ok(picture(&display, &screen)?.at(110, 80))
}

const FRONT: Light = Light {
    toward: Vec3::new(0.0, 0.0, 1.0),
    color: [1.0; 3],
};
const SIDE: Light = Light {
    toward: Vec3::new(3.0, 0.0, 4.0),
    color: [1.0; 3],
};

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn an_unlit_color_ignores_the_lights() -> Result<(), String> {
    let quad = Quad::plain([31, 16, 0], 31);
    let color = center(&model(&[quad])?, [FRONT; 4])?;
    assert_eq!(color, [255, 132, 0]);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_lit_vertex_sums_emission_ambient_and_diffuse_on_five_bits() -> Result<(), String> {
    let mut quad = Quad::plain([20, 0, 31], 31);
    quad.lit = true;
    quad.material.lights = 0b0001;
    quad.material.ambient = [0, 4, 31];
    quad.material.emission = [2, 3, 0];
    let lights = [SIDE, FRONT, Light::OFF, Light::OFF];
    let expected = [2.0 + 20.0 * 0.8, 3.0 + 4.0, 31.0].map(|v: f32| (v * 255.0 / 31.0).round());
    let color = center(&model(&[quad.clone()])?, lights)?.map(f32::from);
    assert_eq!(color, expected);
    quad.material.lights = 0;
    let emission = center(&model(&[quad])?, lights)?.map(f32::from);
    assert_eq!(
        emission,
        [2.0, 3.0, 0.0].map(|v: f32| (v * 255.0 / 31.0).round())
    );
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_joint_scaled_on_one_axis_lights_its_faces_as_if_it_were_not() -> Result<(), String> {
    let mut quad = Quad::plain([31, 0, 0], 31);
    quad.lit = true;
    quad.material.lights = 0b0001;
    let lights = [FRONT, Light::OFF, Light::OFF, Light::OFF];
    let (sin, cos) = (0.6, 0.8);
    let turned = Mat4([
        [cos, 0.0, -sin, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [sin, 0.0, cos, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);
    let tilted = [0.6, 0.0, 0.8];
    for scale in [[1.0; 3], [2.0, 1.0, 1.0], [2.0, 1.0, 0.25]] {
        let [x, y, z] = scale;
        let joint = Joint {
            position: turned * Mat4::axis_scale(x, y, z),
            normal: turned,
        };
        let mut model = jointed(&[quad.clone()], joint)?;
        for vertex in &mut model.mesh.vertices {
            vertex.normal = tilted;
        }
        let facing = -sin * tilted[0] + cos * tilted[2];
        let level = ((31.0f32 * facing).floor() * 255.0 / 31.0).round();
        let color = center(&model, lights)?.map(f32::from);
        assert_eq!(color, [level, 0.0, 0.0], "{scale:?}");
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn what_shines_through_hides_nothing_of_the_other_models() -> Result<(), String> {
    let screen = Rc::new(Screen::default());
    let mut display = display(&screen, (256, 192))?;
    let glass = ModelId { rom: 1, index: 1 };
    display.insert_model(glass, &model(&[Quad::plain(RED, 15).at_depth(0.2)])?);
    display.insert_model(ID, &model(&[Quad::plain(BLUE, 31)])?);
    let mut scene = scene(Some(camera(1.5)), None);
    for order in [[glass, ID], [ID, glass]] {
        scene.instances = order.map(|id| Instance::new(id, Mat4::IDENTITY)).to_vec();
        display.acquire(16.0);
        let settings = Settings::default().with(SettingChange::Quality(QualityPreset::Classic));
        display.render(&scene, settings, Overlays::default());
        let [r, g, b] = picture(&display, &screen)?.at(110, 80);
        assert!((120..=126).contains(&r) && g == 0, "{r} {g} {b}");
        assert!((129..=135).contains(&b), "{r} {g} {b}");
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_reflection_is_the_square_of_the_angle_to_the_half_vector() -> Result<(), String> {
    let mut quad = Quad::plain([0, 0, 0], 31);
    quad.lit = true;
    quad.material.lights = 0b0001;
    quad.material.specular = [31, 0, 10];
    let lights = [SIDE, Light::OFF, Light::OFF, Light::OFF];
    let level = |specular: f32| ((specular * 0.9 * 0.9).floor() * 255.0 / 31.0).round();
    let color = center(&model(&[quad])?, lights)?.map(f32::from);
    assert_eq!(color, [31.0, 0.0, 10.0].map(level));
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn semi_transparent_texels_show_what_is_behind_whatever_the_order() -> Result<(), String> {
    let half = [255, 255, 255, 128];
    let front = Quad::plain(RED, 31).at_depth(0.2).textured(1, &[half; 4]);
    let back = Quad::plain(BLUE, 31);
    for quads in [[front.clone(), back.clone()], [back.clone(), front]] {
        let [r, g, b] = center(&model(&quads)?, [Light::OFF; 4])?;
        assert!((127..=129).contains(&r) && g == 0, "{r} {g} {b}");
        assert!((126..=128).contains(&b), "{r} {g} {b}");
    }
    let solid = Quad::plain(RED, 31).at_depth(0.2);
    let far = Quad::plain(WHITE, 31).textured(2, &[half; 4]);
    let color = center(&model(&[solid, far, back])?, [Light::OFF; 4])?;
    assert_eq!(color, [255, 0, 0]);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn opaque_texels_of_a_blended_texture_hide_what_is_behind() -> Result<(), String> {
    let mixed = [
        [255, 255, 255, 255],
        [255, 255, 255, 128],
        [255, 255, 255, 255],
        [255, 255, 255, 255],
    ];
    let front = Quad::plain(RED, 31).at_depth(0.2).textured(1, &mixed);
    let hidden = Quad::plain(WHITE, 15).at_depth(0.1);
    let color = center(&model(&[front, hidden])?, [Light::OFF; 4])?;
    assert_eq!(color, [255, 0, 0]);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_polygon_without_alpha_is_hidden_and_not_counted() -> Result<(), String> {
    let hidden = Quad::plain(WHITE, 0).at_depth(0.2);
    let color = center(&model(&[hidden, Quad::plain(RED, 31)])?, [Light::OFF; 4])?;
    assert_eq!(color, [255, 0, 0]);
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_culled_side_is_hidden_and_the_other_is_shown() -> Result<(), String> {
    const BLACK: [u8; 3] = [0; 3];
    for (cull, front, back) in [
        (CullMode::None, [255, 0, 0], [255, 0, 0]),
        (CullMode::Back, [255, 0, 0], BLACK),
        (CullMode::Front, BLACK, [255, 0, 0]),
        (CullMode::All, BLACK, BLACK),
    ] {
        let mut quad = Quad::plain(RED, 31);
        quad.material.cull = cull;
        let mut model = model(&[quad])?;
        assert_eq!(center(&model, [Light::OFF; 4])?, front, "{cull:?}");
        for triangle in model.mesh.indices.as_chunks_mut::<3>().0 {
            triangle.reverse();
        }
        assert_eq!(center(&model, [Light::OFF; 4])?, back, "{cull:?}");
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_texture_past_its_border_is_held_repeated_or_mirrored() -> Result<(), String> {
    let (left, right) = ([255, 0, 0, 255], [0, 0, 255, 255]);
    let (red, blue) = ([255, 0, 0], [0, 0, 255]);
    for (mode, columns) in [
        (AddressMode::Clamp, [red, blue, blue, blue]),
        (AddressMode::Repeat, [red, blue, red, blue]),
        (AddressMode::Mirror, [red, blue, blue, red]),
    ] {
        for (column, expected) in (0u8..).zip(columns) {
            for vertical in [false, true] {
                let texels = if vertical {
                    [left, left, right, right]
                } else {
                    [left, right, left, right]
                };
                let mut quad = Quad::plain(WHITE, 31).textured(1, &texels);
                quad.material.address_s = mode;
                quad.material.address_t = mode;
                let mut model = model(&[quad])?;
                let at = f32::from(column) / 2.0 + 0.25;
                for vertex in &mut model.mesh.vertices {
                    vertex.uv = if vertical { [0.25, at] } else { [at, 0.25] };
                }
                let color = center(&model, [Light::OFF; 4])?;
                assert_eq!(color, expected, "{mode:?} {column} {vertical}");
            }
        }
    }
    Ok(())
}
