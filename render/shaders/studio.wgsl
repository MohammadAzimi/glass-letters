struct Globals {
    view_projection: mat4x4<f32>,
    inverse_view_projection: mat4x4<f32>,
    camera: vec4<f32>,
    linear_depth: vec4<f32>,
    screen_floor: vec4<f32>,
    shadow_region: vec4<f32>,
}

@group(0) @binding(0) var<uniform> studio: Globals;
@group(1) @binding(0) var shadow_map: texture_2d<f32>;
@group(1) @binding(1) var shadow_sampler: sampler;
@group(1) @binding(2) var scene_color: texture_2d<f32>;
@group(1) @binding(3) var scene_depth: texture_2d<f32>;
@group(1) @binding(4) var scene_sampler: sampler;

const KEY = vec3<f32>(0.648, 0.589, -0.507);
const FILL = vec3<f32>(-0.748, 0.513, 0.421);
const BOUNCE = vec3<f32>(0.569, 0.717, 0.403);
const SHADOW_DIRECTION = -KEY.xz / KEY.y;

struct Vertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) detail: f32,
    @location(3) x: vec4<f32>,
    @location(4) y: vec4<f32>,
    @location(5) z: vec4<f32>,
    @location(6) center: vec4<f32>,
}

fn rotation(v: Vertex) -> mat3x3<f32> {
    return mat3x3(v.x.xyz, v.y.xyz, v.z.xyz);
}

struct MeshSample {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) local: vec3<f32>,
    @location(3) material: vec3<f32>,
}

@vertex fn mesh_vs(v: Vertex) -> MeshSample {
    let basis = rotation(v);
    let p = basis * v.position + v.center.xyz;
    return MeshSample(
        studio.view_projection * vec4(p, 1.0), p, normalize(basis * v.normal),
        v.position, vec3(v.x.w, v.y.w, v.detail)
    );
}

struct ShadowSample {
    @builtin(position) clip: vec4<f32>,
    @location(0) height: f32,
    @location(1) kind: f32,
}

fn shadow_uv(point: vec2<f32>) -> vec2<f32> {
    return (point - studio.shadow_region.xy) * studio.shadow_region.zw;
}

@vertex fn shadow_vs(v: Vertex) -> ShadowSample {
    let p = rotation(v) * v.position + v.center.xyz;
    let height = max(0.0, p.y - studio.screen_floor.z);
    let uv = shadow_uv(p.xz + height * SHADOW_DIRECTION);
    return ShadowSample(vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.5, 1.0), height, v.x.w);
}

@fragment fn shadow_fs(v: ShadowSample) -> @location(0) vec4<f32> {
    let glass = v.kind < 0.5;
    let near_floor = exp(-8.0 * v.height);
    return vec4(select(0.0, 1.0, glass), select(1.0, 0.0, glass), near_floor, 1.0);
}

struct FloorSample {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

@vertex fn floor_vs(@builtin(vertex_index) vertex: u32) -> FloorSample {
    let p = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0))[vertex];
    return FloorSample(vec4(p, 0.99999, 1.0), p);
}

struct FloorOutput {
    @builtin(frag_depth) depth: f32,
    @location(0) color: vec4<f32>,
}

const PENUMBRA = array(
    vec2(-0.54, -0.21), vec2(0.21, 0.38), vec2(-0.20, 0.74), vec2(0.69, -0.27),
    vec2(-0.82, 0.38), vec2(0.86, 0.44), vec2(-0.23, -0.82), vec2(0.39, -0.67),
    vec2(-0.87, -0.63), vec2(0.09, 0.98), vec2(0.70, 0.85), vec2(0.79, -0.78)
);

fn projected_shade(point: vec2<f32>, blur: f32) -> vec3<f32> {
    let uv = shadow_uv(point);
    let spread = blur * studio.shadow_region.zw;
    var result = 2.0 * textureSampleLevel(shadow_map, shadow_sampler, uv, 0.0).rgb;
    for (var index = 0u; index < 12u; index++) {
        result += textureSampleLevel(shadow_map, shadow_sampler, uv + spread * PENUMBRA[index], 0.0).rgb;
    }
    let in_map = all(uv > vec2(0.005)) && all(uv < vec2(0.995));
    return select(vec3(0.0), result / 14.0, in_map);
}

