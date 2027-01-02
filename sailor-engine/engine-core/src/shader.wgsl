diagnostic(off, derivative_uniformity); // materials are picked per draw (flat), so neighbours in a 2x2 block agree; browsers refuse the shader without this
/// Weather of the game, written in by the engine (environment::weathered): how hard it rains, how wet everything is, how overcast the sky is.
const RAIN: f32 = 0.0; const WET: f32 = 0.0; const CLOUDY: f32 = 0.0; const NIGHT: f32 = 0.0;
/// 1 under a roof, 0 outside; the engine writes the houses of the game in here (environment::weathered).
fn indoors(p: vec3<f32>) -> f32 { return 0.0; }
struct Light { pos_radius: vec4<f32>, color_intensity: vec4<f32>, dir_cone: vec4<f32> };
struct Globals {
    view_proj: mat4x4<f32>, light_proj: mat4x4<f32>, sun_dir: vec4<f32>, sun_color: vec4<f32>,
    ambient: vec4<f32>, sky: vec4<f32>, eye: vec4<f32>,
    light_count: vec4<f32>, lights: array<Light, 16>,
    look: vec4<f32>,
    ground: vec4<f32>, ground2: vec4<f32>, paved: array<vec4<f32>, 32>,
};
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<storage, read> bones: array<mat4x4<f32>>;
@group(1) @binding(0) var albedo_map: texture_2d_array<f32>;
@group(1) @binding(1) var normal_map: texture_2d_array<f32>;
@group(1) @binding(2) var orm_map: texture_2d_array<f32>;
@group(1) @binding(3) var material_sampler: sampler;
@group(1) @binding(4) var sun_depth: texture_depth_2d_array;
struct Cascades { m: array<mat4x4<f32>, 3>, info: array<vec4<f32>, 3>, splits: vec4<f32> };
@group(1) @binding(8) var<uniform> cascades: Cascades;
@group(1) @binding(9) var gi_r: texture_3d<f32>;
@group(1) @binding(10) var gi_g: texture_3d<f32>;
@group(1) @binding(11) var gi_b: texture_3d<f32>;
@group(1) @binding(12) var<uniform> gi_grid: vec4<f32>; // xyz = origin of probe (0,0,0), w = spacing (0 = GI off)
// World-space irradiance (cosine-convolved L1 SH, expressed as average radiance like the old sky sample) and how much of it applies here (1 inside the grid, 0 outside).
fn gi_irradiance(world: vec3<f32>, n: vec3<f32>) -> vec4<f32> {
    if (gi_grid.w <= 0.0) { return vec4<f32>(0.0); }
    let gp = (world - gi_grid.xyz) / gi_grid.w; let uvw = (gp + vec3<f32>(0.5)) / vec3<f32>(32.0, 8.0, 32.0);
    let inside = smoothstep(0.0, 0.08, uvw.x) * smoothstep(1.0, 0.92, uvw.x) * smoothstep(0.0, 0.08, uvw.z) * smoothstep(1.0, 0.92, uvw.z) * smoothstep(-0.05, 0.05, uvw.y) * smoothstep(1.05, 0.95, uvw.y);
    if (inside <= 0.0) { return vec4<f32>(0.0); }
    let q = clamp(uvw, vec3<f32>(0.02), vec3<f32>(0.98));
    let r = textureSampleLevel(gi_r, sky_sampler, q, 0.0); let g = textureSampleLevel(gi_g, sky_sampler, q, 0.0); let b = textureSampleLevel(gi_b, sky_sampler, q, 0.0);
    let dir = vec4<f32>(n, 0.0);
    let e = vec3<f32>(0.282095 * r.x + 0.666667 * dot(r.yzw, n), 0.282095 * g.x + 0.666667 * dot(g.yzw, n), 0.282095 * b.x + 0.666667 * dot(b.yzw, n));
    return vec4<f32>(max(e, vec3<f32>(0.0)), inside);
}

