struct Screen {
    size: vec2<f32>,
    atlas: vec2<f32>,
};

@group(0) @binding(0) var<uniform> screen: Screen;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct QuadIn {
    @location(0) rect: vec4<i32>,
    @location(1) texels: vec4<u32>,
    @location(2) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32, quad: QuadIn) -> VertexOut {
    let corner = vec2<f32>(
        select(0.0, 1.0, index == 1u || index == 2u || index == 4u),
        select(0.0, 1.0, index == 2u || index == 4u || index == 5u),
    );
    let rect = vec4<f32>(quad.rect);
    let texels = vec4<f32>(quad.texels);
    let position = (rect.xy + corner * rect.zw) / screen.size;
    var out: VertexOut;
    out.position = vec4<f32>(position.x * 2.0 - 1.0, 1.0 - position.y * 2.0, 0.0, 1.0);
    out.uv = (texels.xy + corner * texels.zw) / screen.atlas;
    out.color = quad.color;
    return out;
}

@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    let coverage = textureSample(atlas, atlas_sampler, input.uv).r;
    return vec4<f32>(input.color.rgb, input.color.a * coverage);
}
