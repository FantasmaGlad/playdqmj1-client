struct View {
    view_projection: mat4x4<f32>,
    fog_color: vec4<f32>,
    fog_params: vec4<f32>,
    light_direction: array<vec4<f32>, 4>,
    light_half: array<vec4<f32>, 4>,
    light_color: array<vec4<f32>, 4>,
}

struct Material {
    diffuse: vec4<f32>,
    ambient: vec4<f32>,
    specular: vec4<f32>,
    emission: vec4<f32>,
    lights: vec4<f32>,
    fog: vec4<f32>,
}

struct Palette {
    matrices: array<mat4x4<f32>, 256>,
}

const WIDEST_EDGE: f32 = 0.75;

@group(0) @binding(0)
var<uniform> view: View;

@group(1) @binding(0)
var material_texture: texture_2d<f32>;

@group(1) @binding(1)
var material_sampler: sampler;

@group(1) @binding(2)
var<uniform> material: Material;

@group(2) @binding(0)
var<uniform> palette: Palette;

@group(2) @binding(1)
var<uniform> normal_palette: Palette;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) flags: vec4<u32>,
}

struct VertexOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) view_depth: f32,
}

fn ds_lighting(normal: vec3<f32>) -> vec3<f32> {
    var color = material.emission.rgb;
    for (var i = 0u; i < 4u; i++) {
        let diffuse_level = max(dot(view.light_direction[i].xyz, normal), 0.0);
        let shininess = max(dot(view.light_half[i].xyz, normal), 0.0);
        let reflected = material.diffuse.rgb * diffuse_level
            + material.ambient.rgb
            + material.specular.rgb * shininess * shininess;
        color += reflected * view.light_color[i].rgb * material.lights[i];
    }
    return floor(min(color, vec3<f32>(1.0)) * 31.0 + 0.001) / 31.0;
}

@vertex
fn vs_main(input: VertexIn) -> VertexOut {
    var out: VertexOut;
    let matrix = palette.matrices[input.flags.y];
    out.clip_position = view.view_projection * (matrix * vec4<f32>(input.position, 1.0));
    out.uv = input.uv;
    out.color = input.color;
    if input.flags.x != 0u {
        let direction = (normal_palette.matrices[input.flags.y] * vec4<f32>(input.normal, 0.0)).xyz;
        let normal = direction / max(length(direction), 0.0001);
        out.color = vec4<f32>(ds_lighting(normal), input.color.a);
    }
    out.view_depth = out.clip_position.w;
    return out;
}

fn fogged(color: vec3<f32>, coverage: f32, depth: f32) -> vec3<f32> {
    let start = view.fog_params.x;
    let end = max(view.fog_params.y, start + 0.001);
    let amount = clamp((depth - start) / (end - start), 0.0, 1.0);
    return mix(color, view.fog_color.rgb * coverage, amount * view.fog_params.z * material.fog.x);
}

@fragment
fn fs_opaque(input: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(material_texture, material_sampler, input.uv);
    if texel.a < 0.5 {
        discard;
    }
    let color = texel.rgb / texel.a * input.color.rgb;
    return vec4<f32>(fogged(color, 1.0, input.view_depth), 1.0);
}

@fragment
fn fs_opaque_covered(input: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(material_texture, material_sampler, input.uv);
    let coverage = clamp((texel.a - 0.5) / clamp(fwidth(texel.a), 0.0001, WIDEST_EDGE) + 0.5, 0.0, 1.0);
    if coverage <= 0.0 {
        discard;
    }
    let color = texel.rgb / texel.a * input.color.rgb;
    return vec4<f32>(fogged(color, 1.0, input.view_depth), coverage);
}

@fragment
fn fs_solid(input: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(material_texture, material_sampler, input.uv);
    if texel.a < 0.998 {
        discard;
    }
    return vec4<f32>(fogged(texel.rgb * input.color.rgb, 1.0, input.view_depth), 1.0);
}

@fragment
fn fs_blended(input: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(material_texture, material_sampler, input.uv) * input.color.a;
    if texel.a <= 0.0 || texel.a >= 0.998 {
        discard;
    }
    let color = fogged(texel.rgb * input.color.rgb, texel.a, input.view_depth);
    return vec4<f32>(color, texel.a);
}
