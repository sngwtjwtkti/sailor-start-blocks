struct Globals { view_proj: mat4x4<f32>, sun_dir: vec4<f32>, sun_color: vec4<f32>, ambient: vec4<f32>, sky: vec4<f32>, eye: vec4<f32> };
@group(0) @binding(0) var<uniform> g: Globals;

struct VIn {
    @location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>,
    @location(2) m0: vec4<f32>, @location(3) m1: vec4<f32>, @location(4) m2: vec4<f32>, @location(5) m3: vec4<f32>,
    @location(6) n0: vec4<f32>, @location(7) n1: vec4<f32>, @location(8) n2: vec4<f32>,
    @location(9) color: vec4<f32>,
};
struct VOut { @builtin(position) clip: vec4<f32>, @location(0) normal: vec3<f32>, @location(1) color: vec4<f32>, @location(2) world: vec3<f32> };

@vertex fn vs(i: VIn) -> VOut {
    let model = mat4x4<f32>(i.m0, i.m1, i.m2, i.m3);
    let nm = mat3x3<f32>(i.n0.xyz, i.n1.xyz, i.n2.xyz);
    let w = model * vec4<f32>(i.pos, 1.0);
    var o: VOut;
    o.clip = g.view_proj * w; o.world = w.xyz; o.normal = nm * i.normal; o.color = i.color;
    return o;
}

@fragment fn fs(i: VOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var n = normalize(i.normal);
    if (!front) { n = -n; }
    let l = normalize(-g.sun_dir.xyz);
    let ndl = max(dot(n, l), 0.0);
    let hemi = mix(g.ambient.rgb * 0.55, g.ambient.rgb, n.y * 0.5 + 0.5);
    let base = pow(i.color.rgb, vec3<f32>(2.2));
    var c = base * (hemi + g.sun_color.rgb * ndl);
    let fog = 1.0 - exp(-distance(i.world, g.eye.xyz) * 0.012);
    c = mix(c, pow(g.sky.rgb, vec3<f32>(2.2)), clamp(fog, 0.0, 1.0));
    return vec4<f32>(c, i.color.a);
}
