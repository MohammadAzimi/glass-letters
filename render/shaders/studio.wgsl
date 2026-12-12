struct Globals {
    view_projection: mat4x4<f32>,
    inverse_view_projection: mat4x4<f32>,
    camera: vec4<f32>,
    linear_depth: vec4<f32>,
    screen_floor: vec4<f32>,
    shadow_region: vec4<f32>,
    optics: vec4<f32>,
}

@group(0) @binding(0) var<uniform> studio: Globals;
@group(1) @binding(0) var shadow_map: texture_2d<f32>;
@group(1) @binding(1) var shadow_sampler: sampler;
@group(1) @binding(2) var scene_color: texture_2d<f32>;
@group(1) @binding(3) var scene_depth: texture_2d<f32>;
@group(1) @binding(4) var scene_sampler: sampler;
@group(1) @binding(5) var soft_shadow: texture_2d<f32>;

// Compile-time review modes. Zero removes diagnostics from production draws.
// 1 opaque, 2 pigment, 3 wet reflections, 4 neighbor visibility,
// 5 shadow atlas, 6 reflected floor, 7 displacement/rejection, 8 dry glass.
const REVIEW: u32 = 0u;
const KEY = vec3<f32>(0.6667, 0.5556, -0.4969);
const FILL = vec3<f32>(-0.740, 0.434, 0.513);
const BOUNCE = vec3<f32>(0.518, 0.819, 0.247);
const SHADOW_DIRECTION = -KEY.xz / KEY.y;
const SHADOW_ATLAS_HEIGHT = 0.75;
const REFLECTION_HEIGHT = 1.25;

struct Vertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) detail: f32,
    @location(3) x: vec4<f32>,
    @location(4) y: vec4<f32>,
    @location(5) z: vec4<f32>,
    @location(6) center: vec4<f32>,
    @location(7) skin: vec2<f32>,
    @location(8) visibility: vec4<f32>,
    @location(9) bounce: vec4<f32>,
}

fn rotation(v: Vertex) -> mat3x3<f32> {
    return mat3x3(v.x.xyz, v.y.xyz, v.z.xyz);
}

// Construct unpacked vectors before matrix multiplication on Metal.
// Keep the shadow silhouette and the shaded berries on the same transform.
fn proportions(v: Vertex) -> vec3<f32> {
    let seed = v.y.w;
    let dims = vec3(0.94 + 0.06 * seed, 1.0 - 0.07 * seed, 0.96 + 0.04 * fract(7.21 * seed));
    return select(vec3(1.0), dims, v.x.w > 0.5);
}

struct MeshSample {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) local: vec3<f32>,
    @location(3) material: vec3<f32>,
    @location(4) skin: vec2<f32>,
    @location(5) @interpolate(flat) visibility: vec4<f32>,
    @location(6) @interpolate(flat) bounce: vec4<f32>,
    @location(7) @interpolate(flat) slot: f32,
}

@vertex fn mesh_vs(v: Vertex) -> MeshSample {
    let basis = rotation(v);
    let p = basis * (vec3(v.position.x, v.position.y, v.position.z) * proportions(v)) + v.center.xyz;
    return MeshSample(
        studio.view_projection * vec4(p, 1.0), p, normalize(basis * (vec3(v.normal.x, v.normal.y, v.normal.z) / proportions(v))),
        v.position, vec3(v.x.w, v.y.w, v.detail), v.skin, v.visibility, v.bounce, v.z.w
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
    let p = rotation(v) * (vec3(v.position.x, v.position.y, v.position.z) * proportions(v)) + v.center.xyz;
    let height = max(0.0, p.y - studio.screen_floor.z);
    let uv = shadow_uv(p.xz + height * SHADOW_DIRECTION);
    return ShadowSample(vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.5, 1.0), height, v.x.w);
}

@fragment fn shadow_fs(v: ShadowSample) -> @location(0) vec4<f32> {
    let glass = v.kind < 0.5;
    let near_floor = exp(-24.0 * v.height);
    let elevated = smoothstep(0.08, 0.85, v.height);
    return vec4(select(0.0, 1.0, glass), select(1.0, 0.0, glass), near_floor, elevated);
}

fn reflection_uv(point: vec2<f32>) -> vec2<f32> {
    return vec2((point.x - studio.shadow_region.x) * studio.shadow_region.z, 1.0 - point.y / REFLECTION_HEIGHT);
}

