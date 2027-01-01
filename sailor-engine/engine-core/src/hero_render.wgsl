diagnostic(off, derivative_uniformity); // materials are picked per draw (flat), so neighbours in a 2x2 block agree; browsers refuse the shader without this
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
@group(0) @binding(5) var skin_alb: texture_2d<f32>;
@group(0) @binding(6) var skin_det: texture_2d<f32>;
@group(0) @binding(7) var eye_tex: texture_2d<f32>;
@group(0) @binding(8) var hair_tex: texture_2d<f32>;
@group(0) @binding(9) var mat_tex: texture_2d<f32>;
@group(0) @binding(10) var body_alb: texture_2d<f32>;
@group(0) @binding(11) var body_det: texture_2d<f32>;
@group(0) @binding(12) var fab_col: texture_2d_array<f32>;
@group(0) @binding(13) var fab_nr: texture_2d_array<f32>;
@group(0) @binding(14) var fsamp: sampler;

struct VI { @location(0) pos: vec3<f32>, @location(1) n: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) skin: f32, @location(4) ao: f32, @location(5) col: vec3<f32>, @location(6) mat: f32 };
struct VO { @builtin(position) cp: vec4<f32>, @location(0) wp: vec3<f32>, @location(1) n: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) skin: f32, @location(4) ao: f32, @location(5) col: vec3<f32>, @location(6) @interpolate(flat) mat: f32 };

const PI: f32 = 3.14159265;

@vertex fn vs(v: VI) -> VO {
    var o: VO;
    let c = u.vp * vec4<f32>(v.pos, 1.0);
    o.cp = vec4<f32>(c.xy + u.p.xy * c.w, c.zw);
    o.wp = v.pos; o.n = v.n; o.uv = v.uv; o.skin = v.skin; o.ao = v.ao; o.col = v.col; o.mat = v.mat;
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
fn fab_hash(p: vec2<f32>) -> f32 { return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453); }
fn fab_noise(p: vec2<f32>) -> f32 { let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(fab_hash(i), fab_hash(i + vec2<f32>(1.0, 0.0)), u.x), mix(fab_hash(i + vec2<f32>(0.0, 1.0)), fab_hash(i + vec2<f32>(1.0, 1.0)), u.x), u.y); }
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

fn hash3(p: vec3<f32>) -> f32 { return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453); }
fn vnoise(p: vec3<f32>) -> f32 {
    let i = floor(p); let f = fract(p); let w = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash3(i), hash3(i + vec3<f32>(1.0, 0.0, 0.0)), w.x), mix(hash3(i + vec3<f32>(0.0, 1.0, 0.0)), hash3(i + vec3<f32>(1.0, 1.0, 0.0)), w.x), w.y);
    let b = mix(mix(hash3(i + vec3<f32>(0.0, 0.0, 1.0)), hash3(i + vec3<f32>(1.0, 0.0, 1.0)), w.x), mix(hash3(i + vec3<f32>(0.0, 1.0, 1.0)), hash3(i + vec3<f32>(1.0, 1.0, 1.0)), w.x), w.y);
    return mix(a, b, w.z);
}
fn pore_normal(n: vec3<f32>, wp: vec3<f32>) -> vec3<f32> {
    let f = 2600.0; let e = 0.25 / f; let q = wp * f;
    let h = vnoise(q) + 0.5 * vnoise(q * 2.7);
    let g = vec3<f32>(vnoise(q + vec3<f32>(e * f, 0.0, 0.0)) - vnoise(q), vnoise(q + vec3<f32>(0.0, e * f, 0.0)) - vnoise(q), vnoise(q + vec3<f32>(0.0, 0.0, e * f)) - vnoise(q)) * 4.0;
    _ = h; return normalize(n - (g - n * dot(g, n)) * 0.12);
}
fn iris(uv: vec2<f32>) -> vec3<f32> {
    let r = uv.x; let a = uv.y;
    let pupil = 0.19; let ir = 0.56;
    if (r < pupil) { return vec3<f32>(0.004, 0.004, 0.005); }
    if (r < ir) {
        let t = (r - pupil) / (ir - pupil);
        let fib = 0.55 + 0.45 * vnoise(vec3<f32>(a * 18.0, t * 3.0, 0.0)) * vnoise(vec3<f32>(a * 41.0, t * 9.0, 2.0));
        var c = mix(vec3<f32>(0.10, 0.055, 0.025), vec3<f32>(0.24, 0.14, 0.06), fib) * mix(1.0, 0.45, smoothstep(0.75, 1.0, t));
        c = mix(c * 0.7, c, smoothstep(0.0, 0.15, t));
        return c;
    }
    let s = smoothstep(ir, ir + 0.04, r);
    let vein = smoothstep(0.85, 1.0, vnoise(vec3<f32>(a * 25.0, r * 12.0, 5.0))) * smoothstep(0.9, 1.5, r);
    let edge = 1.0 - 0.45 * smoothstep(0.8, 1.5, r);
    return mix(vec3<f32>(0.05, 0.03, 0.02), mix(vec3<f32>(0.58, 0.54, 0.51), vec3<f32>(0.6, 0.3, 0.26), vein * 0.5) * edge, s);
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
    let ok = s.r > 0.28 && s.r >= s.g && s.g >= s.b * 0.92 && (s.r - s.g) > 0.035 && s.b / s.r > 0.41;
    return select(0.0, smoothstep(0.08, 0.16, chroma) * (1.0 - smoothstep(0.6, 0.66, chroma)), ok);
}

