struct Uniforms {
    mvp: mat4x4<f32>,
    fog_color: vec4<f32>,
    fog_params: vec4<f32>,
    light_dir: vec4<f32>,
}

@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

@group(1) @binding(0)
var tex_diffuse: texture_2d<f32>;

@group(1) @binding(1)
var tex_sampler: sampler;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
}

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) view_depth: f32,
}

@vertex
fn vs_main(input: VertexIn) -> VertexOut {
    var out: VertexOut;
    let clip = uniforms.mvp * vec4<f32>(input.position, 1.0);
    out.clip_pos = clip;
    out.normal = input.normal;
    out.uv = input.uv;
    out.color = input.color;
    out.view_depth = clip.w;
    return out;
}

@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(tex_diffuse, tex_sampler, input.uv);
    if texel.a < 0.05 {
        discard;
    }
    let n_len = length(input.normal);
    let n = select(vec3<f32>(0.0, 1.0, 0.0), input.normal / n_len, n_len > 0.001);
    let l = normalize(uniforms.light_dir.xyz);
    let ndotl = max(dot(n, l), 0.0);
    let shade = 0.58 + 0.42 * ndotl;
    let lit = texel.rgb * input.color.rgb * shade;
    let fog_start = uniforms.fog_params.x;
    let fog_end = max(uniforms.fog_params.y, fog_start + 0.001);
    let fog_enabled = uniforms.fog_params.z;
    let fog_t = clamp((input.view_depth - fog_start) / (fog_end - fog_start), 0.0, 1.0) * fog_enabled;
    let final_rgb = mix(lit, uniforms.fog_color.rgb, fog_t);
    return vec4<f32>(final_rgb, texel.a * input.color.a);
}
