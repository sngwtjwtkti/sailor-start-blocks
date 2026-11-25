struct Globals {
    view_proj: mat4x4<f32>, light_proj: mat4x4<f32>, sun_dir: vec4<f32>, sun_color: vec4<f32>,
    ambient: vec4<f32>, sky: vec4<f32>, eye: vec4<f32>,
};
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<storage, read> bones: array<mat4x4<f32>>;
@group(1) @binding(0) var albedo_map: texture_2d_array<f32>;
@group(1) @binding(1) var normal_map: texture_2d_array<f32>;
@group(1) @binding(2) var orm_map: texture_2d_array<f32>;
@group(1) @binding(3) var material_sampler: sampler;
@group(1) @binding(4) var sun_depth: texture_depth_2d;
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
};
fn skin(i: VIn) -> mat4x4<f32> {
    let j = i.joints + vec4<u32>(i.skin_info.x);
    return bones[j.x] * i.weights.x + bones[j.y] * i.weights.y + bones[j.z] * i.weights.z + bones[j.w] * i.weights.w;
}
@vertex fn vs(i: VIn) -> VOut {
    let model = mat4x4<f32>(i.m0, i.m1, i.m2, i.m3);
    let nm = mat3x3<f32>(i.n0.xyz, i.n1.xyz, i.n2.xyz);
    let sk = skin(i); var w = model * sk * vec4<f32>(i.pos, 1.0);
    // Water vertices physically swell with the same sim-time waves that drive the fragment normal.
    if (i32(round(i.params.w)) == 101) { w.y += water_height(w.xz, g.sky.w); }
    var o: VOut;
    o.clip = g.view_proj * w; o.world = w.xyz; o.normal = nm * (sk * vec4<f32>(i.normal, 0.0)).xyz;
    o.tangent = vec4<f32>(nm * (sk * vec4<f32>(i.tangent.xyz, 0.0)).xyz, i.tangent.w);
    o.color = i.color; o.uv = i.uv * i.params.z; o.params = i.params; o.light_clip = g.light_proj * w;
    return o;
}
@vertex fn vs_shadow(i: VIn) -> @builtin(position) vec4<f32> {
    return g.light_proj * mat4x4<f32>(i.m0, i.m1, i.m2, i.m3) * skin(i) * vec4<f32>(i.pos, 1.0);
}
fn fresnel(cosine: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - clamp(cosine, 0.0, 1.0), 5.0);
}
fn visibility(light_clip: vec4<f32>, ndl: f32) -> f32 {
    let p = light_clip.xyz / light_clip.w; let uv = p.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
    if (p.z <= 0.0 || p.z >= 1.0 || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) { return 1.0; }
    let bias = max(0.005 * (1.0 - ndl), 0.001) * 0.25; var result = 0.0;
    for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
        result += textureSampleCompareLevel(sun_depth, shadow_sampler, uv + vec2<f32>(f32(x), f32(y)) / 2048.0, p.z - bias);
    } }
    return result / 9.0;
}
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
    let snow = smoothstep(5.5, 7.5, h) * (1.0 - rock);
    let shore = 1.0 - smoothstep(WATER_LEVEL + 0.1, WATER_LEVEL + 0.7, h);
    let dirt = max(smoothstep(0.58, 0.72, m), shore) * (1.0 - rock) * (1.0 - snow);
    let w = vec4<f32>(max(1.0 - rock - snow - dirt, 0.0), dirt, rock, snow);
    return w / (w.x + w.y + w.z + w.w);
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
// Water sky reflection: near-zero looking down, restrained sheen only at grazing angles (no icy crests).
const WATER_REFL_MIN: f32 = 0.02;
const WATER_REFL_MAX: f32 = 0.35;
fn water_reflect(ndv: f32) -> f32 { return mix(WATER_REFL_MIN, WATER_REFL_MAX, pow(clamp(1.0 - ndv, 0.0, 1.0), 4.0)); }
const WATER_SHALLOW = vec3<f32>(0.018, 0.075, 0.11);
const WATER_DEEP = vec3<f32>(0.002, 0.012, 0.032);
@fragment fn fs(i: VOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let mode = i32(round(i.params.w)); // interpolated floats like 3.9999 must not flip to another layer
    let terrain = mode == 100; let water = mode == 101;
    let layer = select(mode, 0, mode >= 100);
    // Terrain samples its detail maps in world space so the floor, hills and rocks tile seamlessly.
    let uv = select(i.uv, i.world.xz * 0.5, terrain);
    var base = textureSample(albedo_map, material_sampler, uv, layer).rgb * pow(i.color.rgb, vec3<f32>(2.2));
    var orm = textureSample(orm_map, material_sampler, uv, layer).rgb;
    var roughness = clamp(i.params.x * orm.g, 0.07, 1.0); var metallic = clamp(i.params.y * orm.b, 0.0, 1.0);
    var n = normalize(i.normal); if (!front) { n = -n; }
    if (terrain) {
        let w = splat_weights(i.world.y, 1.0 - n.y, moisture(i.world.xz));
        let detail = dot(base, vec3<f32>(0.33)) * 1.6; // layer-0 luminance as micro detail
        let rock_n = t_noise(i.world.x * 1.3, i.world.z * 1.3 + i.world.y, 23u);
        let grass = vec3<f32>(0.11, 0.25, 0.05) * (0.8 + detail * 0.4);
        let dirt = vec3<f32>(0.24, 0.15, 0.08) * (0.75 + t_noise(i.world.x * 2.0, i.world.z * 2.0, 29u) * 0.5);
        let rock = vec3<f32>(0.20, 0.19, 0.18) * (0.6 + rock_n * 0.8);
        let snow = vec3<f32>(0.85, 0.88, 0.93);
        base = grass * w.x + dirt * w.y + rock * w.z + snow * w.w;
        roughness = dot(w, vec4<f32>(0.92, 0.85, 0.7, 0.45)); metallic = 0.0; orm = vec3<f32>(1.0, 1.0, 0.0);
    }
    if (water) {
        n = water_normal(i.world.xz, g.sky.w); if (!front) { n = -n; }
        let absorb = 1.0 - exp(-i.uv.x * 0.9); // uv.x = depth above the lake bed
        base = mix(WATER_SHALLOW, WATER_DEEP, absorb); // deep emerald -> midnight navy (Beer-Lambert)
        roughness = 0.045; metallic = 0.0; orm = vec3<f32>(1.0, 1.0, 0.0);
    }
    // Degenerate/missing tangents (zero length, NaN) would produce NaN normals -> speckle; fall back to the geometric normal.
    let t_raw = i.tangent.xyz - n * dot(n, i.tangent.xyz); let t_len = length(t_raw);
    let normal_sample = normalize(textureSample(normal_map, material_sampler, uv, layer).xyz * 2.0 - vec3<f32>(1.0));
    if (!water && t_len > 0.0001 && t_len == t_len) {
        let tangent = t_raw / t_len; let bitangent = cross(n, tangent) * select(-1.0, 1.0, i.tangent.w >= 0.0);
        let mapped = mat3x3<f32>(tangent, bitangent, n) * normal_sample;
        if (dot(mapped, mapped) > 0.0001) { n = normalize(mapped); }
    }
    let l = normalize(-g.sun_dir.xyz); let v = normalize(g.eye.xyz - i.world); let h = normalize(l + v);
    let ndl = max(dot(n, l), 0.0); let ndv = max(dot(n, v), 0.001); let ndh = max(dot(n, h), 0.0);
    let f0 = mix(vec3<f32>(0.04), base, metallic); let f = fresnel(max(dot(h, v), 0.0), f0);
    let a = roughness * roughness; let a2 = a * a;
    let denominator = ndh * ndh * (a2 - 1.0) + 1.0;
    let distribution = a2 / max(3.14159265 * denominator * denominator, 0.00001);
    // Height-correlated Smith GGX visibility (finite even at grazing angles).
    let gv = ndl * sqrt(ndv * ndv * (1.0 - a2) + a2);
    let gl = ndv * sqrt(ndl * ndl * (1.0 - a2) + a2);
    let specular = distribution * f * 0.5 / max(gv + gl, 0.00001);
    let diffuse = (vec3<f32>(1.0) - f) * (1.0 - metallic) * base / 3.14159265;
    var c = (diffuse + specular) * g.sun_color.rgb * ndl * visibility(g.light_proj * vec4<f32>(i.world + normalize(i.normal) * 0.04, 1.0), ndl);
    let env_f = select(fresnel(ndv, f0), vec3<f32>(water_reflect(ndv)), water);
    let reflected = textureSampleLevel(sky_map, sky_sampler, reflect(-v, n), roughness * 5.0).rgb;
    // Hemisphere ambient: sides and undersides get warm ground bounce instead of blue sky, so bark stays earthy.
    let irradiance = mix(vec3<f32>(0.75, 0.58, 0.38), textureSampleLevel(sky_map, sky_sampler, n, 5.0).rgb, smoothstep(-0.2, 0.9, n.y));
    let amb = select(0.6, 0.25, water); // water body is lit by depth, not by milky sky ambient
    c += ((vec3<f32>(1.0) - env_f) * (1.0 - metallic) * base * irradiance * amb + reflected * env_f * mix(1.0, 0.03, roughness * roughness)) * orm.r;
    let fog = clamp(1.0 - exp(-max(distance(i.world, g.eye.xyz) - 20.0, 0.0) * 0.0055), 0.0, 1.0) * select(1.0, 0.6, water);
    c = mix(c, pow(g.sky.rgb, vec3<f32>(2.2)), fog);
    return vec4<f32>(max(c, vec3<f32>(0.0)), max(i.color.a, 0.01));
}