@group(1) @binding(13) var actor_map: texture_2d_array<f32>;
@group(1) @binding(14) var actor_normal: texture_2d_array<f32>;
@group(1) @binding(15) var prop_map: texture_2d_array<f32>; // alpha = metal, or the leaf mask
@group(1) @binding(16) var prop_surface: texture_2d_array<f32>; // normal xy, roughness, occlusion
@group(1) @binding(17) var lamp_depth: texture_depth_2d_array; // six faces for each of the nearest lamps
@group(1) @binding(5) var shadow_sampler: sampler_comparison;
@group(1) @binding(6) var sky_map: texture_cube<f32>;
@group(1) @binding(7) var sky_sampler: sampler;
struct VIn {
    @location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>,
    @location(3) tangent: vec4<f32>, @location(4) joints: vec4<u32>, @location(5) weights: vec4<f32>,
    @location(6) m0: vec4<f32>, @location(7) m1: vec4<f32>, @location(8) m2: vec4<f32>, @location(9) m3: vec4<f32>,
    @location(10) n0: vec4<f32>, @location(11) n1: vec4<f32>, @location(12) n2: vec4<f32>,
    @location(13) color: vec4<f32>, @location(14) params: vec4<f32>, @location(15) skin_info: vec2<u32>,
};
struct VOut {
    @builtin(position) clip: vec4<f32>, @location(0) normal: vec3<f32>, @location(1) color: vec4<f32>,
    @location(2) world: vec3<f32>, @location(3) uv: vec2<f32>, @location(4) tangent: vec4<f32>,
    @location(5) params: vec4<f32>, @location(6) light_clip: vec4<f32>,
    @location(7) @interpolate(flat) surface: u32, @location(8) obj: vec3<f32>,
    @location(9) @interpolate(flat) region: i32,
};
// Mirrors rigging::DualQuat: unit dual quaternion -> rigid matrix.
fn dq_mat(r: vec4<f32>, d: vec4<f32>) -> mat4x4<f32> {
    let x = r.x; let y = r.y; let z = r.z; let w = r.w;
    let t = 2.0 * (r.w * d.xyz - d.w * r.xyz - cross(d.xyz, r.xyz));
    return mat4x4<f32>(
        vec4<f32>(1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + w * z), 2.0 * (x * z - w * y), 0.0),
        vec4<f32>(2.0 * (x * y - w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + w * x), 0.0),
        vec4<f32>(2.0 * (x * z + w * y), 2.0 * (y * z - w * x), 1.0 - 2.0 * (x * x + y * y), 0.0),
        vec4<f32>(t, 1.0));
}
fn skin(i: VIn) -> mat4x4<f32> {
    let j = i.joints + vec4<u32>(i.skin_info.x);
    if ((i.skin_info.y & 512u) != 0u) {
        // Dual-quaternion skinning: hemisphere-align to the first influence, blend, renormalize.
        let r0 = bones[j.x][0];
        var r = vec4<f32>(0.0); var d = vec4<f32>(0.0);
        for (var k = 0; k < 4; k++) {
            let b = bones[j[k]]; var wk = i.weights[k];
            if (dot(b[0], r0) < 0.0) { wk = -wk; }
            r += b[0] * wk; d += b[1] * wk;
        }
        let len = max(length(r), 1e-8); r /= len; d /= len; d -= r * dot(r, d);
        return dq_mat(r, d);
    }
    return bones[j.x] * i.weights.x + bones[j.y] * i.weights.y + bones[j.z] * i.weights.z + bones[j.w] * i.weights.w;
}
fn grass_sway(p: vec3<f32>, tv: f32) -> vec3<f32> {
    let t = g.sky.w; let k = tv * tv; var w = p;
    let swell = sin(t * 1.3 + w.x * 0.11 + w.z * 0.07) * 0.5 + 0.5; let flutter = sin(t * 4.1 + w.x * 1.7 + w.z * 1.3);
    w.x += (swell * 0.22 + flutter * 0.04) * k; w.z += (cos(t * 1.1 + w.z * 0.09) * 0.10 + flutter * 0.03) * k; w.y -= swell * 0.04 * k;
    return w;
}
// ---- GPU-generated grass: no vertex data, every blade is derived from (tile, blade index) in the vertex stage. ----
struct GrassTiles { t: array<vec4<f32>, 128> }; // x0, z0, size, blade count
@group(2) @binding(0) var<uniform> grass_tiles: GrassTiles;
const GRASS_STRIDE: u32 = 49152u;
fn gh(a: u32) -> u32 { var h = a * 747796405u + 2891336453u; h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u; return (h >> 22u) ^ h; }
fn gr(seed: u32, n: u32) -> f32 { return f32(gh(seed ^ (n * 0x9e3779b9u)) & 0xffffffu) / 16777216.0; }
@vertex fn vs_grass(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    var o: VOut; o.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0); o.normal = vec3<f32>(0.0, 1.0, 0.0); o.color = vec4<f32>(1.0); o.world = vec3<f32>(0.0); o.uv = vec2<f32>(0.0);
    o.tangent = vec4<f32>(1.0, 0.0, 0.0, 1.0); o.params = vec4<f32>(0.0, 0.0, 1.0, 102.0); o.light_clip = vec4<f32>(0.0); o.surface = 256u; o.obj = vec3<f32>(0.0); o.region = 0;
    let tile = ii / GRASS_STRIDE; let b = ii % GRASS_STRIDE; let td = grass_tiles.t[tile];
    if (f32(b) >= td.w) { return o; }
    let level = u32(round(log2(td.z / 32.0)));
    let seed = gh(b ^ gh((bitcast<u32>(i32(td.x)) * 73856093u) ^ (bitcast<u32>(i32(td.y)) * 19349663u) ^ level));
    // Blades grow in tufts: a dozen share one root spot, with bare ground between.
    let tuft = gh((b / 12u) ^ gh((bitcast<u32>(i32(td.x)) * 73856093u) ^ (bitcast<u32>(i32(td.y)) * 19349663u) ^ level ^ 977u));
    let ta = gr(seed, 0u) * 6.2831853; let trd = sqrt(gr(seed, 1u)) * (0.07 + 0.12 * gr(tuft, 3u)) * (1.0 + f32(level));
    let x = td.x + gr(tuft, 0u) * td.z + cos(ta) * trd; let z = td.y + gr(tuft, 1u) * td.z + sin(ta) * trd;
    if (distance(vec2<f32>(x, z), g.eye.xz) > 110.0 * f32(1u << level)) { return o; }
    let y = t_height(x, z);
    let clip0 = g.view_proj * vec4<f32>(x, y, z, 1.0);
    if (abs(clip0.x) > clip0.w * 1.35 || abs(clip0.y) > clip0.w * 1.35 || clip0.w < 0.0) { return o; }
    if (g.ground2.w > 0.5 || gr(seed, 2u) > t_grass_weight(x, z) * (1.0 - 0.7 * g.look.x)) { return o; } // forest floors carry sparse grass
    for (var k = 0; k < i32(g.look.z); k++) { let r = g.paved[k]; if (abs(x - r.x) < r.z && abs(z - r.y) < r.w) { return o; } }
    let grow = 1.0 + 0.9 * f32(level); let ang = gr(seed, 3u) * 6.2831853; let sa = sin(ang); let ca = cos(ang);
    let side = vec3<f32>(ca, 0.0, sa); let front = vec3<f32>(-sa, 0.0, ca);
    let tall = 0.45 + 0.9 * smoothstep(0.35, 0.7, t_noise(x * 0.21, z * 0.21, 151u)); let height = (0.16 + 0.34 * gr(seed, 4u)) * tall * (0.7 + 0.6 * gr(tuft, 5u)) * grow; let width = 0.019 * grow * grow * (0.7 + 0.6 * gr(seed, 5u)); let bend = (0.25 + 0.5 * gr(seed, 6u)) * height;
    let base = vec3<f32>(x, y - 0.03, z); var pos = base; var tv = 0.0;
    if (vi == 0u) { pos = base - side * width; } else if (vi == 1u) { pos = base + side * width; } else { pos = base + vec3<f32>(0.0, height, 0.0) + front * bend; tv = 1.0; }
    pos = grass_sway(pos, tv);
    o.clip = g.view_proj * vec4<f32>(pos, 1.0); o.world = pos; o.normal = normalize(vec3<f32>(0.0, 0.8, 0.0) + front * 0.2); o.uv = vec2<f32>(gr(seed, 7u) * 0.4, tv);
    o.tangent = vec4<f32>(side, 1.0); o.light_clip = g.light_proj * vec4<f32>(pos, 1.0); o.obj = pos;
    return o;
}
// Scanned plants (params.w >= 200): joints.y is how freely this vertex moves, 0 at the roots to 255 at the leaf tips.
fn prop_wind(i: VIn, w: vec3<f32>) -> vec3<f32> {
    let k = f32(i.joints.y) / 255.0; if (i.params.w < 199.5 || k <= 0.0) { return w; }
    let t = g.sky.w; let root = i.m3.xz; let high = clamp((w.y - i.m3.y) * 0.09, 0.012, 0.5) * k;
    let gust = 0.55 + 0.45 * sin(t * 0.7 + root.x * 0.05 + root.y * 0.04); let sway = sin(t * 1.5 + root.x * 0.6 + root.y * 0.8) * 0.6 + 0.5; let flutter = vec3<f32>(sin(t * 5.1 + w.x * 3.1 + w.y * 2.3), sin(t * 4.3 + w.z * 3.7), cos(t * 5.7 + w.z * 2.9 + w.y * 1.7));
    return w + (vec3<f32>(0.8, -0.1, 0.35) * sway * gust + flutter * 0.10 * gust) * high;
}
@vertex fn vs(i: VIn) -> VOut {
    let model = mat4x4<f32>(i.m0, i.m1, i.m2, i.m3);
    let nm = mat3x3<f32>(i.n0.xyz, i.n1.xyz, i.n2.xyz);
    let sk = skin(i); var w = model * sk * vec4<f32>(i.pos, 1.0);
    // Water vertices physically swell with the same sim-time waves that drive the fragment normal.
    if (i32(round(i.params.w)) == 101) { if (SEA) { w.y += water_height(w.xz, g.sky.w) * (1.0 - smoothstep(300.0, 900.0, distance(w.xz, g.eye.xz))); } else { w.y += water_height(w.xz, g.sky.w); } }
    if (i32(round(i.params.w)) == 102) { w = vec4<f32>(grass_sway(w.xyz, i.uv.y), 1.0); }
    w = vec4<f32>(prop_wind(i, w.xyz), 1.0);
    var o: VOut;
    o.clip = g.view_proj * w; o.world = w.xyz; o.normal = nm * (sk * vec4<f32>(i.normal, 0.0)).xyz;
    // Painted character surfaces carry their colour map in tangent (xyz albedo, w roughness): pass it through untransformed.
    let painted = (i.skin_info.y & 1024u) != 0u && i.uv.y > 1.5;
    o.tangent = select(vec4<f32>(nm * (sk * vec4<f32>(i.tangent.xyz, 0.0)).xyz, i.tangent.w), i.tangent, painted);
    o.color = i.color; o.uv = i.uv * i.params.z; if (SEA && i32(round(i.params.w)) == 101) { o.uv = vec2<f32>(WATER_LEVEL - t_height(w.x, w.z), 0.0); } o.params = i.params; o.light_clip = g.light_proj * w;
    o.surface = i.skin_info.y; o.obj = i.pos; // bind-pose position: detail sticks to skin and cloth instead of swimming
    o.region = i32(round(i.uv.x)); // material identities cannot interpolate through eye/hair/cloth codes
    return o;
}
@vertex fn vs_shadow(i: VIn) -> @builtin(position) vec4<f32> {
    return g.light_proj * mat4x4<f32>(i.m0, i.m1, i.m2, i.m3) * skin(i) * vec4<f32>(i.pos, 1.0);
}
struct CutV { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) @interpolate(flat) layer: i32, @location(2) @interpolate(flat) cut: i32 };
@vertex fn vs_shadow_cut(i: VIn) -> CutV {
    let w = mat4x4<f32>(i.m0, i.m1, i.m2, i.m3) * skin(i) * vec4<f32>(i.pos, 1.0); let code = i32(round(abs(i.tangent.w))); var o: CutV;
    o.clip = g.light_proj * vec4<f32>(prop_wind(i, w.xyz), 1.0); o.uv = i.uv; o.layer = i32(round(i.params.w)) - 200 + (code & 15) - 1; o.cut = code >> 4u; return o;
}
/// Cut-out edges (hair strands, leaves): how much of this pixel the strand covers, decided by a pattern that changes every frame, so temporal anti-aliasing turns it into a smooth edge.
fn cut_away(a: f32, edge: f32, p: vec2<f32>) -> bool {
    let cover = (a - edge) / clamp(fwidth(a), 0.04, 0.7) + 0.5; if (g.look.w < 0.5) { return cover < 0.5; }
    return cover < 0.06 + 0.88 * fract(52.9829189 * fract(dot(floor(p) + 5.588238 * g.look.w, vec2<f32>(0.06711056, 0.00583715))));
}
@fragment fn fs_shadow_cut(i: CutV) { let a = textureSample(prop_map, material_sampler, i.uv, i.layer).a; if (i.cut > 0 && a < 0.4) { discard; } }
fn fresnel(cosine: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - clamp(cosine, 0.0, 1.0), 5.0);
}
// --- Mirrors of lighting.rs (falloff, spot cone, clearcoat, foliage rim); keep in sync. ---
fn light_falloff(dist: f32, radius: f32) -> f32 {
    if (radius <= 0.0) { return 0.0; }
    let window = clamp(1.0 - pow(dist / radius, 4.0), 0.0, 1.0);
    return window * window / (dist * dist + 1.0);
}
fn spot_factor(cos_angle: f32, cone_cos: f32) -> f32 {
    if (cone_cos < -1.5) { return 1.0; }
    let t = clamp((cos_angle - cone_cos) / 0.1, 0.0, 1.0); return t * t * (3.0 - 2.0 * t);
}
fn clearcoat_fresnel(cosine: f32, strength: f32) -> f32 { return (0.04 + 0.96 * pow(1.0 - clamp(cosine, 0.0, 1.0), 5.0)) * clamp(strength, 0.0, 1.0); }
fn foliage_rim(v_dot_sun: f32, ndv: f32) -> f32 { return pow(clamp(v_dot_sun, 0.0, 1.0), 4.0) * 0.55 + pow(1.0 - clamp(ndv, 0.0, 1.0), 3.0) * 0.25; }
fn o_coat(surface: u32) -> u32 { return surface & 255u; }
fn ggx_d(ndh: f32, a2: f32) -> f32 { let d = ndh * ndh * (a2 - 1.0) + 1.0; return a2 / max(3.14159265 * d * d, 0.00001); }
// Base GGX + Lambert, with a clearcoat lobe on top whose reflectance dims the layers below (energy conserving).
fn shade(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, base: vec3<f32>, roughness: f32, metallic: f32, f0: vec3<f32>, coat: f32) -> vec3<f32> {
    let h = normalize(l + v); let ndl = max(dot(n, l), 0.0); let ndv = max(dot(n, v), 0.001); let ndh = max(dot(n, h), 0.0);
    let f = fresnel(max(dot(h, v), 0.0), f0); let a = roughness * roughness; let a2 = a * a;
    // Height-correlated Smith GGX visibility (finite even at grazing angles).
    let gv = ndl * sqrt(ndv * ndv * (1.0 - a2) + a2); let gl = ndv * sqrt(ndl * ndl * (1.0 - a2) + a2);
    let specular = ggx_d(ndh, a2) * f * 0.5 / max(gv + gl, 0.00001);
    let diffuse = (vec3<f32>(1.0) - f) * (1.0 - metallic) * base / 3.14159265;
    let vh = max(dot(h, v), 0.0); let fc = clearcoat_fresnel(vh, coat);
    // Kelemen visibility for the thin, glossy (roughness 0.2) coat layer.
    let cc = ggx_d(ndh, 0.0016) * fc * 0.25 / max(vh * vh, 0.001);
    return ((diffuse + specular) * (1.0 - fc) + vec3<f32>(cc)) * ndl;
}
const SHADOW_DISC: array<vec2<f32>, 12> = array<vec2<f32>, 12>(vec2<f32>(-0.326, -0.406), vec2<f32>(-0.840, -0.074), vec2<f32>(-0.696, 0.457), vec2<f32>(-0.203, 0.621),
    vec2<f32>(0.962, -0.195), vec2<f32>(0.473, -0.480), vec2<f32>(0.519, 0.767), vec2<f32>(0.185, -0.893), vec2<f32>(0.507, 0.064), vec2<f32>(0.896, 0.412), vec2<f32>(-0.322, -0.933), vec2<f32>(-0.792, -0.598));