@fragment fn floor_fs(v: FloorSample) -> FloorOutput {
    let world_far = studio.inverse_view_projection * vec4(v.ndc, 0.999, 1.0);
    let ray = normalize(world_far.xyz / world_far.w - studio.camera.xyz);
    let t = (studio.screen_floor.z - studio.camera.y) / min(-0.00001, ray.y);
    let p = studio.camera.xyz + ray * max(t, 0.0);
    let lit_side = v.ndc - vec2(0.62, 0.48);
    let pool = exp(-dot(lit_side, lit_side * vec2(0.66, 0.44)));
    let sweep = exp(-0.55 * pow(v.ndc.y + 0.28, 2.0));
    let backdrop = vec3(0.228, 0.230, 0.432) + pool * vec3(0.208, 0.183, 0.193)
        + sweep * vec3(0.055, 0.051, 0.059);
    let colored_floor = backdrop + vec3(0.255, 0.204, 0.163);
    if ray.y >= -0.00001 || t <= 0.0 || t > 120.0 {
        return FloorOutput(0.99999, vec4(backdrop, 1.0));
    }
    let grounding = exp(-2.2 * abs(p.z));
    let shade = projected_shade(p.xz, 0.075 + 0.115 * abs(p.z));
    let fringe = projected_shade(p.xz + vec2(0.11, -0.05), 0.22 + 0.13 * abs(p.z));
    let shadow = (0.25 * shade.r + 0.29 * shade.g) * (0.91 - 0.075 * min(abs(p.z), 3.0));
    let contact = 0.57 * pow(shade.b, 0.55) * grounding;
    let bloom = (0.18 * fringe.r + 0.32 * fringe.g) * exp(-0.5 * abs(p.z));
    let caustic = max(0.0, fringe.r - 0.62 * shade.r) * 0.55 * grounding;
    var surface = colored_floor * (1.0 - shadow - contact);
    surface += bloom * vec3(0.080, -0.042, 0.181);
    surface += caustic * vec3(0.165, 0.079, 0.212);
    let fade_near = max(12.0, length(studio.camera.xyz) + 1.0);
    surface = mix(surface, backdrop, smoothstep(fade_near, fade_near + 11.0, t));
    let clip = studio.view_projection * vec4(p, 1.0);
    return FloorOutput(clamp(clip.z / clip.w, 0.0, 0.99999), vec4(surface, 1.0));
}

fn light_card(ray: vec3<f32>, direction: vec3<f32>, dimensions: vec2<f32>, softness: f32) -> f32 {
    let horizontal = normalize(cross(vec3(0.0, 1.0, 0.0), direction));
    let vertical = cross(direction, horizontal);
    let d = dot(ray, direction);
    let uv = vec2(dot(ray, horizontal), dot(ray, vertical)) / max(d, 0.01);
    let edge = abs(uv) / dimensions;
    return smoothstep(0.02, 0.19, d) * (1.0 - smoothstep(1.0 - softness, 1.0 + softness, max(edge.x, edge.y)));
}

fn studio_reflection(ray: vec3<f32>) -> vec3<f32> {
    let key = light_card(ray, KEY, vec2(0.34, 0.58), 0.15);
    let fill = light_card(ray, FILL, vec2(0.14, 0.66), 0.30);
    let bounce = light_card(ray, BOUNCE, vec2(0.37, 0.32), 0.22);
    let ceiling = smoothstep(0.14, 0.93, ray.y);
    return mix(vec3(0.135, 0.087, 0.215), vec3(0.61, 0.48, 0.77), ceiling)
        + key * vec3(2.65, 2.44, 2.68) + fill * vec3(1.10, 0.82, 1.29)
        + bounce * vec3(1.36, 1.06, 1.70);
}

