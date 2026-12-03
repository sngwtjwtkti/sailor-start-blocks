// Sailor hero-character renderer: studio key/fill/rim with soft PCF shadows, pre-integrated skin with dual-lobe specular,
// Charlie-sheen cloth, texture-derived micro normals, baked AO, jittered accumulation and an ACES filmic tonemap.
struct U {
    vp: mat4x4<f32>, eye: vec4<f32>,
    lvp: array<mat4x4<f32>, 3>, ldir: array<vec4<f32>, 3>, lcol: array<vec4<f32>, 3>,
    p: vec4<f32>,   // jitter x, jitter y (clip units), unused, floor y
    r: vec4<f32>,   // width, height, exposure, sample index
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var sh: texture_depth_2d_array;
@group(0) @binding(4) var shs: sampler_comparison;

struct VI { @location(0) pos: vec3<f32>, @location(1) n: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) skin: f32, @location(4) ao: f32 };
struct VO { @builtin(position) cp: vec4<f32>, @location(0) wp: vec3<f32>, @location(1) n: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) skin: f32, @location(4) ao: f32 };

const PI: f32 = 3.14159265;

@vertex fn vs(v: VI) -> VO {
    var o: VO;
    let c = u.vp * vec4<f32>(v.pos, 1.0);
    o.cp = vec4<f32>(c.xy + u.p.xy * c.w, c.zw);
    o.wp = v.pos; o.n = v.n; o.uv = v.uv; o.skin = v.skin; o.ao = v.ao;
    return o;
}

fn background(px: vec2<f32>) -> vec3<f32> {
    let q = px / u.r.xy;
    let d = length((q - vec2<f32>(0.5, 0.38)) * vec2<f32>(u.r.x / u.r.y, 1.0));
    return mix(vec3<f32>(0.115, 0.12, 0.13), vec3<f32>(0.012, 0.013, 0.016), smoothstep(0.0, 0.85, d));
}

@vertex fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 1.0, 1.0);
}
@fragment fn fs_bg(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> { return vec4<f32>(background(p.xy), 1.0); }

fn shadow(i: u32, wp: vec3<f32>, n: vec3<f32>) -> f32 {
    let p = u.lvp[i] * vec4<f32>(wp + n * 0.004, 1.0);
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) { return 1.0; }
    var pd = array<vec2<f32>, 16>(
        vec2<f32>(-0.942, -0.399), vec2<f32>(0.946, -0.769), vec2<f32>(-0.094, -0.929), vec2<f32>(0.345, 0.294),
        vec2<f32>(-0.916, 0.458), vec2<f32>(-0.815, -0.879), vec2<f32>(-0.383, 0.277), vec2<f32>(0.975, 0.756),
        vec2<f32>(0.443, -0.975), vec2<f32>(0.537, -0.474), vec2<f32>(-0.265, -0.419), vec2<f32>(0.792, 0.191),
        vec2<f32>(-0.242, 0.997), vec2<f32>(-0.814, 0.914), vec2<f32>(0.200, 0.786), vec2<f32>(0.144, -0.141));
    let texel = 1.0 / 2048.0;
    let ang = fract(sin(dot(wp.xy * 97.0 + wp.z, vec2<f32>(12.9898, 78.233))) * 43758.5453) * 6.2831;
    let rot = mat2x2<f32>(cos(ang), sin(ang), -sin(ang), cos(ang));
    var s = 0.0;
    for (var k = 0; k < 16; k++) {
        s += textureSampleCompareLevel(sh, shs, uv + rot * pd[k] * texel * 3.0, i, p.z);
    }
    return s / 16.0;
}

fn lum(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }
fn d_ggx(nh: f32, a: f32) -> f32 { let a2 = a * a; let d = nh * nh * (a2 - 1.0) + 1.0; return a2 / (PI * d * d); }
fn v_smith(nl: f32, nv: f32, a: f32) -> f32 {
    let k = a * 0.5; return 0.25 / ((nl * (1.0 - k) + k) * (nv * (1.0 - k) + k));
}
fn f_schlick(f0: f32, vh: f32) -> f32 { return f0 + (1.0 - f0) * pow(1.0 - vh, 5.0); }
fn spec_lobe(nh: f32, nl: f32, nv: f32, vh: f32, rough: f32, f0: f32) -> f32 {
    let a = rough * rough; return d_ggx(nh, a) * v_smith(nl, nv, a) * f_schlick(f0, vh);
}
fn d_charlie(nh: f32, rough: f32) -> f32 {
    let inv = 1.0 / rough; let s2 = max(1.0 - nh * nh, 1e-4); return (2.0 + inv) * pow(s2, inv * 0.5) / (2.0 * PI);
}
fn skin_mask(c: vec3<f32>) -> f32 {
    let s = pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
    let chroma = (s.r - s.b) / max(s.r, 1e-3);
    let ok = s.r > 0.28 && s.r >= s.g && s.g >= s.b * 0.92 && (s.r - s.g) > 0.035;
    return select(0.0, smoothstep(0.08, 0.16, chroma) * (1.0 - smoothstep(0.48, 0.58, chroma)), ok);
}

