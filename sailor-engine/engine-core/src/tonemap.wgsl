struct Post { inv_view_proj: mat4x4<f32>, view_proj: mat4x4<f32>, sun_dir: vec4<f32>, eye: vec4<f32>, ao: vec4<f32>, transport: vec4<f32> };
@group(0) @binding(0) var hdr_scene: texture_2d<f32>;
@group(0) @binding(1) var<uniform> post: Post;
@group(0) @binding(2) var ao_map: texture_2d<f32>;
@group(0) @binding(3) var scene_depth: texture_depth_2d;
@vertex fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u); let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}
// Physical sky: single-scattering Rayleigh + Mie + ozone (Nishita), mirrored 1:1 by atmosphere.rs (VIEW_STEPS 16, LIGHT_STEPS 8).
const R_EARTH: f32 = 6360000.0; const R_ATMO: f32 = 6420000.0; const H_R: f32 = 7994.0; const H_M: f32 = 1200.0; const MIE_G: f32 = 0.76;
const BETA_R: vec3<f32> = vec3<f32>(5.8e-6, 13.5e-6, 33.1e-6); const BETA_M: f32 = 21e-6; const BETA_O: vec3<f32> = vec3<f32>(0.65e-6, 1.881e-6, 0.085e-6);
const SUN_I: f32 = 20.0; const EYE_H: f32 = 2.0; const VSTEPS: i32 = 16; const LSTEPS: i32 = 8; const PI: f32 = 3.14159265;
fn hit_sphere(o: vec3<f32>, d: vec3<f32>, r: f32) -> vec3<f32> { // (hit?, t0, t1)
    let b = dot(o, d); let c = dot(o, o) - r * r; let disc = b * b - c;
    if (disc < 0.0) { return vec3<f32>(0.0, 0.0, 0.0); } let s = sqrt(disc); return vec3<f32>(1.0, -b - s, -b + s);
}
fn ozone_d(h: f32) -> f32 { return max(1.0 - abs(h - 25000.0) / 15000.0, 0.0); }
fn trans(dr: f32, dm: f32, dz: f32) -> vec3<f32> { return exp(-(BETA_R * dr + vec3<f32>(BETA_M * 1.1 * dm) + BETA_O * dz)); }
// Optical depths (R, M, O) toward the sun; w = 0 when the planet blocks it.
fn light_depth(p: vec3<f32>, l: vec3<f32>) -> vec4<f32> {
    let e = hit_sphere(p, l, R_EARTH); if (e.x > 0.5 && ((e.y < 1.0 && e.z > 0.0) || e.y > 0.0)) { return vec4<f32>(0.0); }
    let t1 = hit_sphere(p, l, R_ATMO).z; var d = vec3<f32>(0.0);
    for (var i = 0; i < LSTEPS; i++) {
        let a = f32(i) / f32(LSTEPS); let b = f32(i + 1) / f32(LSTEPS); let t0 = t1 * a * a; let tt = t1 * b * b; let ds = tt - t0;
        let q = p + l * (0.5 * (t0 + tt)); let h = max(length(q) - R_EARTH, 0.0);
        d += vec3<f32>(exp(-h / H_R), exp(-h / H_M), ozone_d(h)) * ds;
    }
    return vec4<f32>(d, 1.0);
}
fn sun_trans(l: vec3<f32>) -> vec3<f32> { let ld = light_depth(vec3<f32>(0.0, R_EARTH + EYE_H, 0.0), l); if (ld.w < 0.5) { return vec3<f32>(0.0); } return trans(ld.x, ld.y, ld.z); }
fn phase_m(mu: f32) -> f32 { let g = MIE_G; return 3.0 / (8.0 * PI) * ((1.0 - g * g) * (1.0 + mu * mu)) / ((2.0 + g * g) * pow(1.0 + g * g - 2.0 * g * mu, 1.5)); }
fn scatter(sd: vec3<f32>, l: vec3<f32>) -> vec3<f32> {
    let o = vec3<f32>(0.0, R_EARTH + EYE_H, 0.0); let tmax = hit_sphere(o, sd, R_ATMO).z; let mu = dot(sd, l);
    var sr = vec3<f32>(0.0); var sm = vec3<f32>(0.0); var od = vec3<f32>(0.0);
    for (var i = 0; i < VSTEPS; i++) {
        let a = f32(i) / f32(VSTEPS); let b = f32(i + 1) / f32(VSTEPS); let t0 = tmax * a * a; let tt = tmax * b * b; let ds = tt - t0;
        let p = o + sd * (0.5 * (t0 + tt)); let h = max(length(p) - R_EARTH, 0.0);
        let dens = vec3<f32>(exp(-h / H_R) * ds, exp(-h / H_M) * ds, ozone_d(h) * ds); od += dens;
        let ld = light_depth(p, l); if (ld.w < 0.5) { continue; }
        let tr = trans(od.x + ld.x, od.y + ld.y, od.z + ld.z); sr += tr * dens.x; sm += tr * dens.y;
    }
    return (sr * BETA_R * (3.0 / (16.0 * PI) * (1.0 + mu * mu)) + sm * BETA_M * phase_m(mu)) * SUN_I;
}
fn sky(dir: vec3<f32>) -> vec3<f32> {
    let d = normalize(dir); let l = normalize(-post.sun_dir.xyz);
    let sd = select(d, normalize(vec3<f32>(d.x, 0.0005, d.z)), d.y < 0.0);
    var c = scatter(sd, l);
    if (d.y < 0.0) {
        let up_sky = scatter(vec3<f32>(0.0, 1.0, 0.0), l);
        let lit = sun_trans(l) * max(l.y, 0.0) * 1.2 + up_sky * 1.6;
        c = mix(c, vec3<f32>(0.20, 0.21, 0.17) * lit, min(-d.y * 6.0, 1.0));
    } else if (dot(d, l) > 0.99985) {
        let x = clamp((dot(d, l) - 0.99985) / 0.0001, 0.0, 1.0); c += sun_trans(l) * 60.0 * x * x * (3.0 - 2.0 * x);
    }
    return c;
}
fn bh(p: vec2<f32>) -> f32 { return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453); }
fn bn(p: vec2<f32>) -> f32 {
    let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(bh(i), bh(i + vec2<f32>(1.0, 0.0)), u.x), mix(bh(i + vec2<f32>(0.0, 1.0)), bh(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}
fn fbm(p: vec2<f32>) -> f32 { return bn(p) * 0.55 + bn(p * 2.1 + 3.7) * 0.3 + bn(p * 4.3 + 9.1) * 0.15; }
// Defocused sunlit forest behind a portrait (screen space, already "out of focus"): canopy masses, a sun-gap glow at the top
// left, a diagonal trunk, warm foreground leaves lower right, cool shade lower left and round bokeh highlights.
fn forest(uv: vec2<f32>) -> vec3<f32> {
    let a = vec2<f32>(uv.x * 1.78, uv.y);
    let n1 = fbm(a * 3.0); let n2 = fbm(a * 7.0 + 11.0);
    let glow = exp(-length((uv - vec2<f32>(0.18, 0.08)) * vec2<f32>(1.3, 1.6)) * 2.6);
    var c = mix(vec3<f32>(0.010, 0.035, 0.030), vec3<f32>(0.055, 0.13, 0.07), smoothstep(0.30, 0.75, n1));
    c = mix(c, vec3<f32>(0.20, 0.34, 0.10), smoothstep(0.55, 0.85, n2) * (0.35 + 0.9 * glow));
    c += vec3<f32>(0.70, 0.80, 0.35) * glow * smoothstep(0.45, 0.8, n2) * 0.7;
    // Trunk and branch: a soft dark diagonal band, lit on its upper edge.
    let tr = uv.x - (0.70 + (0.55 - uv.y) * 0.32) + (n1 - 0.5) * 0.05;
    let trunk = smoothstep(0.07, 0.03, abs(tr)) * smoothstep(0.95, 0.55, uv.y);
    c = mix(c, vec3<f32>(0.035, 0.025, 0.02), trunk * 0.85) + vec3<f32>(0.35, 0.30, 0.22) * smoothstep(0.03, 0.0, abs(tr + 0.05)) * trunk * 0.25;
    // Cool blue shade lower left, warm red-orange foreground leaves lower right.
    c = mix(c, vec3<f32>(0.04, 0.10, 0.22) * (0.6 + n2), smoothstep(0.55, 1.0, uv.y) * smoothstep(0.45, 0.05, uv.x) * 0.8);
    let leaf = smoothstep(0.55, 0.75, fbm(a * 5.0 + 23.0)) * smoothstep(0.62, 0.95, uv.y) * smoothstep(0.62, 0.85, uv.x);
    c = mix(c, vec3<f32>(0.55, 0.12, 0.05) * (0.7 + 0.6 * n2), leaf);
    c = mix(c, vec3<f32>(0.35, 0.45, 0.10), smoothstep(0.85, 1.0, uv.y) * smoothstep(0.55, 0.9, uv.x) * (1.0 - leaf) * 0.6);
    // Bokeh: discs on a jittered grid, denser and brighter toward the sun gap.
    for (var s = 0; s < 2; s++) {
        let scale = select(9.0, 15.0, s == 1); let g = a * scale; let cell = floor(g);
        for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
            let id = cell + vec2<f32>(f32(x), f32(y)); let h = bh(id + f32(s) * 17.0);
            let ctr = id + vec2<f32>(bh(id + 3.1), bh(id + 7.3));
            let rad = 0.22 + 0.28 * bh(id + 5.5); let d = length(g - ctr);
            let disc = smoothstep(rad, rad * 0.82, d) * (0.75 + 0.25 * smoothstep(rad * 0.5, rad * 0.95, d));
            let on = step(0.90 - 0.30 * glow, h);
            let tint = mix(vec3<f32>(0.60, 0.85, 0.30), vec3<f32>(1.0, 0.90, 0.60), bh(id + 9.9));
            c += tint * disc * on * (0.06 + 1.1 * glow) * select(1.0, 0.5, s == 1);
        } }
    }
    return c;
}
fn scene(p: vec2<i32>, size: vec2<i32>) -> vec3<f32> {
    let q = clamp(p, vec2<i32>(0), size - vec2<i32>(1));
    let s = textureLoad(hdr_scene, q, 0);
    if (s.a > 0.001) { return s.rgb; }
    if (post.ao.w > 0.5) { return forest((vec2<f32>(q) + 0.5) / vec2<f32>(size)); }
    let ndc = vec2<f32>((f32(q.x) + 0.5) / f32(size.x) * 2.0 - 1.0, 1.0 - (f32(q.y) + 0.5) / f32(size.y) * 2.0);
    let far = post.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    return sky(far.xyz / far.w - post.eye.xyz) * post.sun_dir.w;
}
// 4x4 depth-aware (bilateral) blur of the SSAO target: removes the kernel rotation pattern without bleeding across edges.
fn blurred_ao(p: vec2<i32>, size: vec2<i32>) -> f32 {
    let d0 = textureLoad(scene_depth, clamp(p, vec2<i32>(0), size - vec2<i32>(1)), 0); var sum = 0.0; var wsum = 0.0;
    for (var y = -2; y <= 1; y++) { for (var x = -2; x <= 1; x++) {
        let q = clamp(p + vec2<i32>(x, y), vec2<i32>(0), size - vec2<i32>(1));
        let w = 1.0 / (1.0 + abs(textureLoad(scene_depth, q, 0) - d0) * 4000.0);
        sum += textureLoad(ao_map, q, 0).r * w; wsum += w;
    } }
    return sum / max(wsum, 0.0001);
}
fn bright(c: vec3<f32>) -> vec3<f32> {
    let lum = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    return c * clamp((lum - 1.2) / max(lum, 0.0001), 0.0, 1.0);
}
@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(hdr_scene)); let p = vec2<i32>(pos.xy);
    var c = scene(p, size);
    if (textureLoad(hdr_scene, p, 0).a > 0.001) { c *= blurred_ao(p, size); } // contact shading on geometry only
    // Gaussian-weighted bloom gather of thresholded highlights over rings of growing radius.
    var bloom = vec3<f32>(0.0); var wsum = 0.0;
    for (var r = 1; r <= 4; r++) { for (var k = 0; k < 8; k++) {
        let a = f32(k) * 0.785398 + f32(r) * 0.39;
        let o = vec2<i32>(vec2<f32>(cos(a), sin(a)) * f32(r * r) * 3.0);
        // Karis-weighted: a tiny, very bright point (a catchlight) adds a soft glow, never sharp copies of itself at the taps.
        let b = bright(scene(p + o, size));
        let w = exp(-f32(r * r) / 8.0); bloom += b / (1.0 + dot(b, vec3<f32>(0.2126, 0.7152, 0.0722))) * w; wsum += w;
    } }
    c += bloom / max(wsum, 0.0001) * 0.6;
    let mapped = clamp((c * (2.51 * c + vec3<f32>(0.03))) / (c * (2.43 * c + vec3<f32>(0.59)) + vec3<f32>(0.14)), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(mapped, 1.0);
}