fn micro_skin(local: vec3<f32>, variation: f32) -> f32 {
    let p = local * 126.0 + vec3(variation * 74.0);
    let pattern = sin(p.x + sin(p.z * 1.27)) * sin(p.y * 1.71) * sin(p.z * 1.37 + p.x * 0.5);
    let footprint = max(length(dpdx(p)), length(dpdy(p)));
    return pattern * (1.0 - smoothstep(1.0, 6.0, footprint));
}

@fragment fn berry_fs(input: MeshSample) -> @location(0) vec4<f32> {
    let n = normalize(input.normal);
    let view = normalize(studio.camera.xyz - input.world);
    let reflected = reflect(-view, n);
    let raspberry = input.material.x > 1.5;
    let dye = input.material.y;
    let drupe = input.material.z;
    let cell = micro_skin(input.local, dye);
    let key = max(0.0, dot(n, KEY));
    let fill = max(0.0, dot(n, FILL));
    let edge = pow(1.0 - max(0.0, dot(n, view)), 3.3);
    let back = max(0.0, dot(n, BOUNCE));
    let light = 0.29 + key * 0.82 + fill * 0.32 + back * 0.34;
    let blackberry_base = mix(vec3(0.006, 0.0040, 0.014), vec3(0.019, 0.0065, 0.038), 0.45 * dye + 0.55 * drupe);
    let raspberry_base = mix(vec3(0.085, 0.009, 0.177), vec3(0.282, 0.028, 0.465), 0.45 * dye + 0.55 * drupe);
    let deep_cup = smoothstep(0.07, 0.38, drupe);
    var color = select(blackberry_base, raspberry_base, raspberry) * light;
    color *= (0.55 + 0.45 * deep_cup) * (1.0 + cell * 0.105);
    let softbox = studio_reflection(reflected) * (0.035 + 0.08 * edge);
    let glint = pow(max(0.0, dot(n, normalize(BOUNCE + view))), select(52.0, 35.0, raspberry));
    let haze = pow(max(0.0, dot(n, normalize(FILL + view))), 13.0);
    color += softbox * select(0.54, 0.40, raspberry) * (0.3 + 0.7 * deep_cup);
    color += glint * select(0.32, 0.19, raspberry) * vec3(0.89, 0.84, 1.0);
    color += haze * vec3(0.022, 0.008, 0.040) * deep_cup;
    color += edge * back * select(vec3(0.021, 0.009, 0.044), vec3(0.074, 0.014, 0.159), raspberry);
    return vec4(color, 1.0);
}

fn drop_light(local: vec3<f32>, n: vec3<f32>) -> f32 {
    let grid = local.xy * 3.7;
    let cell = floor(grid);
    let random = fract(sin(dot(cell, vec2(127.1, 311.7))) * 43.27);
    let center = vec2(0.32 + 0.4 * random, 0.22 + 0.45 * fract(random * 71.9));
    let delta = fract(grid) - center;
    let r = 0.027 + 0.088 * fract(random * 14.19);
    let ring = smoothstep(r * 0.54, r * 0.83, length(delta))
        * (1.0 - smoothstep(r * 0.91, r, length(delta)));
    let lit = dot(normalize(delta + vec2(0.00001)), vec2(-0.52, 0.85));
    return ring * lit * step(0.63, random) * smoothstep(0.90, 0.99, abs(n.z));
}

fn project_pixel(world: vec3<f32>) -> vec2<f32> {
    let clip = studio.view_projection * vec4(world, 1.0);
    return (clip.xy / clip.w * vec2(0.5, -0.5) + vec2(0.5)) * studio.screen_floor.xy;
}

fn safe_pixel(pixel: vec2<f32>) -> vec2<f32> {
    return clamp(pixel, vec2(0.5), studio.screen_floor.xy - vec2(0.5));
}

