struct Portion {
    hidden: vec2<f32>,
    margin: vec2<f32>,
}

@group(0) @binding(0)
var picture: texture_2d<f32>;

@group(0) @binding(1)
var picture_sampler: sampler;

@group(0) @binding(2)
var<uniform> portion: Portion;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    let corner = vec2<f32>(f32(index & 1u) * 2.0, f32(index >> 1u) * 2.0);
    var out: VertexOut;
    out.position = vec4<f32>(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0, 0.0, 1.0);
    out.uv = corner * (1.0 - portion.hidden);
    return out;
}

@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    return textureSample(picture, picture_sampler, min(input.uv, 1.0 - portion.margin));
}