struct ReflectionSample {
    @builtin(position) clip: vec4<f32>,
    @location(0) edge: f32,
}

@vertex fn reflection_vs(v: Vertex) -> ReflectionSample {
    let basis = rotation(v);
    let p = basis * (vec3(v.position.x, v.position.y, v.position.z) * proportions(v)) + v.center.xyz;
    let uv = reflection_uv(vec2(p.x, p.y - studio.screen_floor.z));
    let edge = 1.0 - abs(normalize(basis * (vec3(v.normal.x, v.normal.y, v.normal.z) / proportions(v))).z);
    return ReflectionSample(vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.5, 1.0), edge);
}

@fragment fn reflection_fs(v: ReflectionSample) -> @location(0) vec4<f32> {
    return vec4(1.0, smoothstep(0.08, 0.74, v.edge), 0.0, 0.0);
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

fn atlas_shadow(uv: vec2<f32>) -> vec4<f32> {
    let half_texel = vec2(0.5 / 768.0);
    let atlas_uv = clamp(uv, half_texel, vec2(1.0) - half_texel) * vec2(1.0, SHADOW_ATLAS_HEIGHT);
    return textureSampleLevel(shadow_map, shadow_sampler, atlas_uv, 0.0);
}

// Smooth in world space before the floor magnifies the penumbra. Run once
// per changed pose set, independently of camera resolution and view.
@fragment fn blur_fs(v: FloorSample) -> @location(0) vec4<f32> {
    let uv = v.ndc * vec2(0.5,-0.5) + vec2(0.5);
    var total = vec4(0.0);
    for (var i = 0; i < 16; i++) {
        let angle = f32(i) * 2.399963;
        let delta = vec2(cos(angle), sin(angle)) * sqrt(f32(i)+0.5) * 0.024;
        total += atlas_shadow(uv + delta * studio.shadow_region.zw);
    }
    return total / 16.0;
}

fn filtered_shadow(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(soft_shadow,shadow_sampler,uv,0.0);
}

fn atlas_reflection(uv: vec2<f32>) -> vec2<f32> {
    let half_texel = vec2(0.5 / 768.0, 0.5 / 256.0);
    let bounded = clamp(uv, half_texel, vec2(1.0) - half_texel);
    let atlas_uv = vec2(bounded.x, mix(SHADOW_ATLAS_HEIGHT, 1.0, bounded.y));
    return textureSampleLevel(shadow_map, shadow_sampler, atlas_uv, 0.0).rg;
}

fn floor_reflection(point: vec3<f32>, ray: vec3<f32>) -> vec3<f32> {
    let view_weight = smoothstep(0.04, 0.32, abs(ray.z));
    if view_weight <= 0.0 {
        return vec3(0.0);
    }
    // Intersect the mirrored front wall rather than the center plane so
    // the reflected lip begins where the vessel meets the floor.
    let distance = (-sign(ray.z) * studio.optics.z - point.z) / ray.z;
    let height = -ray.y * distance;
    let uv = reflection_uv(vec2(point.x + ray.x * distance, height));
    if distance < 0.0 || height >= 0.42 || uv.x < 0.0 || uv.x >= 1.0 {
        return vec3(0.0);
    }
    let spread = vec2((0.016 + 0.13 * height) * studio.shadow_region.z, 0.023 * height);
    let reflection = 0.42 * atlas_reflection(uv)
        + 0.29 * (atlas_reflection(uv + spread) + atlas_reflection(uv - spread));
    let sheen = view_weight * exp(-3.8 * height) * (1.0 - smoothstep(0.14, 0.42, height));
    let tint = mix(vec3(0.122, 0.210, 0.258), vec3(0.218, 0.113, 0.216),
        0.5 + 0.5 * sin(7.5 * (point.x + ray.x * distance)));
    let bevel = reflection.g * (vec3(0.12, 0.10, 0.14) + tint);
    return sheen * (bevel - reflection.r * vec3(0.046, 0.094, 0.068));
}

fn floor_shadow(surface: vec3<f32>, point: vec2<f32>, uv: vec2<f32>) -> vec3<f32> {
    let border = min(uv, vec2(1.0) - uv) / studio.shadow_region.zw;
    let footprint = smoothstep(0.04, 0.31, min(border.x, border.y));
    if footprint <= 0.0 {
        return surface;
    }
    let projection_axis = normalize(SHADOW_DIRECTION);
    let cross_cast = vec2(-projection_axis.y, projection_axis.x);
    let scale = studio.shadow_region.zw;
    let along = projection_axis * scale;
    let across = cross_cast * scale;
    let center = atlas_shadow(uv);
    let inner = 0.25 * (
        filtered_shadow(uv + 0.071 * along) + filtered_shadow(uv - 0.071 * along)
        + filtered_shadow(uv + 0.045 * across) + filtered_shadow(uv - 0.045 * across));
    let radius = mix(0.12, 0.21, inner.a);
    let diagonal_a = radius * (0.90 * along + 0.55 * across);
    let diagonal_b = radius * (0.90 * along - 0.55 * across);
    let outer = 0.25 * (
        filtered_shadow(uv + diagonal_a) + filtered_shadow(uv - diagonal_a)
        + filtered_shadow(uv + diagonal_b) + filtered_shadow(uv - diagonal_b));

    let narrow = 0.39 * filtered_shadow(uv) + 0.61 * inner;
    let broad = 0.32 * narrow + 0.68 * outer;
    var shade = mix(surface, vec3(0.190, 0.285, 0.656), 0.81 * broad.r);
    shade = mix(shade, vec3(0.114, 0.202, 0.504), 0.63 * narrow.r);
    shade = mix(shade, vec3(0.134, 0.070, 0.255), 0.34 * (0.44 * narrow.g + 0.56 * broad.g));
    // Light transmitted through the flat base fades to a thin dark line
    // under the rim. Use the same height mask for every glyph footprint.
    let contact = smoothstep(0.10, 0.88, center.b);
    let at_lip = smoothstep(0.30, 0.51, abs(point.y));
    let violet = 0.5 + 0.5 * sin(5.1 * point.x + 2.8 * point.y);
    let return_color = mix(vec3(0.038, 0.066, 0.092), vec3(0.097, 0.034, 0.102), violet);
    let base = mix(return_color, vec3(0.010, 0.012, 0.035), at_lip);
    shade = mix(shade, base, 0.975 * contact);
    let focus_offset = abs(point.y) - 0.34;
    let focus_line = exp(-425.0 * focus_offset * focus_offset);
    shade += contact * focus_line * mix(vec3(0.04, 0.155, 0.20), vec3(0.15, 0.024, 0.214), violet);

    let near_base = smoothstep(0.26, 0.71, narrow.b);
    shade = mix(shade, vec3(0.071, 0.021, 0.142), 0.50 * near_base * (1.0-center.b));
    // Paired samples put separate colors on the two sides of the transmitting edge.
    let displaced = uv + 0.091 * along;
    let blue = atlas_shadow(displaced + 0.038 * across).r;
    let rose = atlas_shadow(displaced - 0.042 * across).r;
    let near_edge = atlas_shadow(uv - 0.037 * along + 0.019 * across).r;
    let far_edge = atlas_shadow(uv + 0.076 * along - 0.012 * across).r;
    let cast_pos = dot(point, projection_axis);
    let cross_pos = dot(point, cross_cast);
    let ribbon = 0.5 + 0.5 * sin(47.0 * cross_pos + 2.3 * sin(10.0 * cast_pos));
    let gaps = 0.5 + 0.5 * sin(18.0 * cast_pos + 1.7 * sin(21.0 * cross_pos));
    let broken = smoothstep(0.32, 0.82, ribbon) * smoothstep(0.12, 0.75, gaps);
    let glass = smoothstep(0.03, 0.42, broad.r) * (1.0 - 0.74 * narrow.g);
    let base_weight = 0.46 + 0.54 * (1.0 - smoothstep(0.64, 1.65, abs(point.y)));
    let core = smoothstep(0.55, 0.97, abs(near_edge - far_edge)) * smoothstep(0.46, 0.95, broken);
    let color = max(blue - rose, 0.0) * vec3(0.031, 0.260, 0.370)
        + max(rose - blue, 0.0) * vec3(0.405, 0.061, 0.220)
        + abs(near_edge - far_edge) * vec3(0.140, 0.045, 0.191);
    shade += glass * base_weight * (broken * color + core * vec3(0.75, 0.69, 0.76));
    return mix(surface, shade, footprint);
}

@fragment fn floor_fs(v: FloorSample) -> FloorOutput {
    let world_far = studio.inverse_view_projection * vec4(v.ndc, 0.999, 1.0);
    let ray = normalize(world_far.xyz / world_far.w - studio.camera.xyz);
    let t = (studio.screen_floor.z - studio.camera.y) / min(-0.00001, ray.y);
    let sweep = -v.ndc.y + 0.040 * v.ndc.x;
    let lavender = mix(vec3(0.275, 0.247, 0.51), vec3(0.333, 0.399, 0.763),
        smoothstep(-0.53, 0.38, sweep));
    let backdrop = mix(lavender, vec3(1.09, 0.799, 0.904), smoothstep(0.235, 0.50, sweep));
    if ray.y >= -0.00001 || t <= 0.0 || t > 120.0 {
        return FloorOutput(0.99999, vec4(backdrop, 1.0));
    }
    let p = studio.camera.xyz + ray * t;
    let floor_weight = smoothstep(0.012, 0.105, -ray.y) * (1.0 - smoothstep(28.0, 105.0, t));
    let pool = exp(-dot(p.xz - vec2(0.58, 0.25), p.xz - vec2(0.58, 0.25)) * 0.27);
    var surface = backdrop + pool * vec3(0.174, 0.139, 0.128);
    surface = floor_shadow(surface, p.xz, shadow_uv(p.xz));
    surface += floor_reflection(p, ray);
    surface = mix(backdrop, surface, floor_weight);
    if REVIEW == 5u { surface = atlas_shadow(shadow_uv(p.xz)).rgb; }
    if REVIEW == 6u { surface = vec3(0.12) + floor_reflection(p, ray); }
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

// A black flag next to each strip light gives the polished wall a dark
// return. Rough fruit skin broadens the same cards and lowers their peaks.
fn studio_specular(ray: vec3<f32>, roughness: f32) -> vec3<f32> {
    let spread = 1.0 + 1.35 * roughness;
    let softness = 0.08 + 1.1 * roughness;
    let key = light_card(ray, KEY, vec2(0.255, 0.51) * spread, softness);
    let hot = light_card(ray, KEY, vec2(0.060, 0.15) * spread, softness);
    let fill = light_card(ray, FILL, vec2(0.122, 0.69) * spread, softness);
    let front = light_card(ray, BOUNCE, vec2(0.35, 0.22) * spread, softness);
    let ceiling = smoothstep(-0.15, 0.93, ray.y);
    let floor = smoothstep(0.24, 0.85, -ray.y);
    let side = smoothstep(0.50, 0.85, abs(ray.x));
    let dark = max(side, 1.0 - smoothstep(0.09, 0.38, abs(ray.y + 0.13)));
    var env = mix(vec3(0.074, 0.053, 0.130), vec3(0.25, 0.21, 0.32), ceiling);
    env = mix(env, vec3(0.46, 0.22, 0.36), floor);
    env = mix(env, vec3(0.005, 0.006, 0.018), dark * (1.0 - roughness));
    let cards = (key + 0.60 * hot) * vec3(2.82, 2.58, 2.42)
        + fill * vec3(0.84, 1.18, 1.45) + front * vec3(2.02, 1.63, 1.83);
    return env + cards / (1.0 + roughness * 1.65);
}

fn studio_reflection(ray: vec3<f32>) -> vec3<f32> {
    return studio_specular(ray, 0.025);
}

fn micro_skin(local: vec3<f32>, variation: f32) -> f32 {
    let p = local * 49.0 + variation * vec3(17.0, 29.0, -23.0);
    let footprint = max(length(dpdx(p)), length(dpdy(p)));
    let grain = sin(p.x + 1.7 * sin(p.z)) * sin(p.y - p.z * 0.65) * sin(p.z + p.x * 0.73);
    return grain * (1.0 - smoothstep(1.0, 3.8, footprint));
}

@fragment fn berry_fs(input: MeshSample) -> @location(0) vec4<f32> {
    let raspberry = input.material.x > 1.5;
    let dye = input.material.y;
    let drupe = input.material.z;
    let exposure = smoothstep(0.16, 0.75, input.skin.x);
    let shoulder = max(-input.skin.y, 0.0);
    let cup = smoothstep(0.49, 1.0, input.skin.y);
    let basin = smoothstep(1.04, 1.99, input.skin.y);
    let grain = micro_skin(input.local, dye + 0.39 * drupe);
    let wetness = smoothstep(0.20, 0.78, fract(9.71 * drupe + 1.83 * dye));
    let surface = normalize(input.normal);
    let n = normalize(surface + grain * select(0.031, 0.060, raspberry)
        * (cross(surface, KEY) + 0.48 * cross(surface, BOUNCE)));
    let view = normalize(studio.camera.xyz - input.world);
    let reflected = reflect(-view, n);
    let grazing = pow(1.0 - clamp(dot(view, n), 0.0, 1.0), 2.2);

    let contact = clamp(0.14 * length(input.visibility.xyz)
        + 0.72 * max(0.0, dot(surface, input.visibility.xyz)), 0.0, 0.75);
    let wall = 0.74 + 0.26 * input.bounce.w;
    let key_visibility = input.visibility.w;
    let key_facing = dot(n, KEY);
    let key = smoothstep(-0.30, 0.88, key_facing) * (0.14 + 0.86 * key_visibility) * wall;
    let fill = max(0.0, dot(n, FILL));
    let front = max(0.0, dot(n, BOUNCE));
    let illumination = vec3(0.28, 0.26, 0.34) + key * vec3(0.73, 0.65, 0.67)
        + fill * vec3(0.30, 0.32, 0.47) + front * vec3(0.44, 0.28, 0.37);

    let ripeness = 0.56 * dye + 0.44 * drupe;
    let indigo = vec3(0.011, 0.010, 0.042);
    let violet = vec3(0.028, 0.013, 0.061);
    let burgundy = vec3(0.049, 0.012, 0.040);
    let blackberry_base = mix(mix(indigo, violet, smoothstep(0.10, 0.52, ripeness)),
        burgundy, smoothstep(0.55, 0.94, ripeness));
    let raspberry_base = mix(vec3(0.148, 0.019, 0.162), vec3(0.37, 0.041, 0.211), ripeness);
    let cup_base = mix(vec3(0.247, 0.022, 0.110), vec3(0.068, 0.006, 0.038), basin);
    let pigment = mix(select(blackberry_base, raspberry_base, raspberry), cup_base, cup);
    let seam_light = mix(0.14 + 0.86 * exposure, 0.92 - 0.27 * basin, cup);
    var color = pigment * illumination * seam_light * (1.0 - 0.57 * contact);
    color *= 1.0 + grain * select(0.065, 0.14, raspberry);
    color += input.bounce.rgb * (0.22 + 0.25 * contact) * (0.48 + 0.52 * seam_light);

    let diffuse = color;
    // A soft reflection in the skin and a clearer coat share the studio's cards.
    let preview = studio.optics.y;
    let roughness = select(mix(0.42, 0.26, wetness), mix(0.55, 0.38, wetness), raspberry)
        + 0.025 * grain + 0.09 * preview + 0.12 * cup;
    let key_reflection = smoothstep(0.62, 0.94, dot(reflected, KEY));
    let shine = wall * (1.0 - 0.70 * contact) * (1.0 - 0.57 * key_reflection * (1.0 - key_visibility));
    let skin_sheen = mix(0.14 + 0.86 * exposure, 0.49 - 0.28 * basin, cup);
    let reflection = studio_specular(reflected, roughness);
    color += shine * skin_sheen * reflection * select(0.074, 0.066, raspberry);
    let floor_light = max(-n.y, 0.0) * exp(-0.94 * max(0.0, input.world.y - studio.screen_floor.z));
    color += floor_light * vec3(0.053, 0.017, 0.044) * (1.0 - contact) * seam_light;
    // The small lamp above the right shoulder is visible in the wet coat.
    let lamp = normalize(vec3(0.63, 0.59, 0.51));
    let sparkle = pow(max(dot(reflected, lamp), 0.0), mix(68.0, 34.0, preview));
    color += sparkle * vec3(2.07, 1.47, 1.52) * (0.33 + wetness) * skin_sheen * shine;
    let coat = studio_specular(reflected, 0.11 + 0.06 * (1.0 - wetness) + 0.10 * preview);
    color += coat * shine * (1.0 - cup) * exposure * wetness * wetness
        * select(0.19, 0.093, raspberry) * (1.0 - 0.52 * preview);

    let coat_light = color - diffuse;
    // The lip and outer shoulders are thin enough to transmit the back light.
    let sunward = max(dot(normalize(input.local + vec3(0.0001)), KEY), 0.0);
    let glaze = pow(max(dot(reflected, normalize(vec3(0.93, 0.26, -0.22))), 0.0), 26.0);
    color += glaze * skin_sheen * shine * vec3(0.67, 0.43, 0.70);
    let thinness = mix(exposure * (0.52 + 0.48 * shoulder), 1.0 - basin, cup);
    let backlight = smoothstep(-0.14, 0.72, key_facing)
        * smoothstep(-0.35, 0.68, dot(-view, KEY)) * (0.08 + 0.92 * key_visibility);
    let lighting = thinness * backlight * wall * (1.0 - 0.32 * contact);
    color += lighting * grazing * select(vec3(0.126, 0.018, 0.083), vec3(1.77, 0.196, 0.97), raspberry);
    color += thinness * sunward * key_visibility * (0.25 + 0.75 * grazing)
        * select(vec3(0.16, 0.028, 0.108), vec3(1.03, 0.125, 0.52), raspberry);
    if REVIEW == 2u { color -= coat_light; }
    if REVIEW == 3u { color = coat_light; }
    if REVIEW == 4u { color = vec3(contact, key_visibility, wall); }
    return vec4(color, 1.0);
}

struct Dew {
    displacement: vec2<f32>,
    highlight: f32,
    shade: f32,
}

fn condensation(local: vec3<f32>, face: f32) -> Dew {
    let grid = local.xy * 4.1 + vec2(0.13, 0.47);
    let cell = floor(grid);
    let random = fract(sin(dot(cell, vec2(127.1, 311.7))) * 437.27);
    let center = vec2(0.25 + 0.51 * random, 0.25 + 0.5 * fract(random * 71.9));
    let size = 0.041 + 0.143 * pow(fract(random * 14.19), 1.8);
    let delta = (fract(grid) - center) * vec2(1.0, 0.68 + 0.45 * fract(random * 31.7)) / size;
    let d = length(delta);
    let pixel = min(0.7, max(length(dpdx(grid)), length(dpdy(grid))) * 0.62 / size);
    let coverage = step(0.68 + 0.19 * studio.optics.y, random) * smoothstep(0.90, 0.995, face);
    let dome = coverage * (1.0 - smoothstep(1.0 - pixel, 1.0 + pixel, d));
    let rim = dome * smoothstep(0.40, 0.93, d);
    let facing = dot(normalize(delta + vec2(0.00001)), vec2(0.57, 0.82));
    let catchlight = dome * (1.0 - smoothstep(0.10, 0.38 + pixel, length(delta - vec2(0.27, 0.48))));
    let highlight = 1.43 * catchlight + rim * (0.25 * max(0.0, -facing) + 0.07);
    return Dew(-delta * vec2(1.0, -1.0) * dome * 4.1, highlight, rim * (0.25 + 0.75 * max(0.0, facing)));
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

fn polished_band(cosine: f32, center: f32, width: f32) -> f32 {
    let d = abs(cosine - center);
    return 1.0 - smoothstep(width * 0.22, width, d);
}

fn valid_glass_uv(p: vec2<f32>, depth: f32) -> bool {
    return all(p >= vec2(0.5)) && all(p < studio.screen_floor.xy - vec2(0.5)) && behind_glass(p, depth);
}

@fragment fn glass_fs(input: MeshSample) -> @location(0) vec4<f32> {
    let n = normalize(input.normal);
    let view = normalize(studio.camera.xyz - input.world);
    let cosine = clamp(dot(n, view), 0.0, 1.0);
    let reflected = reflect(-view, n);
    let pixel = input.clip.xy;
    let depth = dot(studio.linear_depth, vec4(input.world, 1.0));
    let water = input.material.x < -0.5;
    let preview = studio.optics.y;
    let face = abs(n.z);
    let bevel = smoothstep(0.03, 0.28, face) * (1.0 - smoothstep(0.98, 1.0, face));
    let wall = studio.optics.x;
    let bottom = 1.0 - smoothstep(0.025, 0.29, input.local.y + 0.5 * studio.screen_floor.w);
    var dew = condensation(input.local + vec3(input.slot * 1.17, step(n.z, 0.0) * 1.37, 0.0), face);
    if REVIEW >= 1u && REVIEW <= 6u { discard; }
    if REVIEW == 8u {
        if water { discard; }
        dew = Dew(vec2(0.0), 0.0, 0.0);
    }
    let environment = studio_reflection(reflected);
    if water {
        let d = refract(-view, n, 0.75);
        let displaced = project_pixel(input.world + d * input.material.y * 1.8);
        let clear = sample_scene(select(pixel, displaced, valid_glass_uv(displaced, depth)));
        let wet = mix(clear * vec3(0.66, 0.55, 0.83), environment, 0.12 + 0.88 * pow(1.0 - cosine, 3.0));
        let spot = pow(max(0.0, dot(reflected, BOUNCE)), 18.0);
        return vec4(wet + vec3(1.6, 1.4, 1.75) * spot + vec3(0.16, 0.074, 0.32) * max(0.0, -n.y), 1.0);
    }
    let transmitted = refract(-view, n, 0.658);
    let travel = wall * (1.0 + 0.58 * bottom) / max(0.44, -dot(transmitted, n));
    let exit_pos = input.world + transmitted * travel;
    let inner = normalize(n + vec3(n.xy, 0.0) * 0.23 * bevel);
    let outgoing = refract(transmitted, inner, 1.52);
    let opaque = textureLoad(scene_depth, vec2<i32>(safe_pixel(pixel)), 0).r;
    let travel_left = clamp(opaque - dot(studio.linear_depth, vec4(exit_pos, 1.0)), 0.0, 0.23);
    let valid_ray = dot(outgoing, outgoing) > 0.001;
    let end = exit_pos + outgoing * travel_left / max(dot(outgoing, studio.linear_depth.xyz), 0.42);
    let limit = min(studio.screen_floor.x, studio.screen_floor.y) * 0.037;
    let shift = clamp(project_pixel(end) - pixel, vec2(-limit), vec2(limit));
    let displaced = pixel + shift + dew.displacement * (1.0 - preview);
    let mid = mix(pixel, displaced, 0.5);
    let fallback = select(pixel, mid, valid_glass_uv(mid, depth));
    let uv = select(fallback, displaced, valid_ray && valid_glass_uv(displaced, depth));
    if REVIEW == 7u {
        return vec4(abs(uv - pixel) / limit, select(0.0, 1.0, any(uv != displaced)), 1.0);
    }
    var scene = sample_scene(uv);
    if bevel > 0.01 && preview < 0.5 {
        let split = (uv - pixel) * 0.037;
        let red = sample_scene(select(uv, uv - split, valid_glass_uv(uv - split, depth)));
        let blue = sample_scene(select(uv, uv + split, valid_glass_uv(uv + split, depth)));
        scene = mix(scene, vec3(red.r, scene.g, blue.b), 0.68 * (1.0 - smoothstep(0.035, 0.2, length(red - blue))));
    }
    let fresnel = 0.042 + 0.958 * pow(1.0 - cosine, 5.0);
    var color = mix(scene * exp(-travel * vec3(0.20, 0.082, 0.034)), environment, select(1.0, fresnel, valid_ray));
    let front = abs(view.z);
    let tilt = (cosine - face) * 0.21;
    let profile = face + tilt;
    let cold = clamp(-0.74 * n.x + 0.2 * n.y + 0.4, 0.0, 1.0);
    let prism = mix(vec3(0.39, 0.068, 0.51), vec3(0.068, 0.60, 0.88), cold);
    let edge = 1.0 - smoothstep(0.88, 0.998, profile);
    // Keep the bevel's silver return completely off the planar window.
    let rim = 1.0 - smoothstep(0.995, 0.99999, face);
    let band = max(polished_band(profile, 0.685, 0.27), polished_band(profile, 0.957, 0.044)) * rim;
    let flag = mix(vec3(0.026, 0.003, 0.039), vec3(0.002, 0.014, 0.031), cold);
    // A soft return of nearby fruit in the thickness of the wall.
    var secondary = scene;
    if bevel > 0.01 && preview < 0.5 {
        let inset = pixel + 1.42 * shift;
        let tap = select(uv, inset, valid_glass_uv(inset, depth));
        secondary = mix(sample_scene(tap), sample_scene(pixel), 0.5);
    }
    color = mix(color, flag + 0.033 * secondary, clamp((band * 0.98 + edge * 0.24) * front, 0.0, 0.98));
    color += polished_band(profile, 0.34, 0.16) * prism * 0.91;
    color += polished_band(profile, 0.856, 0.075) * mix(prism, vec3(1.0), 0.68) * (0.48 + 0.58 * cold);
    color += polished_band(profile, 0.991, 0.011) * prism * 0.54 * rim;
    let wall_axis = select(input.world.y, input.world.x, abs(n.y) > abs(n.x));
    let panels = 0.5 + 0.5 * sin(wall_axis * 4.2 + 5.0 * reflected.x + 3.8 * reflected.z);
    let softbox = smoothstep(0.37, 0.98, panels);
    color += rim * smoothstep(0.06, 0.31, face) * (0.021 * prism + softbox * vec3(0.135, 0.104, 0.145)) * (0.4 + 0.6 * band);
    color += band * (0.08 + 0.13 * softbox) * min(secondary, vec3(0.28, 0.10, 0.29));
    // Sidewall returns at both interfaces and the rear edge seen on orbit.
    let sidewall = 1.0 - smoothstep(0.01, 0.29, face);
    let lip = smoothstep(0.39, 0.51, abs(input.local.z));
    let strip = smoothstep(0.78, 1.0, cos(14.0 * input.local.z + 2.0 * reflected.z));
    color = mix(color, flag + 0.24 * secondary, sidewall * (0.15 + 0.57 * lip));
    color += sidewall * (0.125 * strip * prism + 0.015 * softbox);
    let chamfer = smoothstep(0.08, 0.34, abs(n.x * n.y));
    color += bevel * chamfer * vec3(0.97, 0.78, 0.85) * (0.45 + softbox);
    let rim_spark = pow(max(0.0, dot(reflected, normalize(vec3(-0.77, 0.49, 0.4)))), 36.0);
    color += vec3(0.77, 0.93, 1.0) * (rim_spark * 3.4 + bevel * 0.94 * pow(softbox, 7.0) * polished_band(profile, 0.89, 0.11));
    color += bevel * environment * 0.25;
    // The horizontal foot has a dense teal internal return and a short
    // reflected highlight from the key on its left corner.
    let footing = bottom * smoothstep(0.05, 0.65, -n.y);
    color = mix(color, vec3(0.004, 0.010, 0.019) + 0.025 * scene, footing * band * 0.88);
    let foot_dist = input.local.xy - vec2(-input.material.y + 0.25, -0.5 * studio.screen_floor.w + 0.078);
    let foot_glint = exp(-229.0 * dot(foot_dist, foot_dist)) * pow(front, 12.0);
    color *= 1.0 - 0.22 * bottom * rim;
    color += foot_glint * vec3(2.07, 1.77, 1.68);
    let window_y = (input.local.y + 1.65 + 0.12 * reflected.y + 0.035 * reflected.x);
    let stripe = smoothstep(-0.18, -0.10, window_y) * (1.0 - smoothstep(0.045, 0.065, window_y));
    color = mix(color, vec3(0.39, 0.185, 0.28), stripe * 0.138 * face * front);
    let side = abs(input.local.x + input.material.y - 0.18 + 0.05 * reflected.x);
    color += (1.0 - smoothstep(0.025, 0.055, side)) * face * front * vec3(0.063, 0.118, 0.197);
    let spot = input.local.xy - vec2(input.material.y - 0.106, 0.5 * studio.screen_floor.w - 0.085);
    let bulb = pow(max(0.0, dot(normalize(vec3(0.55, 0.62, 0.54)), reflected)), 54.0);
    let halo = exp(-173.0 * dot(spot, spot));
    let star = exp(-abs(spot.x) * 150.0 - abs(spot.y) * 17.0) + exp(-abs(spot.y) * 150.0 - abs(spot.x) * 17.0);
    color += vec3(1.0, 0.85, 0.72) * (bulb * 7.0 * bevel + (halo * 2.12 + star * 7.7) * pow(front, 10.0));
    color *= 1.0 - 0.91 * dew.shade;
    color += dew.highlight * vec3(0.96, 1.13, 1.38);
    return vec4(color, 1.0);
}