fn behind_glass(pixel: vec2<f32>, depth: f32) -> bool {
    let scene = textureLoad(scene_depth, vec2<i32>(safe_pixel(pixel)), 0).r;
    return scene == 0.0 || scene >= depth - 0.012;
}

fn sample_scene(pixel: vec2<f32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(scene_color));
    return textureSampleLevel(scene_color, scene_sampler, safe_pixel(pixel) / size, 0.0).rgb;
}

@fragment fn glass_fs(input: MeshSample) -> @location(0) vec4<f32> {
    let n = normalize(input.normal);
    let view = normalize(studio.camera.xyz - input.world);
    let cosine = max(0.0, dot(n, view));
    let reflected = reflect(-view, n);
    let transmitted = refract(-view, n, 0.658);
    let grazing = 1.0 - cosine;
    let sidewall = pow(1.0 - abs(n.z), 1.45);
    let travel = 0.070 + sidewall * 0.100 + grazing * 0.046;
    let direct = project_pixel(input.world - view * travel);
    let refracted = project_pixel(input.world + transmitted * travel);
    let viewport_limit = min(studio.screen_floor.x, studio.screen_floor.y) * 0.042;
    let offset = clamp(refracted - direct, vec2(-viewport_limit), vec2(viewport_limit));
    let pixel = input.clip.xy;
    let displaced = pixel + offset;
    let depth = dot(studio.linear_depth, vec4(input.world, 1.0));
    let sample_point = select(pixel, displaced, behind_glass(displaced, depth));
    let split = offset * (0.008 + sidewall * 0.024);
    let red = sample_scene(sample_point - split).r;
    let green = sample_scene(sample_point).g;
    let blue = sample_scene(sample_point + split).b;
    let tint = exp(-travel * vec3(0.19, 0.35, 0.09));
    let fresnel = 0.041 + 0.959 * pow(grazing, 5.0);
    let reflection = studio_reflection(reflected);
    let rim = smoothstep(0.12, 0.95, sidewall) * (0.38 + 0.62 * grazing);
    let window = light_card(reflected, KEY, vec2(0.195, 0.44), 0.095);
    let strip = light_card(reflected, FILL, vec2(0.041, 0.67), 0.27);
    let white_rim = (window * 0.40 + strip * 0.62) * rim;
    let outline = smoothstep(0.03, 0.44, sidewall);
    let bevel = smoothstep(0.055, 0.23, sidewall) * (1.0 - smoothstep(0.32, 0.88, sidewall));
    let dark_glass = vec3(0.080, 0.059, 0.143);
    let light_proportion = clamp(fresnel * 0.77 + outline * 0.33, 0.0, 0.93);
    let edge_glass = mix(reflection, dark_glass, outline * (1.0 - bevel) * 0.62);
    var color = mix(vec3(red, green, blue) * tint, edge_glass, light_proportion);
    color += white_rim * vec3(1.40, 1.32, 1.55);
    let band = smoothstep(0.035, 0.11, sidewall)
        * (1.0 - smoothstep(0.22, 0.47, sidewall));
    let bright = smoothstep(0.15, 0.93, abs(n.y) + 0.28 * max(0.0, n.x));
    color *= 1.0 - outline * (1.0 - bevel) * 0.13;
    color += bevel * (0.15 + 0.40 * bright) * vec3(1.07, 1.13, 1.23);
    color += band * vec3(0.13, 0.22, 0.32);
    let rim_sheen = smoothstep(0.45, 0.92, abs(n.x)) * pow(max(0.0, dot(reflected, KEY)), 3.0);
    color += rim_sheen * vec3(0.10, 0.29, 0.39);
    let glass_top = smoothstep(0.84, 0.995, input.local.y / (0.50 * studio.screen_floor.w));
    let glass_right = exp(-8.0 * pow(input.local.x - 0.95 * input.material.y, 2.0));
    color += 0.43 * glass_top * glass_right * bevel * vec3(1.0, 0.87, 0.70);
    color += drop_light(input.local, n) * vec3(0.23, 0.21, 0.28);
    return vec4(color, 1.0);
}
