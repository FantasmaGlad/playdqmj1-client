@group(0) @binding(0)
var source: texture_2d<f32>;

@group(0) @binding(1)
var source_sampler: sampler;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

const SMOOTH_DISTANCE: f32 = 0.10;
const EDGE_DISTANCE: f32 = 0.06;
const EDGE_WIDTH: f32 = 0.16;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    let corner = vec2<f32>(f32(index & 1u) * 2.0, f32(index >> 1u) * 2.0);
    var out: VertexOut;
    out.position = vec4<f32>(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0, 0.0, 1.0);
    out.uv = corner;
    return out;
}

fn difference(a: vec4<f32>, b: vec4<f32>) -> f32 {
    let delta = a - b;
    let luma = dot(delta.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let chroma = vec2<f32>(delta.b - luma, delta.r - luma);
    return abs(luma) + 0.3 * (abs(chroma.x) + abs(chroma.y)) + abs(delta.a);
}

fn texel(center: vec2<f32>, offset: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(source));
    return textureSampleLevel(source, source_sampler, (center + offset) / size, 0.0);
}

fn blend_weight(weight: f32, step: f32, slope: f32, sharp: bool) -> f32 {
    let ratio = step / (SMOOTH_DISTANCE + slope);
    let edge = 1.0 - exp(-ratio * ratio);
    let narrow = select(max(weight * 2.0 - 0.5, 0.0), 0.0, sharp);
    return mix(weight, narrow, edge);
}

fn axis_weight(
    center: vec2<f32>,
    here: vec4<f32>,
    side: vec2<f32>,
    weight: f32,
    sharp: bool,
) -> f32 {
    let next = texel(center, side);
    let slope = max(
        difference(here, texel(center, -side)),
        difference(next, texel(center, 2.0 * side)),
    );
    return blend_weight(weight, difference(here, next), slope, sharp);
}

fn smooth_base(center: vec2<f32>, here: vec4<f32>, position: vec2<f32>, sharp: bool) -> vec4<f32> {
    let side = select(vec2<f32>(-1.0), vec2<f32>(1.0), position >= vec2<f32>(0.0));
    let x = vec2<f32>(side.x, 0.0);
    let y = vec2<f32>(0.0, side.y);
    let weight = vec2<f32>(
        axis_weight(center, here, x, abs(position.x), sharp),
        axis_weight(center, here, y, abs(position.y), sharp),
    );
    let beside = texel(center, x);
    let beyond = texel(center, y);
    let across = texel(center, side);
    let plane = clamp(beside + beyond - here, vec4<f32>(0.0), vec4<f32>(1.0));
    let ratio = difference(across, plane) / SMOOTH_DISTANCE;
    let opposite = mix(plane, across, exp(-ratio * ratio));
    let near = mix(here, beside, weight.x);
    let far = mix(beyond, opposite, weight.x);
    return mix(near, far, weight.y);
}

fn past(line: vec3<f32>, position: vec2<f32>) -> f32 {
    let distance = (dot(line.xy, position) - line.z) / length(line.xy);
    return smoothstep(-EDGE_WIDTH, EDGE_WIDTH, distance);
}

struct Corner {
    found: bool,
    amount: f32,
    color: vec4<f32>,
}

fn corner_edge(
    center: vec2<f32>,
    here: vec4<f32>,
    position: vec2<f32>,
    right: vec2<f32>,
    down: vec2<f32>,
) -> Corner {
    let none = Corner(false, 0.0, here);
    let f = texel(center, right);
    let h = texel(center, down);
    let right_step = difference(here, f);
    let down_step = difference(here, h);
    let b = texel(center, -down);
    let d = texel(center, -right);
    let slope = max(difference(here, b), difference(here, d));
    if min(right_step, down_step) < EDGE_DISTANCE + 0.5 * slope {
        return none;
    }
    let c = texel(center, right - down);
    let g = texel(center, down - right);
    let i = texel(center, right + down);
    let along = difference(here, c) + difference(here, g)
        + difference(i, texel(center, 2.0 * down)) + difference(i, texel(center, 2.0 * right))
        + 4.0 * difference(h, f);
    let across = difference(h, d) + difference(h, texel(center, right + 2.0 * down))
        + difference(f, texel(center, 2.0 * right + down)) + difference(f, b)
        + 4.0 * difference(here, i);
    if along >= across {
        return none;
    }
    let local = vec2<f32>(dot(position, right), dot(position, down));
    let left = difference(f, g);
    let up = difference(h, c);
    var amount = past(vec3<f32>(1.0, 1.0, 0.5), local);
    if 2.0 * left <= up && difference(here, g) > EDGE_DISTANCE && difference(d, g) > EDGE_DISTANCE {
        amount = max(amount, past(vec3<f32>(1.0, 2.0, 0.5), local));
    }
    if 2.0 * up <= left && difference(here, c) > EDGE_DISTANCE && difference(b, c) > EDGE_DISTANCE {
        amount = max(amount, past(vec3<f32>(2.0, 1.0, 0.5), local));
    }
    return Corner(true, amount, select(h, f, right_step <= down_step));
}

@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    let place = input.uv * vec2<f32>(textureDimensions(source));
    let center = floor(place) + 0.5;
    let position = place - center;
    let here = texel(center, vec2<f32>(0.0));
    let x = vec2<f32>(1.0, 0.0);
    let y = vec2<f32>(0.0, 1.0);
    let corners = array<Corner, 4>(
        corner_edge(center, here, position, x, y),
        corner_edge(center, here, position, x, -y),
        corner_edge(center, here, position, -x, y),
        corner_edge(center, here, position, -x, -y),
    );
    let sharp = corners[0].found || corners[1].found || corners[2].found || corners[3].found;
    var color = smooth_base(center, here, position, sharp);
    for (var i = 0u; i < 4u; i++) {
        color = mix(color, corners[i].color, corners[i].amount);
    }
    return color;
}
