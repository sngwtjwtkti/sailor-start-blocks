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
    let sk = skin(i); let w = model * sk * vec4<f32>(i.pos, 1.0);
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
@fragment fn fs(i: VOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let layer = i32(round(i.params.w)); // interpolated floats like 3.9999 must not flip to another layer
    let base = textureSample(albedo_map, material_sampler, i.uv, layer).rgb * pow(i.color.rgb, vec3<f32>(2.2));
    let orm = textureSample(orm_map, material_sampler, i.uv, layer).rgb;
    let roughness = clamp(i.params.x * orm.g, 0.07, 1.0); let metallic = clamp(i.params.y * orm.b, 0.0, 1.0);
    var n = normalize(i.normal); if (!front) { n = -n; }
    // Degenerate/missing tangents (zero length, NaN) would produce NaN normals -> speckle; fall back to the geometric normal.
    let t_raw = i.tangent.xyz - n * dot(n, i.tangent.xyz); let t_len = length(t_raw);
    let normal_sample = normalize(textureSample(normal_map, material_sampler, i.uv, layer).xyz * 2.0 - vec3<f32>(1.0));
    if (t_len > 0.0001 && t_len == t_len) {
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
    let env_f = fresnel(ndv, f0);
    let reflected = textureSampleLevel(sky_map, sky_sampler, reflect(-v, n), roughness * 5.0).rgb;
    let irradiance = textureSampleLevel(sky_map, sky_sampler, n, 5.0).rgb;
    c += ((vec3<f32>(1.0) - env_f) * (1.0 - metallic) * base * irradiance * 0.6 + reflected * env_f * (1.0 - roughness * 0.5)) * orm.r;
    let fog = clamp(1.0 - exp(-distance(i.world, g.eye.xyz) * 0.009), 0.0, 1.0);
    c = mix(c, pow(g.sky.rgb, vec3<f32>(2.2)), fog);
    return vec4<f32>(max(c, vec3<f32>(0.0)), max(i.color.a, 0.01));
}