fn sample_cascade(ci: i32, world0: vec3<f32>, ndl: f32, nrm: vec3<f32>) -> f32 {
    let world = world0 + nrm * cascades.info[ci].x * (0.5 + 2.2 * (1.0 - ndl)); // normal-offset: the fix for acne stripes on flat ground under a low sun
    let clip = cascades.m[ci] * vec4<f32>(world, 1.0); let p = clip.xyz / clip.w; let uv = p.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
    if (p.z <= 0.0 || p.z >= 1.0 || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) { return 1.0; }
    let texel = cascades.info[ci].x; let range = cascades.info[ci].y;
    let bias = texel * (1.0 + 2.4 * (1.0 - ndl)) / range;
    let ang = 6.2831853 * fract(sin(dot(world.xz * 37.1 + world.y * 11.3, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    let cs = cos(ang); let sn = sin(ang); let radius = 1.8 / 2048.0; var result = 0.0;
    for (var k = 0; k < 12; k++) {
        let d = SHADOW_DISC[k]; let o = vec2<f32>(d.x * cs - d.y * sn, d.x * sn + d.y * cs) * radius;
        result += textureSampleCompareLevel(sun_depth, shadow_sampler, uv + o, ci, p.z - bias);
    }
    return result / 12.0;
}
/// Shadow of a lamp or a fire, in every direction: `lamp` = (slot + 1, near), faces in the order +X -X +Y -Y +Z -Z (renderer::lamp_faces).
fn lamp_shadow(lamp: vec2<f32>, at: vec3<f32>, reach: f32, world: vec3<f32>, nrm: vec3<f32>) -> f32 {
    let d0 = distance(world, at); let v = world + nrm * (0.014 + 0.006 * d0) - at; let a = abs(v); var face = 0; var ma = a.x; var q = vec2<f32>(0.0);
    if (a.x >= a.y && a.x >= a.z) { face = select(1, 0, v.x > 0.0); q = vec2<f32>(select(-v.z, v.z, v.x > 0.0), v.y); }
    else if (a.y >= a.z) { face = select(3, 2, v.y > 0.0); ma = a.y; q = vec2<f32>(select(-v.x, v.x, v.y > 0.0), v.z); }
    else { face = select(5, 4, v.z > 0.0); ma = a.z; q = vec2<f32>(select(v.x, -v.x, v.z > 0.0), v.y); }
    let near = lamp.y; if (ma <= near) { return 1.0; } let m = ma - 0.012 - 0.008 * ma; let z = reach / (reach - near) * (1.0 - near / max(m, near)); let uv = q / ma * LAMP_ZOOM * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5); let layer = i32(lamp.x - 0.5) * 6 + face;
    let ang = 6.2831853 * fract(52.9829189 * fract(dot(world.xz * 91.7 + world.y * 47.3 + g.look.w * 5.588, vec2<f32>(0.06711056, 0.00583715)))); let cs = cos(ang); let sn = sin(ang); let soft = (1.3 + 1.8 * smoothstep(1.0, 9.0, d0)) / 512.0; var r = 0.0;
    for (var k = 0; k < 8; k++) { let d = SHADOW_DISC[k]; r += textureSampleCompareLevel(lamp_depth, shadow_sampler, uv + vec2<f32>(d.x * cs - d.y * sn, d.x * sn + d.y * cs) * soft, layer, z); }
    return r / 8.0;
}
const LAMP_ZOOM: f32 = 0.94896; // faces see 93 degrees, so soft edges never fall off a face
// Cascaded sun shadow: pick by distance from the eye, blend into the next cascade near each split, fade out past the last.
fn visibility(world: vec3<f32>, ndl: f32, nrm: vec3<f32>) -> f32 {
    let d = length(world - g.eye.xyz); var ci = 0;
    if (d > cascades.splits.x) { ci = 1; } if (d > cascades.splits.y) { ci = 2; }
    if (d > cascades.splits.z) { return 1.0; }
    var v = sample_cascade(ci, world, ndl, nrm);
    let t = smoothstep(0.82, 1.0, d / cascades.splits[ci]);
    if (t > 0.0) { if (ci < 2) { v = mix(v, sample_cascade(ci + 1, world, ndl, nrm), t); } else { v = mix(v, 1.0, t); } }
    return v;
}
// --- Rain on the ground; the same text lives in shader.wgsl and tonemap.wgsl (weather tests compare them) ---
fn puddle(p: vec2<f32>) -> f32 { let t = t_noise(p.x * 0.23, p.y * 0.23, 301u) * 0.60 + t_noise(p.x * 0.83, p.y * 0.83, 303u) * 0.28 + t_noise(p.x * 3.1, p.y * 3.1, 307u) * 0.12; return smoothstep(0.50 - 0.13 * WET, 0.63 - 0.10 * WET, t) * WET; }
/// Slope of the rings that raindrops make on standing water.
fn drop_rings(p: vec2<f32>, time: f32) -> vec2<f32> {
    var s = vec2<f32>(0.0);
    for (var k = 0; k < 3; k++) { let q = p * (2.3 + f32(k) * 0.9) + vec2<f32>(f32(k) * 7.7, f32(k) * 3.1); let c = vec2<i32>(floor(q)); let sd = u32(311 + k * 5); let beat = time * (1.1 + 0.3 * f32(k)) + t_hash(c.x, c.y, sd); let turn = i32(floor(beat)); let a = fract(beat);
        if (t_hash(c.x + turn * 17, c.y, sd + 1u) > RAIN) { continue; }
        let at = vec2<f32>(0.3) + 0.4 * vec2<f32>(t_hash(c.x + turn, c.y, sd + 2u), t_hash(c.x, c.y + turn, sd + 3u)); let d = fract(q) - at; let r = length(d); let front = a * 0.45; let w = sin((r - front) * 55.0) * smoothstep(0.09, 0.0, abs(r - front)) * (1.0 - a) * (1.0 - a); s += d / max(r, 0.01) * w; }
    return s;
}
// --- end of rain on the ground ---
// --- Mirrors of terrain.rs (noise, moisture, splat_weights, water_wave); keep in sync. ---
fn t_hash(xi: i32, zi: i32, seed: u32) -> f32 {
    var h = (bitcast<u32>(xi) * 374761393u) ^ (bitcast<u32>(zi) * 668265263u) ^ seed;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32(h & 65535u) / 65535.0;
}
fn t_noise(x: f32, z: f32, seed: u32) -> f32 {
    let xf = floor(x); let zf = floor(z); let fx = x - xf; let fz = z - zf;
    let u = fx * fx * (3.0 - 2.0 * fx); let v = fz * fz * (3.0 - 2.0 * fz); let xi = i32(xf); let zi = i32(zf);
    let a = mix(t_hash(xi, zi, seed), t_hash(xi + 1, zi, seed), u);
    let b = mix(t_hash(xi, zi + 1, seed), t_hash(xi + 1, zi + 1, seed), u);
    return mix(a, b, v);
}
fn moisture(p: vec2<f32>) -> f32 { return t_noise(p.x * 0.07, p.y * 0.07, 7u) * 0.65 + t_noise(p.x * 0.31, p.y * 0.31, 11u) * 0.35; }
const WATER_LEVEL: f32 = -0.8;
fn splat_weights(h: f32, slope: f32, m: f32) -> vec4<f32> {
    let rock = smoothstep(0.22, 0.45, slope);
    let snow = select(smoothstep(11.0, 14.0, h) * (1.0 - rock), 0.0, SEA);
    let shore = 1.0 - smoothstep(WATER_LEVEL + 0.1, WATER_LEVEL + 0.7, h);
    let dirt = max(smoothstep(0.58, 0.72, m), shore) * (1.0 - rock) * (1.0 - snow);
    let w = vec4<f32>(max(1.0 - rock - snow - dirt, 0.0), dirt, rock, snow);
    return w / (w.x + w.y + w.z + w.w);
}
/// The engine writes `true` here for games at sea (terrain::shader_text).
const SEA: bool = false;
/// Mirror of terrain::sea_height.
fn t_sea(x: f32, z: f32) -> f32 {
    var fbm = 0.0; var amp = 1.0; var f = 0.035;
    for (var o = 0u; o < 5u; o++) { fbm += (t_noise(x * f, z * f, 3u + o) - 0.5) * amp; amp *= 0.5; f *= 2.03; }
    let wx = x + 150.0 * (t_noise(x * 0.0083, z * 0.0083, 41u) - 0.5) + 44.0 * (t_noise(x * 0.027, z * 0.027, 43u) - 0.5); let wz = z + 150.0 * (t_noise(x * 0.0083, z * 0.0083, 47u) - 0.5) + 44.0 * (t_noise(x * 0.027, z * 0.027, 53u) - 0.5);
    let m = smoothstep(0.60, 0.78, t_noise((wx * 0.8 + wz * 0.6) * 0.0052 + 3.7, (wz * 0.8 - wx * 0.6) * 0.0052 + 1.3, 31u)) * smoothstep(80.0, 170.0, length(vec2<f32>(x, z)));
    let land = fbm * 7.0 + 3.0 + 21.0 * t_noise(x * 0.012, z * 0.012, 19u) * m; let bed = -8.0 + fbm * 2.0; return bed + (land - bed) * m;
}
/// Mirror of terrain::height (parity-tested on a real compute adapter).
fn own_land(h: f32, x: f32, z: f32) -> f32 { return h; }
fn path_wear(p: vec2<f32>) -> f32 { return 0.0; }
fn t_height(x: f32, z: f32) -> f32 {
    if (SEA) { return t_sea(x, z); }
    var fbm = 0.0; var amp = 1.0; var f = 0.035;
    for (var o = 0u; o < 5u; o++) { fbm += (t_noise(x * f, z * f, 3u + o) - 0.5) * amp; amp *= 0.5; f *= 2.03; }
    let edge = max(abs(x), abs(z)); let ramp = smoothstep(22.0, 40.0, edge);
    let mountains = smoothstep(55.0, 85.0, edge) * 9.0 * t_noise(x * 0.02, z * 0.02, 19u);
    let ld = length(vec2<f32>(x - 34.0, z - 6.0)) / 15.0; let basin = 3.2 * (1.0 - smoothstep(0.0, 1.0, ld));
    let hills = (fbm * 7.0 + 1.6) * ramp + mountains;
    return own_land(-0.15 + hills * smoothstep(0.7, 1.3, ld) - basin, x, z);
}
/// Mirror of vegetation::grass_weight.
fn t_grass_weight(x: f32, z: f32) -> f32 {
    let h = t_height(x, z); if (h < WATER_LEVEL + 0.35) { return 0.0; }
    let e = 0.25; let n = normalize(vec3<f32>(t_height(x - e, z) - t_height(x + e, z), 2.0 * e, t_height(x, z - e) - t_height(x, z + e)));
    return splat_weights(h, 1.0 - n.y, moisture(vec2<f32>(x, z))).x * (1.0 - path_wear(vec2<f32>(x, z)));
}
fn wave_grad(p: vec2<f32>, t: f32, d: vec2<f32>, k: f32, a: f32, w: f32) -> vec2<f32> { return a * k * d * cos(k * dot(d, p) + w * t); }
fn wave_h(p: vec2<f32>, t: f32, d: vec2<f32>, k: f32, a: f32, w: f32) -> f32 { return a * sin(k * dot(d, p) + w * t); }
fn water_height(p: vec2<f32>, t: f32) -> f32 {
    return wave_h(p, t, vec2<f32>(0.8, 0.6), 0.9, 0.12, 1.4) + wave_h(p, t, vec2<f32>(-0.4, 0.92), 1.7, 0.06, 2.3)
        + wave_h(p, t, vec2<f32>(0.1, -1.0), 3.1, 0.025, 3.6);
}
fn water_normal(p: vec2<f32>, t: f32) -> vec3<f32> {
    let g = wave_grad(p, t, vec2<f32>(0.8, 0.6), 0.9, 0.12, 1.4) + wave_grad(p, t, vec2<f32>(-0.4, 0.92), 1.7, 0.06, 2.3)
        + wave_grad(p, t, vec2<f32>(0.1, -1.0), 3.1, 0.025, 3.6);
    return normalize(vec3<f32>(-g.x, 1.0, -g.y));
}
fn sea_normal(p: vec2<f32>, t: f32, far: f32) -> vec4<f32> { return vec4<f32>(water_normal(p, t), 0.0); }
// Water sky reflection: near-zero looking down, restrained sheen only at grazing angles (no icy crests).
const WATER_REFL_MIN: f32 = 0.02;
const WATER_REFL_MAX: f32 = 0.35;
fn water_reflect(ndv: f32) -> f32 { return mix(WATER_REFL_MIN, WATER_REFL_MAX, pow(clamp(1.0 - ndv, 0.0, 1.0), 4.0)); }
const WATER_SHALLOW = vec3<f32>(0.018, 0.075, 0.11);
const WATER_DEEP = vec3<f32>(0.002, 0.012, 0.032);
// Triplanar weights and whiteout-blended normals (planes x: zy, y: xz, z: xy) for UV-less synthesized surfaces.
fn tri_weights(n: vec3<f32>) -> vec3<f32> { let w = pow(abs(n), vec3<f32>(4.0)); return w / max(w.x + w.y + w.z, 1e-5); }
fn tri_normal(n: vec3<f32>, w: vec3<f32>, tx: vec3<f32>, ty: vec3<f32>, tz: vec3<f32>) -> vec3<f32> {
    let a = vec3<f32>(tx.xy + n.zy, abs(tx.z) * n.x); let b = vec3<f32>(ty.xy + n.xz, abs(ty.z) * n.y); let c = vec3<f32>(tz.xy + n.xy, abs(tz.z) * n.z);
    return normalize(a.zyx * w.x + b.xzy * w.y + c.xyz * w.z);
}
// CPU mirror: skin_micro.rs. Continuous pore relief in metres, never pigment speckles.
fn micro_hash(c: vec3<i32>, seed: u32) -> f32 {
    var h = (bitcast<u32>(c.x)*374761393u) ^ (bitcast<u32>(c.y)*668265263u) ^ (bitcast<u32>(c.z)*2246822519u) ^ seed;
    h = (h ^ (h >> 13u))*1274126177u; return f32(h & 65535u)/65535.0;
}
fn micro_slope(p: vec3<f32>, lips: bool) -> vec3<f32> { // how the surface height changes per metre: pores about half a millimetre apart, creases on the lips
    if (lips) { let a = p.x*18000.0+sin(p.y*1600.0)*0.7; return vec3<f32>(-0.000018*8.0*pow(0.5+0.5*sin(a),7.0)*0.5*cos(a)*18000.0, 0.0, 0.0); }
    let q=p*2200.0; let c=vec3<i32>(floor(q)); var nearest=4.0; var to=vec3<f32>(0.0);
    for (var x=-1; x<=1; x++) { for (var y=-1; y<=1; y++) { for (var z=-1; z<=1; z++) {
        let a=c+vec3<i32>(x,y,z); let d=q-(vec3<f32>(a)+vec3<f32>(micro_hash(a,31u),micro_hash(a,47u),micro_hash(a,59u)));
        if (dot(d,d)<nearest) { nearest=dot(d,d); to=d; }
    } } }
    return to*(0.000016*40.0*2200.0*exp(-nearest*20.0));
}
// Energy-normalized longitudinal R/TT/TRT fibre approximation with separate azimuth lobes and pigment absorption.
// This is a real-time cylinder model, not measured multiple scattering or a path-traced Marschner BSDF.
fn hair_spec(n: vec3<f32>, tangent: vec3<f32>, l: vec3<f32>, v: vec3<f32>, base: vec3<f32>, realism: f32) -> vec3<f32> {
    let t = normalize(tangent + vec3<f32>(1e-6));
    let sl = clamp(dot(t,l),-0.9999,0.9999); let sv = clamp(dot(t,v),-0.9999,0.9999);
    let theta = (asin(sl) + asin(sv))*0.5;
    let lp = normalize(l - t * sl + vec3<f32>(1e-6)); let vp = normalize(v - t * sv + vec3<f32>(1e-6));
    let az = clamp(dot(lp,vp),-1.0,1.0); let width = mix(0.18,0.12,realism);
    let tilt=0.05236; // 3 degree cuticle tilt, different longitudinal shifts for each scattering order
    let r = exp(-0.5 * pow((theta + 2.0*tilt)/width,2.0))/(2.506628*width) * (0.25+0.75*max(az,0.0));
    let tt = exp(-0.5 * pow((theta - tilt)/(width*0.7),2.0))/(2.506628*width*0.7) * pow(max(-az,0.0),4.0);
    let trt = exp(-0.5 * pow((theta - 4.0*tilt)/(width*1.7),2.0))/(2.506628*width*1.7) * (0.25+0.75*pow(max(az,0.0),2.0));
    let absorption = -log(max(base,vec3<f32>(0.002)));
    let f = 0.046 + 0.954 * pow(1.0-sqrt(max((1.0+az)*0.5,0.0)),5.0);
    let visibility = sqrt(max(1.0-sl*sl,0.0));
    let own = base / max(max(base.r, max(base.g, base.b)), 0.02); // neighbouring strands catch and tint part of the mirror light
    return (mix(vec3<f32>(1.0), own, 0.45)*(r*f) + exp(-absorption*0.65)*tt*(1.0-f)*(1.0-f) + exp(-absorption*1.4)*trt*f*(1.0-f)*(1.0-f)) * visibility * 0.12;
}
// Pre-integrated curved-surface diffusion, CPU-authored RGB profile in material layer 13.
const SKIN_LUT_LAYER: i32 = 17;
fn skin_light(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, base: vec3<f32>, rough: f32, curvature: f32) -> vec3<f32> {
    let ndl = max(dot(n,l),0.0);
    // Blend two specular-only lobes; don't add a second Lambert layer or exceed their total weight.
    let oil = shade(n,v,l,vec3<f32>(0.0),max(rough*0.55,0.16),0.0,vec3<f32>(0.028),0.0);
    let broad = shade(n,v,l,vec3<f32>(0.0),max(rough,0.35),0.0,vec3<f32>(0.028),0.0);
    let uv = clamp(vec2<f32>(dot(n,l)*0.5+0.5,curvature),vec2<f32>(0.5/512.0),vec2<f32>(1.0-0.5/512.0));
    let legacy_diffuse = textureSampleLevel(albedo_map,material_sampler,uv,SKIN_LUT_LAYER,0.0).rgb;
    let diffuse=select(legacy_diffuse,vec3<f32>(ndl),g.light_count.z>0.5);
    // LUT replaces diffuse, not additive wrap light. Macro normal controls scattering; pores stay in specular.
    return vec3<f32>(0.972)*base*diffuse/3.14159265 + oil*0.22 + broad*0.78;
}
// Procedural anatomical thickness in millimetres, not a measured back-face thickness buffer.
fn skin_thickness(p:vec3<f32>,region:i32)->f32 {
    let ear=smoothstep(0.080,0.11,abs(p.x));
    let nose=exp(-pow(p.x/0.014,2.0)-pow((p.y-g.ambient.y+0.035)/0.018,2.0));
    return mix(mix(5.0,1.0,ear),0.8,max(nose,select(0.0,1.0,region==13)));
}
fn grit(p: vec2<f32>) -> f32 { return t_noise(p.x * 30.0, p.y * 30.0, 83u) * 0.5 + t_noise(p.x * 90.0, p.y * 90.0, 89u) * 0.35 + t_noise(p.x * 1.2, p.y * 1.2, 97u) * 0.25; }
struct SurfaceOutput { @location(0) color:vec4<f32>, @location(1) irradiance:vec4<f32>, @location(2) pigment:vec4<f32> };
const HUMANOID_FLAG: u32 = 1024u;
// ---- scanned ground: four photographed layers (grass, soil, rock, snow) blended by their own height, each seen at two scales so the tiling never shows. ----
struct GroundScan { base: vec3<f32>, n: vec3<f32>, rough: f32, ao: f32 };
struct Scan { c: vec4<f32>, s: vec4<f32> };
fn scan2(p: vec2<f32>, layer: i32, metres: f32, mixv: f32) -> Scan {
    let a = p / metres; let q = vec2<f32>(p.x * 0.8 - p.y * 0.6, p.x * 0.6 + p.y * 0.8) / (metres * 2.7) + 0.37; var o: Scan;
    o.c = mix(textureSample(prop_map, material_sampler, a, layer), textureSample(prop_map, material_sampler, q, layer), mixv);
    let s0 = textureSample(prop_surface, material_sampler, a, layer); let s1 = textureSample(prop_surface, material_sampler, q, layer); let m1 = s1.rg * 2.0 - 1.0; // turn the second copy's relief back into the first one's frame
    o.s = mix(s0, vec4<f32>(vec2<f32>(m1.x * 0.8 - m1.y * 0.6, m1.x * 0.6 + m1.y * 0.8) * 0.5 + 0.5, s1.ba), mixv); return o;
}
fn ground_scan(w: vec3<f32>, n: vec3<f32>, k: vec4<f32>, first: i32) -> GroundScan {
    let v = smoothstep(0.3, 0.7, t_noise(w.x * 0.23, w.z * 0.23, 141u)); let broad = t_noise(w.x * 0.045, w.z * 0.045, 143u) * 0.6 + t_noise(w.x * 0.19, w.z * 0.19, 147u) * 0.4;
    let g0 = scan2(w.xz, first, 2.6, v); let g1 = scan2(w.xz, first + 1, 2.4, v); let g3 = scan2(w.xz, first + 3, 3.2, v);
    let side = abs(n.x) > abs(n.z); let rp = select(select(vec2<f32>(w.x, -w.y), vec2<f32>(w.z, -w.y), side), w.xz, n.y > 0.72); let g2 = scan2(rp, first + 2, 5.5, v);
    let rag = (t_noise(w.x * 1.3, w.z * 1.3, 149u) - 0.5) * 0.5 + (t_noise(w.x * 4.7, w.z * 4.7, 151u) - 0.5) * 0.3; // soil frays into the grass, no drawn outline
    let h = vec4<f32>(g0.c.a, g1.c.a, g2.c.a, g3.c.a) * 0.55 + k + vec4<f32>(rag, -rag, 0.0, 0.0) * 4.0 * k.x * k.y; let top = max(max(h.x, h.y), max(h.z, h.w)); var b = max(h - (top - 0.16), vec4<f32>(0.0)) * step(vec4<f32>(0.004), k); b /= max(b.x + b.y + b.z + b.w, 1e-4);
    var o: GroundScan; let c = g0.c.rgb * vec3<f32>(0.84, 0.97, 0.80) * b.x + g1.c.rgb * b.y + g2.c.rgb * b.z + g3.c.rgb * b.w; o.base = c * mix(0.74, 1.18, broad);
    let s = g0.s * b.x + g1.s * b.y + g2.s * b.z + g3.s * b.w; o.rough = clamp(s.b, 0.25, 1.0); o.ao = s.a; let m = (s.rg * 2.0 - 1.0) * 1.15;
    let flat_n = vec3<f32>(m.x, 0.0, -m.y); let wall = select(vec3<f32>(m.x, m.y, 0.0), vec3<f32>(0.0, m.y, m.x), side); o.n = normalize(n + mix(flat_n, wall, b.z * step(n.y, 0.72))); return o;
}
fn surface(i: VOut, front: bool) -> SurfaceOutput {
    let mode = i32(round(i.params.w)); // interpolated floats like 3.9999 must not flip to another layer
    let terrain = mode == 100; let water = mode == 101; let grass_blade = mode == 102;
    // Derivatives must execute outside divergent material branches; world units are metres.
    let macro_n = normalize(i.normal);
    let distance_dx = length(dpdx(i.world)); let distance_dy = length(dpdy(i.world));
    let curvature = clamp((length(dpdx(macro_n))+length(dpdy(macro_n))) / max(distance_dx+distance_dy,0.000001) * 0.001,0.0,1.0);
    let layer = select(mode, 0, mode >= 100);
    // Actor pictures: tangent.xy is the picture coordinate, uv.y says which picture (see actor.rs TEXTURED).
    let pic_dx = dpdx(i.tangent.xy); let pic_dy = dpdy(i.tangent.xy); let pos_dx = dpdx(i.world); let pos_dy = dpdy(i.world);
    let pic = select(0, i32(round(i.uv.y / max(i.params.z, 0.001))) - 4, (i.surface & HUMANOID_FLAG) != 0u && i.uv.y / max(i.params.z, 0.001) > 3.5);
    var strand = i.tangent.xyz;
    // Terrain samples its detail maps in world space so the floor, hills and rocks tile seamlessly.
    let uv = select(i.uv, i.world.xz * 0.5, terrain);
    var base = textureSample(albedo_map, material_sampler, uv, layer).rgb * pow(i.color.rgb, vec3<f32>(2.2));
    var orm = textureSample(orm_map, material_sampler, uv, layer).rgb;
    var roughness = clamp(i.params.x * orm.g, 0.07, 1.0); var metallic = clamp(i.params.y * orm.b, 0.0, 1.0);
    var n = normalize(i.normal); if (!front) { n = -n; }
    // Synthesized detail layer, always sampled (uniform control flow): character skin/cloth, world metal/rock/leaf, terrain rock.
    let humanoid = (i.surface & HUMANOID_FLAG) != 0u;
    let region = i.region; // flat material regions; uv.y remains the smoothly varying paint/iris coordinate
    let custom_ground = terrain && g.ground2.w > 0.5;
    let world_tri = (layer >= 6 && layer <= 12) || layer >= 18 || custom_ground;
    var dl = layer; var dp = i.world * i.params.z * 0.5; var tn = n;
    if (humanoid) { let skinlike = region == 0 || region == 13; dl = select(5, 4, skinlike); dp = i.obj * select(9.0, 5.0, skinlike); tn = normalize(i.obj - vec3<f32>(0.0, i.obj.y, 0.0) + vec3<f32>(0.0, 0.3, 0.0)); }
    let scanned_ground = mode == 100 && g.look.y > 0.5 && g.ground2.w < 0.5; var scan_ao = 1.0;
    if (terrain) { dl = select(7, 18 + i32(round(g.ground2.w - 1.0)), custom_ground); dp = select(i.world * 0.55, i.world * 0.5, custom_ground); }
    let tw = tri_weights(select(n, tn, humanoid));
    // Parallax (bump offset): each triplanar projection shifts its lookup along the view direction by the height map, so relief has depth up close.
    let vw = normalize(g.eye.xyz - i.world); let ps = select(0.0, 0.035, world_tri);
    let hx0 = textureSample(orm_map, material_sampler, dp.zy, dl).a; let hy0 = textureSample(orm_map, material_sampler, dp.xz, dl).a; let hz0 = textureSample(orm_map, material_sampler, dp.xy, dl).a;
    let px = dp.zy - vw.zy / max(abs(vw.x), 0.3) * (hx0 - 0.5) * ps; let py = dp.xz - vw.xz / max(abs(vw.y), 0.3) * (hy0 - 0.5) * ps; let pz = dp.xy - vw.xy / max(abs(vw.z), 0.3) * (hz0 - 0.5) * ps;
    let ta = textureSample(albedo_map, material_sampler, px, dl).rgb * tw.x + textureSample(albedo_map, material_sampler, py, dl).rgb * tw.y + textureSample(albedo_map, material_sampler, pz, dl).rgb * tw.z;
    let to4 = textureSample(orm_map, material_sampler, px, dl) * tw.x + textureSample(orm_map, material_sampler, py, dl) * tw.y + textureSample(orm_map, material_sampler, pz, dl) * tw.z;
    let to = to4.rgb; let height = to4.a;
    let tnx = textureSample(normal_map, material_sampler, px, dl).xyz * 2.0 - 1.0;
    let tny = textureSample(normal_map, material_sampler, py, dl).xyz * 2.0 - 1.0;
    let tnz = textureSample(normal_map, material_sampler, pz, dl).xyz * 2.0 - 1.0;
    let detail_n = tri_normal(n, tri_weights(n), tnx, tny, tnz);
    // Second scale of the same scan (5.3x finer, offset): breaks the tile repeat and multiplies apparent texel density, for the price of six taps.
    let k2 = 5.3; let o2 = vec3<f32>(0.37, 0.61, 0.83);
    let q2x = (dp.zy + o2.xy) * k2; let q2y = (dp.xz + o2.yz) * k2; let q2z = (dp.xy + o2.zx) * k2;
    let da = textureSample(albedo_map, material_sampler, q2x, dl).rgb * tw.x + textureSample(albedo_map, material_sampler, q2y, dl).rgb * tw.y + textureSample(albedo_map, material_sampler, q2z, dl).rgb * tw.z;
    let dn1 = textureSample(normal_map, material_sampler, q2x, dl).xyz * 2.0 - 1.0; let dn2 = textureSample(normal_map, material_sampler, q2y, dl).xyz * 2.0 - 1.0; let dn3 = textureSample(normal_map, material_sampler, q2z, dl).xyz * 2.0 - 1.0;
    let fine_n = tri_normal(n, tw, dn1, dn2, dn3);
    let scan_on = world_tri && dl >= 18;
    let fine_mix = select(0.0, 1.0, scan_on);
    // Uniform derivative evaluation avoids derivative-uniformity violations across material boundaries.
    let wx=dpdx(i.world); let wy=dpdy(i.world); let ox=dpdx(i.obj); let oy=dpdy(i.obj); var micro=vec3<f32>(0.0);
    if (humanoid && (region==0 || region==13)) { // pores, only where a pixel is small enough to hold them
        let seen=1.0-smoothstep(0.00016,0.00065,max(length(ox),length(oy)));
        if (seen>0.0) { let sl=micro_slope(i.obj,region==13); let r1=cross(wy,n); let r2=cross(n,wx); let det=dot(wx,r1); if (abs(det)>1e-12) { micro=-(dot(sl,ox)*r1+dot(sl,oy)*r2)/det*seen; let ml=length(micro); micro*=min(1.0,0.5/max(ml,1e-5)); } }
    }
    var skin = false; var hair = false; var cornea = false;
    if (humanoid) {
        let tint = array<vec3<f32>, 5>(vec3<f32>(0.11, 0.06, 0.035), vec3<f32>(1.0), pow(i.color.rgb, vec3<f32>(2.2)), vec3<f32>(0.10, 0.12, 0.17), vec3<f32>(0.07, 0.055, 0.05));
        let r = clamp(region, -1, 3); skin = region == 0 || region == 13; hair = region == -1; cornea = region == 7;
        // uv.y: lips up to 0.6 (soft rose blend), sclera -0.4, iris/pupil -1.
        let painted = i.uv.y / max(i.params.z, 0.001) > 1.5;
        let lips = select(clamp(i.uv.y, 0.0, 1.0), 0.0, painted);
        base = mix(ta * tint[r + 1], ta * mix(vec3<f32>(0.86, 0.56, 0.58), vec3<f32>(0.66, 0.38, 0.34), g.ambient.w), lips * mix(0.7, 1.0, g.ambient.w));
        roughness = clamp(to.g * select(1.0, 0.7, r == 3), 0.1, 1.0); metallic = 0.0; orm = vec3<f32>(to.r, 1.0, 0.0);
        n = normalize(mix(n, detail_n, select(0.55, mix(0.12, 0.30, g.ambient.w), skin)));
        if (hair) {
            // Pigment (tangent.w): 0 platinum/golden blonde .. 1 near-black brown, blended in log space like melanin.
            let pig = clamp(i.tangent.w, 0.0, 1.0);
            let light = vec3<f32>(0.62, 0.40, 0.14); let dark = vec3<f32>(0.013, 0.0065, 0.004);
            base = exp(mix(log(light), log(dark), pig));
            // Strand-to-strand albedo variation across the flow direction.
            let across = normalize(cross(i.tangent.xyz, normalize(i.normal)) + vec3<f32>(1e-5));
            let k = dot(i.obj, vec3<f32>(across.x, across.y, across.z));
            let strand = t_noise(k * 2600.0, 0.5, 41u) * 0.6 + t_noise(k * 700.0, 1.5, 43u) * 0.4;
            base *= mix(0.86 + 0.26 * strand, 0.72 + 0.5 * strand, g.ambient.w);
            roughness = 0.42; n = normalize(i.normal);
        }
        if (painted && !hair) {
            // Painted colour map (skin, scalp, lips, cloth): the triplanar detail layer only modulates its brightness.
            let ref_lum = select(0.585, 0.229, skin);
            let detail = clamp(dot(ta, vec3<f32>(0.2126, 0.7152, 0.0722)) / ref_lum, 0.6, 1.4);
            base = max(i.tangent.xyz, vec3<f32>(0.0)) * mix(1.0, detail, select(0.6, 0.35, skin));
            roughness = clamp(i.tangent.w * mix(1.0, to.g / 0.6, 0.25), 0.15, 1.0);
        }
        if (skin && !painted) {
            // Skin pigment (tangent.w): 0 fair .. 1 deep brown.
            let tone = clamp(i.tangent.w, 0.0, 1.0);
            base *= exp(mix(vec3<f32>(0.0), log(vec3<f32>(0.30, 0.20, 0.15)), tone));
            base = mix(base, vec3<f32>(dot(base, vec3<f32>(0.3, 0.59, 0.11))), 0.18 * g.ambient.w); // photoreal skin is less saturated than stylized
            let lum = dot(base, vec3<f32>(0.2126, 0.7152, 0.0722));
            base = mix(base, vec3<f32>(0.86, 0.55, 0.52) * (0.55 + 0.45 * lum / max(dot(vec3<f32>(0.86, 0.55, 0.52), vec3<f32>(0.2126, 0.7152, 0.0722)), 0.01)) * 0.75, 0.75 * (1.0 - g.ambient.w)); // feature-animation skin: porcelain rose, not peach
            let cheek = exp(-pow((abs(i.obj.x)-g.ambient.z*1.35)/0.026, 2.0)-pow((i.obj.y-g.ambient.y+0.036)/0.022, 2.0));
            let blush = mix(0.24, 0.05, g.ambient.w);
            base *= vec3<f32>(1.0 + cheek*blush*0.3, 1.0-cheek*blush, 1.0-cheek*blush*0.55);
            roughness = mix(0.62, roughness, g.ambient.w); // stylized skin is velvety, never oily
            let freckle = smoothstep(0.83, 0.92, t_noise(i.obj.x*2000.0, i.obj.y*2000.0, 83u));
            base *= 1.0 - freckle*cheek*0.12*g.ambient.w;
        }
        if (region >= 4 && region <= 7) {
            skin = false; n = normalize(i.normal); orm = vec3<f32>(1.0); roughness = 0.36;
            let q = vec2<f32>(i.obj.x-select(-g.ambient.z, g.ambient.z, i.obj.x>0.0), i.obj.y-g.ambient.y);
            let radial = clamp(-i.uv.y - 1.0, 0.0, 1.0); let angle = atan2(q.y,q.x);
            let fibers = 0.5 + 0.5*sin(angle*93.0 + radial*28.0) * sin(angle*47.0-radial*13.0);
            base = vec3<f32>(0.80,0.78,0.74);
            if (region == 4) {
                // Sclera: off-white, warmer and pinker toward the corners, with faint vessels.
                let side = clamp(abs(q.x) / max(g.ambient.z * 0.9, 0.001), 0.0, 1.0);
                let vessel = smoothstep(0.92, 0.99, t_noise(i.obj.x * 3200.0, i.obj.y * 3200.0 + i.obj.z * 900.0, 151u)) * side;
                base = mix(vec3<f32>(0.82, 0.80, 0.76), vec3<f32>(0.80, 0.66, 0.62), side * side * 0.6) * (1.0 - 0.25 * vessel * g.ambient.w) + vec3<f32>(0.05, 0.0, 0.0) * vessel * g.ambient.w;
            }
            if (region == 5) {
                // Iris pigment (tangent.w): 0 blue .. 0.5 green/hazel .. 1 brown. Lighter inner ring, dark limbal ring.
                let pig = clamp(i.tangent.w, 0.0, 1.0);
                let outer = mix(mix(vec3<f32>(0.05,0.28,0.70), vec3<f32>(0.05,0.12,0.05), smoothstep(0.0,0.5,pig)), vec3<f32>(0.07,0.032,0.012), smoothstep(0.5,1.0,pig));
                let inner = mix(mix(vec3<f32>(0.42,0.74,1.0), vec3<f32>(0.32,0.30,0.10), smoothstep(0.0,0.5,pig)), vec3<f32>(0.30,0.16,0.05), smoothstep(0.5,1.0,pig));
                // Stroma: radial fibre bundles with crypts (dark lacunae), a bright collarette ring around the pupil zone,
                // a darker pupillary ruff at the pupil edge and a dark limbal ring at the rim.
                let a8 = angle * 8.0;
                let bundles = 0.5 + 0.5 * sin(angle * 61.0 + 3.0 * sin(a8 + radial * 6.0));
                let crypt = smoothstep(0.55, 0.8, t_noise(angle * 9.0 + 40.0, radial * 7.0, 131u)) * smoothstep(0.35, 0.5, radial) * (1.0 - smoothstep(0.75, 0.85, radial));
                let collarette = exp(-pow((radial - 0.38) / 0.05, 2.0)) * (0.7 + 0.3 * sin(angle * 23.0));
                base = mix(inner, outer, smoothstep(0.15, 0.85, radial)) * (0.62 + 0.38 * fibers + 0.30 * bundles) * (1.0 - 0.45 * crypt) * (1.0 + 0.55 * collarette);
                base *= 1.0 - 0.45 * smoothstep(0.12, 0.0, radial - 0.02);
                base *= mix(2.4, 1.0, g.ambient.w); base *= 1.0-0.82*smoothstep(0.80,1.0,radial); roughness=0.30;
            }
            if (region == 6) { base=vec3<f32>(0.002,0.003,0.002); roughness=0.20; }
            if (cornea) { base=vec3<f32>(0.0); roughness=0.07; if (!front) { discard; } }
        }
        if (region == 8) { skin=false; base=vec3<f32>(0.65,0.51,0.30); roughness=0.48; metallic=0.15; }
        if (region == 9) { skin=false; base=vec3<f32>(0.055,0.012,0.009); roughness=0.7; n=normalize(i.normal); }
        if (region >= 10 && region <= 12) { skin=false; base=i.tangent.xyz; roughness=i.tangent.w; metallic=0.0; orm=vec3<f32>(1.0); n=normalize(i.normal); }
        if (skin && pic == 0) { n=normalize(n+micro*(0.25+g.ambient.w*0.5)); }
        if (pic > 0) {
            let at = i32(round(i.color.r)) + pic - 1; let t = textureSampleGrad(actor_map, material_sampler, i.tangent.xy, at, pic_dx * 0.7, pic_dy * 0.7);
            if (pic == 3) { if (cut_away(t.a, select(0.5, mix(0.5, 0.24, smoothstep(1.5, 6.0, distance(i.world, g.eye.xyz))), hair), i.clip.xy)) { discard; } } // far strands are thinner than a pixel: count them generously, or hair goes see-through
            base = t.rgb; roughness = clamp(i.tangent.z, 0.07, 1.0); metallic = 0.0; orm = vec3<f32>(i.tangent.w, 1.0, 0.0);
            let gn = normalize(i.normal); let face = select(-gn, gn, front || hair); let det = pic_dx.x * pic_dy.y - pic_dx.y * pic_dy.x; let sgn = select(-1.0, 1.0, det >= 0.0);
            var tu = (pos_dx * pic_dy.y - pos_dy * pic_dx.y) * sgn; var tv = (pos_dy * pic_dx.x - pos_dx * pic_dy.x) * sgn; tu -= gn * dot(tu, gn); tv -= gn * dot(tv, gn);
            let lu = length(tu); let lv = length(tv); n = face;
            if (lu > 1e-9 && lv > 1e-9) { let m = textureSampleGrad(actor_normal, material_sampler, i.tangent.xy, at, pic_dx * 0.7, pic_dy * 0.7).xyz * 2.0 - 1.0; n = normalize(tu / lu * m.x - tv / lv * m.y + face * max(m.z, 0.2)); strand = tv / lv; }
            if (hair) { n = face; } if (skin) { n = normalize(n + micro * 0.8); }
        }
    }
    if (world_tri) {
        base = ta * mix(vec3<f32>(1.0), vec3<f32>(0.55) + da * 0.9, 0.55 * fine_mix) * pow(i.color.rgb, vec3<f32>(2.2)); roughness = clamp(i.params.x * to.g, 0.07, 1.0); metallic = clamp(i.params.y * to.b, 0.0, 1.0);
        orm = vec3<f32>(to.r, 1.0, 0.0); n = normalize(detail_n + (fine_n - n) * 0.65 * fine_mix);
        // Break up tiling and ground the object: slow tone drift, grime pooling near the ground, rain streaks down upper faces.
        let drift = t_noise(i.world.x * 0.21 + i.world.z * 0.17, i.world.y * 0.23, 71u);
        let grime = 1.0 - 0.4 * exp(-max(i.world.y, 0.0) / 0.45);
        let streak = 1.0 - 0.16 * smoothstep(0.55, 0.9, t_noise((i.world.x + i.world.z) * 3.1, i.world.y * 0.12, 77u)) * smoothstep(0.5, 3.0, i.world.y);
        base *= mix(0.8, 1.14, drift) * grime * streak;
        // Height-driven weathering: dirt settles in the low parts, and edges (mesh curvature) wear through on the high parts.
        base = mix(base, base * vec3<f32>(0.62, 0.57, 0.5), (1.0 - smoothstep(0.12, 0.5, height)) * 0.45);
        let edge = clamp(curvature * 1000.0 * 0.04, 0.0, 1.0) * smoothstep(0.3, 0.75, height);
        base = mix(base, min(base * 1.4 + vec3<f32>(0.03), vec3<f32>(1.0)), edge * 0.7); roughness = clamp(roughness - 0.22 * edge, 0.07, 1.0);
    }
    if (terrain) {
        var w_lin = splat_weights(i.world.y, 1.0 - n.y, moisture(i.world.xz)); w_lin = mix(w_lin, vec4<f32>(0.0, 1.0, 0.0, 0.0), path_wear(i.world.xz));
        let detail = dot(base, vec3<f32>(0.33)) * 1.6; // layer-0 luminance as micro detail
        let rock_n = t_noise(i.world.x * 1.3, i.world.z * 1.3 + i.world.y, 23u);
        var grass = vec3<f32>(0.11, 0.25, 0.05) * (0.8 + detail * 0.4);
        var dirt = vec3<f32>(0.20, 0.155, 0.11) * (0.75 + t_noise(i.world.x * 2.0, i.world.z * 2.0, 29u) * 0.5);
        let rock = vec3<f32>(0.20, 0.19, 0.18) * (0.6 + rock_n * 0.8) * (0.45 + dot(ta, vec3<f32>(0.33)) * 1.3);
        let snow = vec3<f32>(0.85, 0.88, 0.93);
        // Height-based layer blending: each layer has a micro-height, so transitions break up (dirt pokes through grass, rock through snow) instead of cross-fading.
        let lh = vec4<f32>(0.30 + detail * 0.25, 0.45 + t_noise(i.world.x * 3.1, i.world.z * 3.1, 31u) * 0.35, 0.55 + dot(ta, vec3<f32>(0.33)) * 0.9, 0.40 + rock_n * 0.2);
        let top = max(max(w_lin.x + lh.x, w_lin.y + lh.y), max(w_lin.z + lh.z, w_lin.w + lh.w));
        let wb = max(w_lin + lh - vec4<f32>(top - 0.22), vec4<f32>(0.0)) * select(vec4<f32>(0.0), vec4<f32>(1.0), w_lin > vec4<f32>(0.002));
        let w = select(w_lin, wb / max(wb.x + wb.y + wb.z + wb.w, 0.0001), wb.x + wb.y + wb.z + wb.w > 0.0001);
        // Forest floor (g.look.x): mossy, shaded ground with leaf-litter patches and dappled light, fading out toward open grass.
        let ff = g.look.x;
        if (ff > 0.001) {
            let litter = smoothstep(0.42, 0.62, t_noise(i.world.x * 0.7, i.world.z * 0.7, 41u));
            let moss = vec3<f32>(0.055, 0.15, 0.04) * (0.8 + detail * 0.5); let leaves = vec3<f32>(0.20, 0.11, 0.045) * (0.7 + t_noise(i.world.x * 4.0, i.world.z * 4.0, 43u) * 0.6);
            let dapple = 0.62 + 0.55 * smoothstep(0.5, 0.7, t_noise(i.world.x * 0.45 + 3.0, i.world.z * 0.45, 47u));
            grass = mix(grass, mix(moss, leaves, litter * 0.8) * dapple, ff * 0.85);
            dirt = mix(dirt, leaves * 0.8 * dapple, ff * 0.7);
        }
        base = grass * w.x + dirt * w.y + rock * w.z + snow * w.w;
        roughness = dot(w, vec4<f32>(0.92, 0.85, 0.7, 0.45)); metallic = 0.0;
        if (scanned_ground) { let s = ground_scan(i.world, n, w_lin, i32(g.look.y) - 1); base = s.base; roughness = s.rough; n = s.n; scan_ao = s.ao; }
        if (g.ground2.w > 0.5) { // the game's own ground: two tones in soft patches, over everything flat; steep slopes keep rock
            let pn = t_noise(i.world.x * 0.35, i.world.z * 0.35, 53u) * 0.6 + t_noise(i.world.x * 1.7, i.world.z * 1.7, 59u) * 0.4;
            let own = mix(g.ground.rgb, g.ground2.rgb, smoothstep(0.35, 0.65, pn)) * (0.88 + 0.24 * t_noise(i.world.x * 2.3, i.world.z * 2.3, 61u) * t_noise(i.world.x * 0.9, i.world.z * 0.9, 67u));
            let flat = smoothstep(0.55, 0.8, n.y);
            // The scan only adds its grain: divide by the picture's own average so the ground keeps the brightness the game asked for.
            let avg = max(dot(textureSampleLevel(albedo_map, material_sampler, px, dl, 12.0).rgb, vec3<f32>(0.3333)), 0.01);
            let lum = dot(ta, vec3<f32>(0.3333)) / avg; let lum2 = dot(da, vec3<f32>(0.3333)) / avg;
            let scanned = own * clamp(mix(lum, lum * lum2, 0.5), 0.35, 1.9);
            base = mix(base, scanned, flat); roughness = mix(roughness, clamp(g.ground.w * (0.55 + to.g * 0.7), 0.2, 1.0), flat);
        } orm = vec3<f32>(mix(1.0, to.r, w.z), 1.0, 0.0);
        if (custom_ground) { n = normalize(mix(n, normalize(detail_n + (fine_n - n) * 0.85), smoothstep(0.55, 0.8, n.y))); }
        if (!scanned_ground) { n = normalize(mix(n, detail_n, select(w.z, 0.0, custom_ground))); } else { orm.r = scan_ao; } // rock grain and cracks on steep faces and boulders
    }
    var foam = 0.0;
    if (water) {
        n = water_normal(i.world.xz, g.sky.w); if (!front) { n = -n; }
        let absorb = 1.0 - exp(-i.uv.x * 0.9); // uv.x = depth above the lake bed
        base = mix(WATER_SHALLOW, WATER_DEEP, absorb); // deep emerald -> midnight navy (Beer-Lambert)
        roughness = 0.045; metallic = 0.0; orm = vec3<f32>(1.0, 1.0, 0.0);
        if (SEA) {
            let far = distance(i.world, g.eye.xyz); let sn = sea_normal(i.world.xz, g.sky.w, far); n = sn.xyz; if (!front) { n = -n; } roughness = clamp(0.05 + sn.w * 0.9, 0.05, 0.42);
            let depth = i.uv.x; let crest = i.world.y - WATER_LEVEL; let t = g.sky.w; let p = i.world.xz;
            let clear = exp(-max(depth, 0.0) * 0.42); base = mix(vec3<f32>(0.0025, 0.022, 0.040), vec3<f32>(0.05, 0.30, 0.30), clear);
            // Thin, sunlit crests let light through: the green glow near the top of a wave.
            let through = pow(max(dot(normalize(i.world - g.eye.xyz), -normalize(g.sun_dir.xyz)) * 0.5 + 0.5, 0.0), 3.0); base += vec3<f32>(0.01, 0.13, 0.11) * smoothstep(0.1, 1.5, crest) * (0.35 + 0.9 * through);
            // Foam: breaking crests, surf along the beach, and the wake of every ship.
            let fine = t_noise(p.x * 2.3 + t * 0.35, p.y * 2.3, 51u) * 0.55 + t_noise(p.x * 6.1, p.y * 6.1 - t * 0.5, 53u) * 0.45; let patchy = t_noise(p.x * 0.11, p.y * 0.11 + t * 0.03, 57u);
            var white = smoothstep(0.75, 1.55, crest + (patchy - 0.5) * 0.9) * smoothstep(0.42, 0.72, fine + patchy * 0.25);
            let surf = depth + 0.35 * sin(t * 0.8 + t_noise(p.x * 0.15, p.y * 0.15, 59u) * 9.0); let close = 1.0 - smoothstep(160.0, 420.0, far); white = max(white, (1.0 - smoothstep(0.05, 1.25, surf)) * smoothstep(0.25, 0.65, fine) * close); white = max(white, (1.0 - smoothstep(0.0, 0.30, surf)) * close);
            for (var k = 0; k < i32(g.look.z); k++) { let f = g.paved[k]; let d = distance(p, f.xy) / max(f.z, 0.1); if (d < 1.0) { white = max(white, (1.0 - d * d) * f.w * smoothstep(0.30 + 0.3 * d, 0.75, fine + f.w * 0.25)); } }
            white = clamp(white, 0.0, 1.0) * (1.0 - smoothstep(500.0, 1400.0, far)); base = mix(base, vec3<f32>(0.82, 0.86, 0.88), white); roughness = mix(roughness, 0.85, white); foam = white;
        }
    }
    if (grass_blade) {
        let tip = i.uv.y; let dry = t_noise(i.world.x * 0.6, i.world.z * 0.6, 157u); let root = vec3<f32>(0.060, 0.075, 0.028); let top = mix(mix(vec3<f32>(0.20, 0.27, 0.075), vec3<f32>(0.34, 0.31, 0.14), dry * dry), vec3<f32>(0.10, 0.18, 0.05), g.look.x * 0.75) * (0.8 + i.uv.x * 1.0);
        base = mix(root, top, smoothstep(0.0, 1.0, tip)); roughness = 0.55; metallic = 0.0; orm = vec3<f32>(mix(0.35, 1.0, tip), 1.0, 0.0);
        if (!front) { n = -n; }
    }
    var leaf = false; var glass = 0.0;
    if (mode >= 200) { // scanned prop: its own photographed colour, relief, roughness and occlusion
        let code = i32(round(abs(i.tangent.w))); let at = mode - 200 + (code & 15) - 1; leaf = code >= 16; let t = textureSample(prop_map, material_sampler, i.uv, at); let s = textureSample(prop_surface, material_sampler, i.uv, at);
        if (leaf && cut_away(t.a, 0.42, i.clip.xy)) { discard; }
        base = t.rgb * pow(max(i.color.rgb, vec3<f32>(0.0)), vec3<f32>(2.2)); roughness = clamp(s.b, 0.08, 1.0); metallic = select(t.a, 0.0, leaf); if (NIGHT > 0.0) { glass = smoothstep(0.42, 0.17, textureSampleBias(prop_surface, material_sampler, i.uv, at, 1.5).b) * smoothstep(0.34, 0.22, dot(t.rgb, vec3<f32>(0.333))); } orm = vec3<f32>(s.a, 1.0, 0.0);
        var gn = normalize(i.normal); if (leaf && !front) { gn = -gn; }
        let tg = i.tangent.xyz - gn * dot(gn, i.tangent.xyz); let tl = length(tg); n = gn;
        if (tl > 1e-5) { let m = vec3<f32>(s.rg * 2.0 - 1.0, 0.0); let tz = sqrt(max(1.0 - dot(m.xy, m.xy), 0.05)); let tx = tg / tl; let ty = cross(gn, tx) * select(-1.0, 1.0, i.tangent.w >= 0.0); n = normalize(tx * m.x + ty * m.y + gn * tz); }
        if (leaf) { n = normalize(mix(n, vec3<f32>(0.0, 1.0, 0.0), 0.25)); } // a crown is lit as a volume, not as a pile of cards
    }
    // Degenerate/missing tangents (zero length, NaN) would produce NaN normals -> speckle; fall back to the geometric normal.
    let t_raw = i.tangent.xyz - n * dot(n, i.tangent.xyz); let t_len = length(t_raw);
    var normal_sample = normalize(textureSample(normal_map, material_sampler, uv, layer).xyz * 2.0 - vec3<f32>(1.0));
    if (terrain && !scanned_ground) { // any ground: fine grit from multi-scale noise instead of the tiled floor texture, whose stripes read as ripples
        let q = i.world.xz; let e = 0.02;
        let gx = grit(q + vec2<f32>(e, 0.0)) - grit(q - vec2<f32>(e, 0.0)); let gz = grit(q + vec2<f32>(0.0, e)) - grit(q - vec2<f32>(0.0, e));
        normal_sample = normalize(vec3<f32>(-gx * 0.28, -gz * 0.28, 1.0));
    }
    if (!water && !grass_blade && !humanoid && !world_tri && mode < 200 && t_len > 0.0001 && t_len == t_len) {
        let tangent = t_raw / t_len; let bitangent = cross(n, tangent) * select(-1.0, 1.0, i.tangent.w >= 0.0);
        let mapped = mat3x3<f32>(tangent, bitangent, n) * normal_sample;
        // A mapped normal that turns away from the surface (bad mesh tangents) would make Fresnel go white; keep the geometric one.
        if (dot(mapped, mapped) > 0.0001 && dot(normalize(mapped), n) > 0.3) { n = normalize(mapped); }
    }
    let under = indoors(i.world);
    if (WET > 0.0 && !water && !hair && !cornea && !skin && under < 0.5) {
        // Rain: whatever faces the sky is soaked. Water fills the pores, so rough surfaces go darker and shinier; flat ground collects puddles.
        let up = normalize(i.normal).y * select(-1.0, 1.0, front); let soak = WET * (0.25 + 0.75 * smoothstep(-0.3, 0.6, up)); let porous = (1.0 - metallic) * smoothstep(0.25, 0.7, roughness);
        base *= mix(1.0, 0.55, soak * porous); roughness = mix(roughness, min(roughness, 0.44), soak * select(0.85, 0.40, humanoid || leaf || grass_blade));
        if (up > 0.93 && !humanoid && !leaf && !grass_blade && mode != 103) { let pud = puddle(i.world.xz); let s = drop_rings(i.world.xz, g.sky.w) * 0.22 * smoothstep(22.0, 6.0, distance(i.world, g.eye.xyz)); base *= 1.0 - 0.45 * pud; roughness = mix(roughness, 0.07, pud); metallic *= 1.0 - pud; orm.r = mix(orm.r, 1.0, pud); n = normalize(mix(n, vec3<f32>(s.x, 1.0, s.y), pud)); }
    }
    let coat = f32(o_coat(i.surface)) / 255.0; let foliage = (i.surface & 256u) != 0u || leaf;
    let l = normalize(-g.sun_dir.xyz); let v = normalize(g.eye.xyz - i.world);
    let ndl = max(dot(n, l), 0.0); let ndv = max(dot(n, v), 0.001);
    let dielectric=select(0.04,pow((1.376-1.0)/(1.376+1.0),2.0),cornea);
    let f0 = mix(vec3<f32>(dielectric), base, metallic);
    let sun_vis = visibility(i.world + normalize(i.normal) * 0.04, ndl, normalize(i.normal));
    var direct = shade(n, v, l, base, roughness, metallic, f0, coat);
    if (skin) { direct = skin_light(n,v,l,base,roughness,curvature); }
    if (hair) { direct = base * sqrt(max(1.0-pow(dot(normalize(strand),l),2.0),0.0)) * 0.30 / 3.14159265; }
    var c = direct * g.sun_color.rgb * sun_vis;
    var diffuse_irradiance=vec3<f32>(0.0);
    let thickness=select(skin_thickness(i.obj,region),4.0,pic>0);
    if(skin) {
        diffuse_irradiance=vec3<f32>(0.972)*ndl/3.14159265*g.sun_color.rgb*sun_vis;
        // Beer-Lambert cartilage transmission. No generic wrap term is added to the diffusion profile.
        let transmitted=exp(-vec3<f32>(0.45,1.4,2.0)*thickness)*max(dot(-n,l),0.0)*0.15*g.sun_color.rgb;
        c+=base*transmitted;diffuse_irradiance+=transmitted;
    }
    if (leaf) { c += base * select(vec3<f32>(1.0, 0.93, 0.80), vec3<f32>(1.15, 1.25, 0.55), base.g > base.r) * max(dot(-n, l), 0.0) * 0.42 * g.sun_color.rgb * sun_vis / 3.14159265; } // light through the blade
    // Leaves transmit sunlight when backlit and catch a rim along their silhouettes.
    if (hair) {
        c += hair_spec(n, strand, l, v, base, g.ambient.w) * g.sun_color.rgb * sun_vis * orm.r;
    }
    // Optical highlights use the actual specular BRDF, not artificial painted/boosted catchlights.
    if (foliage) { c += base * g.sun_color.rgb * foliage_rim(dot(-v, l), ndv) * mix(0.35, 1.0, sun_vis); }
    for (var li = 0u; li < u32(g.light_count.x); li++) {
        let lt = g.lights[li]; let d = lt.pos_radius.xyz - i.world; let dist = length(d); let ll = d / max(dist, 0.0001);
        var reach = lt.color_intensity.w * light_falloff(dist, lt.pos_radius.w) * spot_factor(dot(-ll, lt.dir_cone.xyz), lt.dir_cone.w);
        if (reach > 0.0 && lt.dir_cone.w < -1.5 && lt.dir_cone.x > 0.5) { reach *= lamp_shadow(lt.dir_cone.xy, lt.pos_radius.xyz, lt.pos_radius.w, i.world, normalize(i.normal) * select(-1.0, 1.0, front)); }
        if (reach > 0.0) {
            var local = shade(n, v, ll, base, roughness, metallic, f0, coat);
            if (skin) { local = skin_light(n,v,ll,base,roughness,curvature); }
            if (hair) { local = base * sqrt(max(1.0-pow(dot(normalize(strand),ll),2.0),0.0)) * 0.30 / 3.14159265; }
            c += local * lt.color_intensity.rgb * reach;
            if(skin){diffuse_irradiance+=vec3<f32>(0.972)*max(dot(n,ll),0.0)/3.14159265*lt.color_intensity.rgb*reach;}
            if (hair) { c += hair_spec(n, strand, ll, v, base, g.ambient.w) * lt.color_intensity.rgb * reach; }
            // Local lights retain sharp specular highlights after diffuse skin transport.
        }
    }
    var env_f = select(fresnel(ndv, f0), vec3<f32>(water_reflect(ndv)), water);
    if (SEA && water) { env_f = vec3<f32>(mix(0.02, 0.95, pow(1.0 - ndv, 5.0)) * (1.0 - 0.45 * smoothstep(0.1, 0.4, roughness)) * (1.0 - foam)); }
    let portrait = g.light_count.y > 0.5;
    let rdir = reflect(-v, n);
    var reflected = textureSampleLevel(sky_map, sky_sampler, rdir, roughness * 5.0).rgb;
    // Hemisphere ambient: a wall or a cheek sees half sky and half ground. The ground half is the light that really lands there (sun + sky) times the ground's own colour.
    let sky_raw = textureSampleLevel(sky_map, sky_sampler, vec3<f32>(0.0, 1.0, 0.0), 5.0).rgb; let sky_up = mix(sky_raw, vec3<f32>(dot(sky_raw, vec3<f32>(0.2126, 0.7152, 0.0722))), 0.38);
    let soil = select(vec3<f32>(0.17, 0.16, 0.10), g.ground.rgb, g.ground2.w > 0.5);
    let bounce = soil * (sky_up + g.sun_color.rgb * max(-normalize(g.sun_dir.xyz).y, 0.0) * 0.6 / max(0.95 * g.ambient.x, 0.05) / 3.14159265);
    let sky_here = textureSampleLevel(sky_map, sky_sampler, n, 5.0).rgb; // cameras balance shade part of the way back to neutral
    var irradiance = mix(bounce, mix(sky_here, vec3<f32>(dot(sky_here, vec3<f32>(0.2126, 0.7152, 0.0722))), 0.38), 0.5 + 0.5 * n.y);
    { let gix = gi_irradiance(i.world, n); irradiance = mix(irradiance, max(gix.rgb, irradiance * 0.6), gix.w * select(1.0, 0.0, water)); } // probes may only add occlusion down to 60% of sky/ground ambient: shaded faces never go black
    if (portrait) {
        // Forest set: green bounce from the foliage below, soft sunlit canopy above (mirrors the tonemap backdrop palette).
        irradiance = mix(vec3<f32>(0.20, 0.24, 0.12), vec3<f32>(0.46, 0.56, 0.44), smoothstep(-0.4, 0.9, n.y));
        reflected = mix(vec3<f32>(0.10, 0.16, 0.08), vec3<f32>(0.55, 0.62, 0.45), smoothstep(-0.2, 0.8, rdir.y));
        // Back-lit rim: the sun wraps the silhouette of hair, skin and cloth toward the camera.
        if (humanoid) { c += sqrt(max(base, vec3<f32>(0.0))) * pow(1.0 - ndv, 3.0) * max(dot(-v, l) + 0.25, 0.0) * 0.45 * g.sun_color.rgb * mix(0.4, 1.0, sun_vis); }
    }
    let shut = mix(1.0, mix(0.20, 0.80, NIGHT), under); // a room gets the daylight its windows let in, not the whole sky; at night eyes used to the dark still find the walls
    if (NIGHT > 0.0 && !portrait) { irradiance = max(irradiance, vec3<f32>(0.80, 0.92, 1.10) * NIGHT * mix(0.2, 1.0, under)); } // light that has bounced around for a while: no surface is ever pure black
    let amb = select(0.95, select(0.25, 0.9, SEA), water) * g.ambient.x * shut; // water body is lit by depth, not by milky sky ambient
    let env_spec = select(1.0, 0.08, hair); // hair specular comes from its own fibre lobes, not a grey sky mirror
    c += ((vec3<f32>(1.0) - env_f) * (1.0 - metallic) * base * irradiance * amb + reflected * env_f * mix(1.0, 0.03, roughness * roughness) * g.ambient.x * env_spec * shut) * orm.r;
    if(skin){diffuse_irradiance+=(vec3<f32>(1.0)-env_f)*irradiance*amb*orm.r;}
    // Character fill: films and games keep a soft light near the camera so a person is never a silhouette by accident. Scales with daylight; none at night.
    if (humanoid && !portrait) { let fill = sky_up * g.ambient.x * mix(1.0, 0.35, under) * 0.55 * (0.35 + 0.65 * ndv) * orm.r; c += base * fill * (1.0 - metallic); if (skin) { diffuse_irradiance += fill; } }
    // The coat mirrors the sky sharply regardless of the paint's roughness underneath.
    c += textureSampleLevel(sky_map, sky_sampler, reflect(-v, n), 0.0).rgb * clearcoat_fresnel(ndv, coat) * orm.r * g.ambient.x * shut;
    // After dark somebody is home behind some of the windows: glass on scanned buildings glows, one pane group in three, each in its own warmth.
    if (NIGHT > 0.0 && mode >= 200 && !leaf && glass > 0.02 && abs(i.normal.y) < 0.4) { let side = select(i.world.x, i.world.z, abs(normalize(i.normal).x) > 0.7); let cx = i32(floor(side / 2.4)); let cy = i32(floor(i.world.y / 2.9)); let face = i32(round(normalize(i.normal).x * 3.0 + normalize(i.normal).z * 7.0)); let pick = t_hash(cx + face * 31, cy, 331u);
        if (pick < 0.36) { let warm = mix(vec3<f32>(1.0, 0.58, 0.24), vec3<f32>(1.0, 0.80, 0.55), t_hash(cx, cy + face, 337u)); let fx = fract(side / 2.4); let fy = fract(i.world.y / 2.9); let curtain = 0.45 + 0.55 * smoothstep(0.15, 0.4, abs(fx - 0.5)) * (0.7 + 0.3 * sin(side * 23.0)); c += warm * warm * (0.16 + 0.55 * t_hash(cx, cy, 339u)) * curtain * mix(0.5, 1.15, fy) * NIGHT * glass; } }
    if (mode == 103) { c = pow(max(i.color.rgb, vec3<f32>(0.0)), vec3<f32>(2.2)); } // emissive: the colour is the light itself (HDR, so bloom picks it up)
    let fog = clamp(1.0 - exp(-max(distance(i.world, g.eye.xyz) - 20.0, 0.0) * 0.0055 * g.eye.w), 0.0, 1.0) * select(1.0, 0.6, water);
    c = mix(c, pow(g.sky.rgb, vec3<f32>(2.2)), fog);
    var out:SurfaceOutput;
    out.color=vec4<f32>(max(c,vec3<f32>(0.0)),max(i.color.a,0.01));
    out.irradiance=vec4<f32>(diffuse_irradiance,select(0.0,1.0,skin));
    // Negative alpha identifies real iris/sclera/pupil hits; skin has positive thickness; other surfaces are zero.
    let optical=humanoid && region>=4 && region<=6;
    out.pigment=vec4<f32>(base,select(select(0.0,-1.0,optical),thickness,skin));
    return out;
}
@fragment fn fs(i:VOut,@builtin(front_facing) front:bool)->SurfaceOutput{return surface(i,front);}
@group(2) @binding(0) var optical_scene:texture_2d<f32>;
@group(2) @binding(1) var optical_depth:texture_depth_2d;
@group(2) @binding(2) var optical_material:texture_2d<f32>;
fn optical_sample(uv:vec2<f32>)->vec3<f32> {
    let size=vec2<i32>(textureDimensions(optical_scene));let q=uv*vec2<f32>(size)-0.5;
    let a=vec2<i32>(floor(q));let f=fract(q);
    let p00=clamp(a,vec2<i32>(0),size-1);let p10=clamp(a+vec2<i32>(1,0),vec2<i32>(0),size-1);
    let p01=clamp(a+vec2<i32>(0,1),vec2<i32>(0),size-1);let p11=clamp(a+vec2<i32>(1,1),vec2<i32>(0),size-1);
    return mix(mix(textureLoad(optical_scene,p00,0).rgb,textureLoad(optical_scene,p10,0).rgb,f.x),
        mix(textureLoad(optical_scene,p01,0).rgb,textureLoad(optical_scene,p11,0).rgb,f.x),f.y);
}
fn refracted_eye(i:VOut,n:vec3<f32>,v:vec3<f32>)->vec3<f32> {
    let size=vec2<i32>(textureDimensions(optical_scene));let fallback=i.clip.xy/vec2<f32>(size);
    if(g.light_count.w<0.5){return optical_sample(fallback);}
    let ray=refract(-v,n,1.0/1.376);
    if(dot(ray,ray)<0.001){return optical_sample(fallback);}
    // March the refracted world ray against real opaque eye depth, never a painted iris offset.
    // Screen-space visibility cannot recover hidden/offscreen surfaces; those explicitly use the unbent sample.
    var before=0.0;
    for(var k=1;k<=40;k++){
        let travel=0.00025+pow(f32(k)/40.0,1.5)*0.025;
        let at=i.world+ray*travel;let clip=g.view_proj*vec4<f32>(at,1.0);
        if(clip.w<=0.0){break;}
        let ndc=clip.xyz/clip.w;let uv=ndc.xy*vec2<f32>(0.5,-0.5)+0.5;
        if(any(uv<vec2<f32>(0.0)) || any(uv>vec2<f32>(1.0))){break;}
        let pixel=clamp(vec2<i32>(uv*vec2<f32>(size)),vec2<i32>(0),size-1);
        let gap=ndc.z-textureLoad(optical_depth,pixel,0);
        if(gap>=0.0 && before<0.0){
            if(textureLoad(optical_material,pixel,0).a<0.0){return optical_sample(uv);}
            break;
        }
        before=gap;
    }
    return optical_sample(fallback);
}
@fragment fn fs_glass(i:VOut,@builtin(front_facing) front:bool)->@location(0) vec4<f32>{
    let out=surface(i,front);
    if((i.surface&HUMANOID_FLAG)!=0u && i.region==7){
        let n=normalize(i.normal);let v=normalize(g.eye.xyz-i.world);
        let f0=pow((1.376-1.0)/(1.376+1.0),2.0);let f=f0+(1.0-f0)*pow(1.0-max(dot(n,v),0.0),5.0);
        return vec4<f32>(refracted_eye(i,n,v)*(1.0-f)+out.color.rgb,1.0);
    }
    return out.color;
}