@fragment fn fs(in: VO, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let floor = in.skin < -0.5;
    var n = normalize(in.n); if (!front) { n = -n; }
    let v = normalize(u.eye.xyz - in.wp);
    var albedo = vec3<f32>(0.085, 0.082, 0.08);
    var skin = 0.0;
    let m = i32(round(in.mat));
    var rough_skin = 0.52; var spec_scale = 1.0;
    let tsample = textureSample(tex, samp, in.uv).rgb;
    let is_body = m == 9;
    let ba_ = textureSample(body_alb, samp, in.uv).rgb; let bd_ = textureSample(body_det, samp, in.uv);
    let bdim = vec2<f32>(textureDimensions(body_det));
    let bhx = textureSample(body_det, samp, in.uv + vec2<f32>(1.0 / bdim.x, 0.0)).r; let bhy = textureSample(body_det, samp, in.uv + vec2<f32>(0.0, 1.0 / bdim.y)).r;
    let sa_ = textureSample(skin_alb, samp, in.uv).rgb; let sd_ = textureSample(skin_det, samp, in.uv);
    let sdim = vec2<f32>(textureDimensions(skin_det));
    let shx = textureSample(skin_det, samp, in.uv + vec2<f32>(1.0 / sdim.x, 0.0)).r; let shy = textureSample(skin_det, samp, in.uv + vec2<f32>(0.0, 1.0 / sdim.y)).r;
    let sk_a = select(sa_, ba_, is_body); let sk_d = select(sd_, bd_, is_body);
    let sk_hx = select(shx, bhx, is_body); let sk_hy = select(shy, bhy, is_body);
    var cavity = 1.0;
    var rough_gen = 0.78; var sheen_amt = 1.0; var leather = 0.0;
    if (m == 8) {
        // hair card: stochastic coverage (resolved by the jittered accumulation), anisotropic two-lobe shading
        let hs = textureSampleLevel(hair_tex, samp, in.uv, 0.0);
        let rnd = fract(sin(dot(in.cp.xy + vec2<f32>(u.r.w * 17.31, u.r.w * 31.7), vec2<f32>(12.9898, 78.233))) * 43758.5453);
        if (rnd > hs.a) { discard; }
        let tg = normalize(in.col); let ha = hs.rgb;
        var c = vec3<f32>(0.0);
        for (var i = 0u; i < 3u; i++) {
            let l = normalize(u.ldir[i].xyz); let s = shadow(i, in.wp, n);
            let tl = dot(tg, l); let diff = sqrt(max(1.0 - tl * tl, 0.0)) * (0.5 + 0.5 * max(dot(n, l), 0.0) + 0.25);
            let h = normalize(l + v);
            let t1 = dot(normalize(tg + n * 0.1), h); let s1 = pow(sqrt(max(1.0 - t1 * t1, 0.0)), 140.0) * 0.06;
            let t2 = dot(normalize(tg - n * 0.15), h); let s2 = pow(sqrt(max(1.0 - t2 * t2, 0.0)), 28.0) * 0.25;
            c += u.lcol[i].rgb * s * (ha * diff * 0.6 + vec3<f32>(s1) + ha * s2);
        }
        let hao = clamp(in.ao, 0.0, 1.0) * (0.35 + 0.65 * in.uv.y / 0.98);
        c += ha * mix(vec3<f32>(0.16, 0.13, 0.11), vec3<f32>(0.30, 0.34, 0.40), 0.6) * 0.5 * hao;
        return vec4<f32>(c, 1.0);
    }
    if (m == 1 || m == 9) {
        let fade_r = fract(sin(dot(in.cp.xy + vec2<f32>(u.r.w * 23.1, u.r.w * 7.7), vec2<f32>(39.346, 11.135))) * 43758.5453);
        if (fade_r > in.col.g) { discard; }
        let scalp = clamp(in.col.r, 0.0, 1.0); albedo = mix(sk_a, vec3<f32>(0.012, 0.008, 0.006), scalp * 0.92); skin = 1.0 - scalp; rough_skin = mix(mix(0.3, 0.75, sk_d.g), 0.9, scalp); spec_scale = 1.0 - 0.85 * scalp; cavity = mix(0.55, 1.15, sk_d.b);
        let dp1 = dpdx(in.wp); let dp2 = dpdy(in.wp); let du1 = dpdx(in.uv); let du2 = dpdy(in.uv);
        let p2 = cross(dp2, n); let p1 = cross(n, dp1);
        let t = p2 * du1.x + p1 * du2.x; let b = p2 * du1.y + p1 * du2.y;
        let im = inverseSqrt(max(max(dot(t, t), dot(b, b)), 1e-20));
        let g = vec2<f32>(sk_hx - sk_d.r, sk_hy - sk_d.r) * 7.0;
        let tn = normalize(vec3<f32>(-g.x, -g.y, 1.0));
        let bumped = normalize(t * im * tn.x + b * im * tn.y + n * tn.z);
        if (all(bumped == bumped)) { n = bumped; }
        albedo *= clamp(cavity, 0.7, 1.0);
    }
    else if (m == 11) {
        // MakeHuman eyeball: planar iris texture on the front, glossy cornea
        albedo = textureSampleLevel(eye_tex, samp, clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    }
    else if (m == 2) {
        let az = in.uv.y; let th = in.uv.x;
        albedo = textureSampleLevel(eye_tex, samp, vec2<f32>(az / 6.28318 + 0.5, th / 3.14159), 0.0).rgb;
        let lid = smoothstep(0.38, 1.0, th) * (0.6 + 0.4 * sin(az));
        albedo *= 1.0 - 0.62 * lid;
    }
    else if (m == 10) {
        // sewn-garment fabric: UVs are the flat pattern panel in metres, so weave scale is physical and never stretches.
        // fabric id in in.skin: <1.5 plain weave (cotton), <2.5 twill (chino/denim), else knit (jersey)
        let p = in.uv; let fid = in.skin;
        if (fid > 9.5) {
            // library fabric: real CC0 PBR maps tiled by physical size. 'tint' maps (alpha 0.5) carry only the weave pattern and take the garment colour; 'print' maps keep their dyes.
            let layer = i32(fid + 0.5) - 10;
            let tile = max(textureSampleLevel(fab_nr, fsamp, vec2<f32>(0.5, 0.5), layer, 10.0).a, 0.02);
            let fuv = p / tile; let fdx = dpdx(fuv); let fdy = dpdy(fuv);
            let fc = textureSampleGrad(fab_col, fsamp, fuv, layer, fdx, fdy);
            let fn_ = textureSampleGrad(fab_nr, fsamp, fuv, layer, fdx, fdy);
            albedo = select(in.col * fc.rgb * 2.0, fc.rgb, fc.a > 0.9);
            rough_gen = clamp(fn_.b, 0.35, 1.0); sheen_amt = mix(0.35, 1.0, fn_.b);
            let nxy = (fn_.rg * 2.0 - vec2<f32>(1.0, 1.0));
            let nzz = sqrt(max(1.0 - dot(nxy, nxy), 0.05));
            let dp1 = dpdx(in.wp); let dp2 = dpdy(in.wp); let du1 = dpdx(p); let du2 = dpdy(p);
            let p2 = cross(dp2, n); let p1 = cross(n, dp1); let tt = p2 * du1.x + p1 * du2.x; let bb = p2 * du1.y + p1 * du2.y;
            let im = inverseSqrt(max(max(dot(tt, tt), dot(bb, bb)), 1e-20));
            let bumped = normalize(tt * im * nxy.x - bb * im * nxy.y + n * nzz);
            if (all(bumped == bumped)) { n = bumped; }
        } else {
        let fw = max(length(fwidth(p)), 1e-6);
        var h = 0.0; var period = 0.0011;
        if (fid < 1.5) { let f = 1.0 / period; h = sin(p.x * f * 6.2832) * sin(p.y * f * 6.2832) * 0.5 + 0.5; }
        else if (fid < 2.5) { period = 0.0024; h = 0.5 + 0.5 * sin((p.x + p.y) / period * 6.2832); }
        else { period = 0.0016; h = abs(sin(p.x / period * 3.1416)) * (0.6 + 0.4 * sin(p.y / period * 6.2832 * 0.8)); }
        let fade = 1.0 - smoothstep(period * 0.12, period * 0.35, fw);
        // slubs (thicker threads) run along warp/weft; dye mottling at centimetre scale; both smooth noise, visible at any distance
        let slub = fab_noise(vec2<f32>(p.x * 900.0, p.y * 25.0)) * 0.6 + fab_noise(vec2<f32>(p.x * 22.0, p.y * 800.0)) * 0.4;
        let mott = fab_noise(p * 40.0) * 0.6 + fab_noise(p * 9.0) * 0.4;
        albedo = in.col * (0.92 + 0.12 * slub) * (0.93 + 0.12 * mott) * mix(1.0, 0.8 + 0.28 * h, fade);
        rough_gen = 0.9; sheen_amt = select(0.6, 1.0, fid > 2.5);
        // weave relief as a bump in a derivative tangent frame
        let dp1 = dpdx(in.wp); let dp2 = dpdy(in.wp); let du1 = dpdx(p); let du2 = dpdy(p);
        let p2 = cross(dp2, n); let p1 = cross(n, dp1); let tt = p2 * du1.x + p1 * du2.x; let bb = p2 * du1.y + p1 * du2.y;
        let im = inverseSqrt(max(max(dot(tt, tt), dot(bb, bb)), 1e-20));
        let g = vec2<f32>(dpdx(h), dpdy(h)) * 0.35 * fade;
        let bumped = normalize(n - (tt * im * g.x + bb * im * g.y));
        if (all(bumped == bumped)) { n = bumped; }
        }
    }
    else if (m == 3) { albedo = vec3<f32>(0.72, 0.68, 0.60); skin = 0.3; }
    else if (m == 4) { albedo = vec3<f32>(0.18, 0.05, 0.05); skin = 0.6; }
    else if (m == 5) { albedo = vec3<f32>(0.02, 0.014, 0.01); spec_scale = 0.3; if (fract(in.uv.y * 95.0 + sin(in.uv.y * 700.0) * 0.2) > select(0.42, 0.05, in.uv.x < 0.0)) { discard; } }
    if (!floor && m == 0) {
        let mm = textureSample(mat_tex, samp, in.uv);
        let cls = mm.b; let bare = select(0.0, 1.0, any(abs(in.col - vec3<f32>(1.0)) > vec3<f32>(0.002)));
        let px_skin = max(select(0.0, 1.0, cls > 0.5 && cls < 0.8), bare * skin_mask(tsample)); leather = select(0.0, 1.0, cls > 0.2 && cls < 0.5) * (1.0 - px_skin);
        albedo = tsample * clamp(in.skin, 0.7, 1.4);
        albedo = mix(albedo, albedo * in.col, px_skin);
        skin = px_skin; rough_gen = mm.g; sheen_amt = mm.a;
        // relief from the material map plus a fine procedural weave on fabric, in a derivative-built tangent frame
        let dims = vec2<f32>(textureDimensions(mat_tex)); let e = 1.0 / dims;
        let hx = textureSample(mat_tex, samp, in.uv + vec2<f32>(e.x, 0.0)).r; let hy = textureSample(mat_tex, samp, in.uv + vec2<f32>(0.0, e.y)).r;
        let dp1 = dpdx(in.wp); let dp2 = dpdy(in.wp); let du1 = dpdx(in.uv); let du2 = dpdy(in.uv);
        let p2 = cross(dp2, n); let p1 = cross(n, dp1);
        let t = p2 * du1.x + p1 * du2.x; let b = p2 * du1.y + p1 * du2.y;
        let im = inverseSqrt(max(max(dot(t, t), dot(b, b)), 1e-20));
        let fabric = (1.0 - px_skin) * (1.0 - leather);
        let strength = mix(mix(4.0, 2.5, leather), 0.6, px_skin);
        var g = vec2<f32>(hx - mm.r, hy - mm.r) * strength;
        let W = 6.28318 * 1800.0; let fw = length(fwidth(in.uv)) * 1800.0;
        let weave_fade = 1.0 - smoothstep(0.25, 0.6, fw);
        g += vec2<f32>(cos(in.uv.x * W) * sin(in.uv.y * W * 0.97), sin(in.uv.x * W) * cos(in.uv.y * W * 0.97)) * 0.12 * fabric * weave_fade;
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
            let skin_spec = 0.85 * spec_lobe(nh, nl, nv, vh, rough_skin, 0.028) + 0.15 * spec_lobe(nh, nl, nv, vh, 0.3, 0.028);
            let cloth_spec = mix(0.35 * spec_lobe(nh, nl, nv, vh, rough_gen, 0.04), 1.1 * spec_lobe(nh, nl, nv, vh, clamp(rough_gen, 0.3, 0.7), 0.045), leather);
            let sheen = d_charlie(nh, 0.55) / (4.0 * (nl + nv - nl * nv)) * (albedo * 0.45 + vec3<f32>(0.03)) * sheen_amt;
            var sp = mix(vec3<f32>(cloth_spec) + sheen, vec3<f32>(skin_spec), skin);
            if (m == 2 || m == 11) { sp = vec3<f32>(spec_lobe(nh, nl, nv, vh, 0.12, 0.03)); } else if (m == 3) { sp = vec3<f32>(spec_lobe(nh, nl, nv, vh, 0.25, 0.04)); }
            sp *= spec_scale * clamp(cavity, 0.4, 1.0);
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

@fragment fn fs_glass(in: VO) -> @location(0) vec4<f32> {
    let n = normalize(in.n); let v = normalize(u.eye.xyz - in.wp); let nv = max(dot(n, v), 1e-3);
    var spec = vec3<f32>(0.0);
    for (var i = 0u; i < 3u; i++) {
        let l = normalize(u.ldir[i].xyz); let nl = max(dot(n, l), 0.0);
        if (nl > 0.0) { let h = normalize(l + v); spec += u.lcol[i].rgb * spec_lobe(max(dot(n, h), 0.0), nl, nv, max(dot(v, h), 0.0), 0.06, 0.025) * nl * shadow(i, in.wp, n); }
    }
    let r = reflect(-v, n);
    let env = mix(vec3<f32>(0.16, 0.13, 0.11), vec3<f32>(0.30, 0.34, 0.40), r.y * 0.5 + 0.5) * 0.9;
    let f = 0.025 + 0.975 * pow(1.0 - nv, 5.0);
    return vec4<f32>(spec + env * f, 0.0);
}
