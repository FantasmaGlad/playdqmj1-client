use playdqmj1_core::formats::g3d::model::{Material, MaterialSet};
use playdqmj1_core::formats::g3d::name::ResourceName;
use playdqmj1_gfx::{CullMode, MaterialState, MaterialUniforms};

const LIGHTS: u32 = 0b0101;
const BOTH_SIDES: u32 = 0b11 << 6;
const FOG: u32 = 1 << 15;
const VERTEX_COLOR: u32 = 1 << 15;

fn material(polygon_attr: u32) -> MaterialState {
    let set = MaterialSet {
        materials: vec![Material {
            name: ResourceName::from_padded(b"material"),
            diffuse_ambient: 0x0421 << 16 | VERTEX_COLOR | 0x001F,
            specular_emission: 0x7C00 << 16 | 0x03E0,
            polygon_attr,
            polygon_attr_mask: u32::MAX,
            tex_image_param: 0,
            tex_image_param_mask: u32::MAX,
            palette_base: 0,
            flags: 0,
            width: 8,
            height: 8,
        }],
        textures: Vec::new(),
        palettes: Vec::new(),
    };
    MaterialState::collect(&set).remove(0)
}

#[test]
fn a_material_carries_its_lights_and_its_four_colors() {
    let state = material(31 << 16 | BOTH_SIDES | FOG | LIGHTS);
    assert_eq!(state.lights, 0b0101);
    assert!(state.diffuse_is_vertex_color);
    let uniforms = MaterialUniforms::new(Some(&state));
    assert_eq!(uniforms.lights, [1.0, 0.0, 1.0, 0.0]);
    assert_eq!(uniforms.diffuse, [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(uniforms.ambient, [1.0 / 31.0, 1.0 / 31.0, 1.0 / 31.0, 0.0]);
    assert_eq!(uniforms.specular, [0.0, 1.0, 0.0, 0.0]);
    assert_eq!(uniforms.emission, [0.0, 0.0, 1.0, 0.0]);
    assert_eq!(uniforms.fog[0], 1.0);
}

#[test]
fn a_polygon_with_no_alpha_or_no_visible_side_is_not_drawn() {
    assert!(material(31 << 16 | BOTH_SIDES).is_drawn());
    assert!(material(1 << 16 | BOTH_SIDES).is_drawn());
    assert!(!material(BOTH_SIDES).is_drawn());
    let hidden = material(31 << 16);
    assert_eq!(hidden.cull, CullMode::All);
    assert!(!hidden.is_drawn());
}