@fragment fn fs(in: VO, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let floor = in.skin < -0.5;
    var n = normalize(in.n); if (!front) { n = -n; }
    let v = normalize(u.eye.xyz - in.wp);
    var albedo = vec3<f32>(0.085, 0.082, 0.08);
    var skin = 0.0;
    if (!floor) {
        let base = textureSample(tex, samp, in.uv).rgb;
        albedo = base;
        skin = clamp(in.skin, 0.0, 1.0) * skin_mask(base);
        // Micro-normal from the texture's luminance relief (cloth weave, seams, pores), in a derivative-built tangent frame.
        let dims = vec2<f32>(textureDimensions(tex));
        let e = 1.0 / dims;
        let h0 = lum(base);
        let hx = lum(textureSample(tex, samp, in.uv + vec2<f32>(e.x * 1.5, 0.0)).rgb);
        let hy = lum(textureSample(tex, samp, in.uv + vec2<f32>(0.0, e.y * 1.5)).rgb);
        let dp1 = dpdx(in.wp); let dp2 = dpdy(in.wp); let du1 = dpdx(in.uv); let du2 = dpdy(in.uv);
        let p2 = cross(dp2, n); let p1 = cross(n, dp1);
        let t = p2 * du1.x + p1 * du2.x; let b = p2 * du1.y + p1 * du2.y;
        let im = inverseSqrt(max(max(dot(t, t), dot(b, b)), 1e-20));
        let strength = mix(5.0, 0.0, skin);
        let g = vec2<f32>(hx - h0, hy - h0) * strength;
        let tn = normalize(vec3<f32>(-g.x, -g.y, 1.0));
        let bumped = normalize(t * im * tn.x + b * im * tn.y + n * tn.z);
        if (all(bumped == bumped) && length(du1) + length(du2) < 0.05) { n = bumped; }
    }
    let nv = max(dot(n, v), 1e-3);
    var diffuse = vec3<f32>(0.0);
    var specular = vec3<f32>(0.0);
    let wrap = vec3<f32>(0.55, 0.28, 0.18) * skin;
    for (var i = 0u; i < 3u; i++) {
        let l = normalize(u.ldir[i].xyz); let col = u.lcol[i].rgb;
        let ndl = dot(n, l);
        let s = shadow(i, in.wp, normalize(in.n));
        // pre-integrated skin: red light wraps past the terminator and shadow edges bleed warm
        let d = clamp((vec3<f32>(ndl) + wrap) / (vec3<f32>(1.0) + wrap), vec3<f32>(0.0), vec3<f32>(1.0));
        let sc = pow(vec3<f32>(s), mix(vec3<f32>(1.0), vec3<f32>(0.55, 1.05, 1.3), skin));
        diffuse += col * d * sc;
        let nl = max(ndl, 0.0);
        if (nl > 0.0) {
            let h = normalize(l + v); let nh = max(dot(n, h), 0.0); let vh = max(dot(v, h), 0.0);
            let skin_spec = 0.85 * spec_lobe(nh, nl, nv, vh, 0.52, 0.028) + 0.15 * spec_lobe(nh, nl, nv, vh, 0.3, 0.028);
            let cloth_spec = 0.35 * spec_lobe(nh, nl, nv, vh, 0.78, 0.04);
            let sheen = d_charlie(nh, 0.55) / (4.0 * (nl + nv - nl * nv)) * (albedo * 0.45 + vec3<f32>(0.03));
            let sp = mix(vec3<f32>(cloth_spec) + sheen, vec3<f32>(skin_spec), skin);
            specular += col * sp * nl * s;
        }
    }
    let ao = select(clamp(in.ao, 0.0, 1.0), 1.0, floor);
    let sky = vec3<f32>(0.30, 0.34, 0.40); let ground = vec3<f32>(0.16, 0.13, 0.11);
    let amb = mix(ground, sky, n.y * 0.5 + 0.5) * 0.55;
    let skin_ao = pow(vec3<f32>(ao), mix(vec3<f32>(1.0), vec3<f32>(0.6, 0.9, 1.0), skin));
    let r = reflect(-v, n);
    let env = mix(ground, sky, r.y * 0.5 + 0.5) * 0.6;
    let f_env = mix(0.04, 0.028, skin) + (1.0 - mix(0.04, 0.028, skin)) * pow(1.0 - nv, 5.0) * mix(0.25, 0.6, skin);
    var color = albedo * (diffuse + amb * skin_ao) + specular + env * f_env * ao * ao;
    if (floor) {
        let fade = smoothstep(1.2, 4.0, length(in.wp.xz));
        color = mix(albedo * (diffuse * 0.9 + amb), background(in.cp.xy), fade);
    }
    return vec4<f32>(color, 1.0);
}

@group(0) @binding(0) var<uniform> sm: mat4x4<f32>;
@vertex fn vs_shadow(@location(0) p: vec3<f32>) -> @builtin(position) vec4<f32> { return sm * vec4<f32>(p, 1.0); }
