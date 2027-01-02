/// Weather of the game, written in by the engine (environment::weathered): how hard it rains, how wet everything is, how overcast the sky is.
const RAIN: f32 = 0.0; const WET: f32 = 0.0; const CLOUDY: f32 = 0.0; const NIGHT: f32 = 0.0;
/// 1 under a roof, 0 outside; the engine writes the houses of the game in here (environment::weathered).
fn indoors(p: vec3<f32>) -> f32 { return 0.0; }
struct Post { inv_view_proj: mat4x4<f32>, view_proj: mat4x4<f32>, sun_dir: vec4<f32>, eye: vec4<f32>, ao: vec4<f32>, transport: vec4<f32>, prev_vp: mat4x4<f32>, lens: vec4<f32> };
@group(0) @binding(0) var hdr_scene: texture_2d<f32>;
@group(0) @binding(1) var<uniform> post: Post;
@group(0) @binding(2) var ao_map: texture_2d<f32>;
@group(0) @binding(3) var scene_depth: texture_depth_2d;
@group(0) @binding(4) var particle_cov: texture_2d<f32>; // particle coverage; over the sky the particle colour in hdr_scene is added to the sky it covers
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
// What the sky looks like under full cloud: no blue and no sun, brighter overhead than at the horizon.
fn overcast(c: vec3<f32>, up: vec3<f32>, y: f32) -> vec3<f32> { let l = dot(up, vec3<f32>(0.2126, 0.7152, 0.0722)); return mix(c, vec3<f32>(0.93, 0.98, 1.06) * l * (0.95 + 0.75 * clamp(y, -0.3, 1.0)), CLOUDY); }
fn sky(dir: vec3<f32>) -> vec3<f32> { let c = clear_sky(dir); if (CLOUDY <= 0.0) { return c; } return overcast(c, scatter(vec3<f32>(0.0, 1.0, 0.0), normalize(-post.sun_dir.xyz)), normalize(dir).y); }
fn clear_sky(dir: vec3<f32>) -> vec3<f32> {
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
fn tier() -> i32 { return i32(post.ao.w / 10.0 + 0.01) % 10; }
fn taa_on() -> bool { return i32(post.ao.w / 100.0 + 0.01) % 10 == 1; }
fn gi_on() -> bool { return post.ao.w >= 1000.0; }
fn is_portrait() -> bool { return fract(post.ao.w / 10.0 + 0.001) * 10.0 > 0.5; }
fn scene(p: vec2<i32>, size: vec2<i32>) -> vec3<f32> {
    let q = clamp(p, vec2<i32>(0), size - vec2<i32>(1));
    let s = textureLoad(hdr_scene, q, 0);
    if (s.a > 0.001) { return s.rgb; }
    let cov = clamp(textureLoad(particle_cov, q, 0).r, 0.0, 1.0);
    if (is_portrait()) { return forest((vec2<f32>(q) + 0.5) / vec2<f32>(size)) * (1.0 - cov) + s.rgb; }
    let ndc = vec2<f32>((f32(q.x) + 0.5) / f32(size.x) * 2.0 - 1.0, 1.0 - (f32(q.y) + 0.5) / f32(size.y) * 2.0);
    let far = post.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    return sky(far.xyz / far.w - post.eye.xyz) * post.sun_dir.w * (1.0 - cov) + s.rgb;
}
// ---- Volumetrics: raymarched cloud layer, analytic height fog, screen-space god-rays. ----
fn h31(p: vec3<f32>) -> f32 { return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453); }
fn vn3(p: vec3<f32>) -> f32 {
    let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(h31(i), h31(i + vec3<f32>(1.0, 0.0, 0.0)), u.x), mix(h31(i + vec3<f32>(0.0, 1.0, 0.0)), h31(i + vec3<f32>(1.0, 1.0, 0.0)), u.x), u.y);
    let b = mix(mix(h31(i + vec3<f32>(0.0, 0.0, 1.0)), h31(i + vec3<f32>(1.0, 0.0, 1.0)), u.x), mix(h31(i + vec3<f32>(0.0, 1.0, 1.0)), h31(i + vec3<f32>(1.0, 1.0, 1.0)), u.x), u.y);
    return mix(a, b, u.z);
}
const CLOUD_BASE: f32 = 1800.0; const CLOUD_TOP: f32 = 3600.0; const COVERAGE: f32 = 0.50;
fn cloud_density(p: vec3<f32>) -> f32 {
    let t = post.eye.w; let q = p * 0.00055 + vec3<f32>(t * 0.004, 0.0, t * 0.0015);
    let h = (p.y - CLOUD_BASE) / (CLOUD_TOP - CLOUD_BASE);
    let shape = smoothstep(0.0, 0.12, h) * (1.0 - smoothstep(0.55, 1.0, h));
    let n = vn3(q) * 0.55 + vn3(q * 2.3 + 5.0) * 0.28 + vn3(q * 5.1 + 11.0) * 0.17;
    return clamp((n - COVERAGE) * 3.2, 0.0, 1.0) * shape;
}
fn hg(mu: f32, g: f32) -> f32 { return (1.0 - g * g) / (4.0 * PI * pow(1.0 + g * g - 2.0 * g * mu, 1.5)); }
fn clouds(sky_c: vec3<f32>, dir: vec3<f32>, jitter: f32) -> vec3<f32> {
    if (dir.y < 0.03) { return sky_c; }
    if (CLOUDY > 0.55) { let q = dir.xz / (dir.y + 0.12) * 1.3 + post.eye.w * 0.006; let m = fbm(q) * 0.6 + fbm(q * 2.7 + 5.0) * 0.4; return sky_c * mix(1.0, 0.62 + 0.76 * m, smoothstep(0.03, 0.25, dir.y)); } // one closed, heavy layer
    let l = normalize(-post.sun_dir.xyz); let e = post.eye.xyz;
    let nsteps = select(select(6, 10, tier() == 1), 14, tier() >= 2); let lsteps = select(2, 3, tier() >= 1);
    let t0 = (CLOUD_BASE - e.y) / dir.y; let t1 = (CLOUD_TOP - e.y) / dir.y; let ds = (t1 - t0) / f32(nsteps);
    let sun_col = sun_trans(l) * 3.2; let amb = sky(vec3<f32>(0.0, 1.0, 0.0)) * 0.9 + vec3<f32>(0.02);
    let mu = dot(dir, l); let phase = mix(hg(mu, 0.55), hg(mu, -0.25), 0.3);
    var T = 1.0; var acc = vec3<f32>(0.0);
    for (var i = 0; i < nsteps; i++) {
        let pt = e + dir * (t0 + (f32(i) + jitter) * ds); let d = cloud_density(pt);
        if (d < 0.01) { continue; }
        var od = 0.0; for (var k = 1; k <= lsteps; k++) { od += cloud_density(pt + l * f32(k) * 140.0) * 140.0; }
        let beer = exp(-od * 0.012); let powder = 1.0 - exp(-d * 6.0);
        let h = clamp((pt.y - CLOUD_BASE) / (CLOUD_TOP - CLOUD_BASE), 0.0, 1.0);
        let light = sun_col * beer * (0.35 + 0.65 * powder) * phase * 12.0 + amb * mix(0.55, 1.0, h);
        let a = 1.0 - exp(-d * ds * 0.010); acc += T * light * a; T *= 1.0 - a;
        if (T < 0.02) { break; }
    }
    let fade = exp(-t0 * 0.00018); // clouds melt into the horizon haze
    return mix(sky_c, sky_c * T + acc, fade);
}
// Exponential height fog (analytic line integral) tinted by the sky toward the viewer; returns the foggy colour.
fn height_fog(c: vec3<f32>, dir: vec3<f32>, dist: f32, l: vec3<f32>) -> vec3<f32> {
    let d0 = 0.0009 * post.lens.w; let k = 0.012; let e = post.eye.y;
    let dy = dir.y; var od = 0.0;
    if (abs(dy * dist * k) < 1e-3) { od = d0 * exp(-k * e) * dist; } else { od = d0 * exp(-k * e) * (1.0 - exp(-k * dy * dist)) / (k * dy); }
    let T = exp(-max(od, 0.0));
    let hz = scatter(normalize(vec3<f32>(dir.x, max(dir.y, 0.0) * 0.5 + 0.04, dir.z)), l) * post.sun_dir.w * mix(1.0, 0.8, CLOUDY);
    return c * T + hz * (1.0 - T);
}
// Radial light shafts: march toward the sun on screen, counting how much of the path is open sky.
fn god_rays(p: vec2<i32>, size: vec2<i32>, dir: vec3<f32>, l: vec3<f32>, jitter: f32) -> vec3<f32> {
    if (l.y < -0.05 || tier() == 0 || CLOUDY > 0.8) { return vec3<f32>(0.0); }
    let nr = select(12, 24, tier() >= 2);
    let facing = dot(dir, l); if (facing < 0.0) { return vec3<f32>(0.0); }
    let sc = post.view_proj * vec4<f32>(post.eye.xyz + l * 1000.0, 1.0); if (sc.w <= 0.0) { return vec3<f32>(0.0); }
    let sun_px = (vec2<f32>(sc.x / sc.w * 0.5 + 0.5, 0.5 - sc.y / sc.w * 0.5)) * vec2<f32>(size);
    let start = vec2<f32>(p) + 0.5; let step_v = (sun_px - start) * 0.55 / f32(nr);
    var acc = 0.0; var w = 1.0; var pos = start + step_v * jitter;
    for (var i = 0; i < nr; i++) {
        let q = vec2<i32>(clamp(pos, vec2<f32>(0.0), vec2<f32>(size) - vec2<f32>(1.0)));
        acc += select(0.0, 1.0, textureLoad(hdr_scene, q, 0).a <= 0.001) * w; w *= 0.955; pos += step_v;
    }
    return sun_trans(l) * (acc / f32(nr)) * pow(facing, 5.0) * 0.55 * select(1.0, 0.6, p.y > 0 && false);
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
// Cheap indirect-light bleed: shadowed pixels pick up colour from brighter geometry nearby in screen space (depth-aware).
fn gi_bleed(p: vec2<i32>, size: vec2<i32>, c: vec3<f32>) -> vec3<f32> {
    let n = select(8, 12, tier() >= 2); let d0 = textureLoad(scene_depth, p, 0);
    let ndc = vec2<f32>((f32(p.x) + 0.5) / f32(size.x) * 2.0 - 1.0, 1.0 - (f32(p.y) + 0.5) / f32(size.y) * 2.0);
    let wp = post.inv_view_proj * vec4<f32>(ndc, d0, 1.0); let dist = max(length(wp.xyz / wp.w - post.eye.xyz), 0.5);
    let radius = clamp(1.6 * post.view_proj[1][1] * 0.5 * f32(size.y) / dist, 4.0, 72.0);
    var acc = vec3<f32>(0.0); var ws = 0.0;
    for (var k = 0; k < n; k++) {
        let a = f32(k) * 2.39996; let r = radius * sqrt((f32(k) + 0.5) / f32(n));
        let q = clamp(p + vec2<i32>(vec2<f32>(cos(a), sin(a)) * r), vec2<i32>(0), size - vec2<i32>(1));
        let s = textureLoad(hdr_scene, q, 0); if (s.a <= 0.001) { continue; }
        let w = 1.0 / (1.0 + abs(textureLoad(scene_depth, q, 0) - d0) * 6000.0); acc += min(s.rgb, vec3<f32>(3.0)) * w; ws += w;
    }
    if (ws < 0.001) { return vec3<f32>(0.0); }
    return max(acc / ws - c, vec3<f32>(0.0)) * 0.16;
}
// Film curve after AgX (Troy Sobotka; polynomial fit by Benjamin Wrensch, MIT): colours are mixed a little before the curve and separated after it, so bright
// saturated light rolls off to white the way film does instead of clipping to neon, and shadows keep their detail. A small final grade restores punch.
fn agx_curve(x: vec3<f32>) -> vec3<f32> { let x2 = x * x; let x4 = x2 * x2; return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232; }
fn tone(c: vec3<f32>) -> vec3<f32> {
    let inset = mat3x3<f32>(0.842479062253094, 0.0423282422610123, 0.0423756549057051, 0.0784335999999992, 0.878468636469772, 0.0784336, 0.0792237451477643, 0.0791661274605434, 0.879142973793104);
    let outset = mat3x3<f32>(1.19687900512017, -0.0528968517574562, -0.0529716355144438, -0.0980208811401368, 1.15190312990417, -0.0980434501171241, -0.0990297440797205, -0.0989611768448433, 1.15107367264116);
    let e = clamp((log2(max(inset * (max(c, vec3<f32>(0.0)) * 1.55), vec3<f32>(1e-10))) + 12.47393) / (4.026069 + 12.47393), vec3<f32>(0.0), vec3<f32>(1.0));
    var v = max(agx_curve(e), vec3<f32>(0.0)); v = pow(v, vec3<f32>(1.16)); let l = dot(v, vec3<f32>(0.2126, 0.7152, 0.0722)); v = vec3<f32>(l) + (v - l) * 1.18; // look: a little contrast and saturation
    return pow(clamp(outset * v, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
}
fn luma(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.299, 0.587, 0.114)); }
// FXAA-style edge smoothing on the tone-mapped image. Geometry/sky silhouettes use the true neighbour colour.
fn nb_col(p: vec2<i32>, size: vec2<i32>, centre_geo: bool) -> vec3<f32> {
    let q = clamp(p, vec2<i32>(0), size - vec2<i32>(1)); let s = textureLoad(hdr_scene, q, 0);
    if ((s.a > 0.001) == centre_geo) { return tone(s.rgb); }
    return tone(scene(q, size));
}
fn fxaa(p: vec2<i32>, size: vec2<i32>, m: vec3<f32>, centre_geo: bool) -> vec3<f32> {
    let n = nb_col(p + vec2<i32>(0, -1), size, centre_geo); let s = nb_col(p + vec2<i32>(0, 1), size, centre_geo);
    let e = nb_col(p + vec2<i32>(1, 0), size, centre_geo); let w = nb_col(p + vec2<i32>(-1, 0), size, centre_geo);
    let lm = luma(m); let ln = luma(n); let ls = luma(s); let le = luma(e); let lw = luma(w);
    let lo = min(lm, min(min(ln, ls), min(le, lw))); let hi = max(lm, max(max(ln, ls), max(le, lw)));
    let range = hi - lo; if (range < max(0.04, hi * 0.125)) { return m; }
    let horizontal = abs(ln + ls - 2.0 * lm) >= abs(le + lw - 2.0 * lm);
    let across = select((e + w) * 0.5, (n + s) * 0.5, horizontal);
    let all4 = (n + s + e + w) * 0.25; let contrast = smoothstep(0.04, 0.3, range);
    return mix(m, mix(across, all4, 0.5) * 0.5 + m * 0.5, 0.75 * contrast);
}

// ---- Camera: depth of field + camera motion blur gathered from the HDR scene, then lens ghosts and grading ----
fn pix_ndc(p: vec2<i32>, size: vec2<i32>, z: f32) -> vec4<f32> {
    let ndc = vec2<f32>((f32(p.x) + 0.5) / f32(size.x) * 2.0 - 1.0, 1.0 - (f32(p.y) + 0.5) / f32(size.y) * 2.0);
    let wp = post.inv_view_proj * vec4<f32>(ndc, z, 1.0); return vec4<f32>(wp.xyz / wp.w, 1.0);
}
fn focus_dist(size: vec2<i32>) -> f32 { // autofocus: nearest geometry in a small patch at the screen centre
    var d = 200.0; let c = size / 2;
    for (var i = 0; i < 5; i++) { let o = vec2<i32>(select(0, (i - 2) * 6, i != 2), select(0, (i - 2) * 6, i % 2 == 1));
        let q = clamp(c + o, vec2<i32>(0), size - vec2<i32>(1)); let z = textureLoad(scene_depth, q, 0);
        if (z < 0.99999) { d = min(d, length(pix_ndc(q, size, z).xyz - post.eye.xyz)); } }
    return max(d, 0.5);
}
fn coc_px(dist: f32, focus: f32) -> f32 { // circle of confusion radius in pixels; 0 inside a generous focus band, soft toward near and far
    let k = abs(1.0 - focus / max(dist, 0.1)); return clamp((k - 0.35) * 5.0, 0.0, 4.0) * post.lens.y;
}
fn camera_gather(p: vec2<i32>, size: vec2<i32>, jit: f32) -> vec3<f32> {
    let s0 = textureLoad(hdr_scene, p, 0); let geo = s0.a > 0.001;
    let z0 = textureLoad(scene_depth, p, 0); let w0 = pix_ndc(p, size, z0);
    // Camera-motion velocity in pixels (sky uses the far plane, so it blurs with rotation only).
    let pc = post.prev_vp * w0; var vel = vec2<f32>(0.0);
    if (pc.w > 0.0 && post.lens.z > 0.01 && tier() >= 2) {
        let uv = vec2<f32>(pc.x / pc.w * 0.5 + 0.5, 0.5 - pc.y / pc.w * 0.5);
        vel = (uv * vec2<f32>(size) - (vec2<f32>(p) + 0.5)) * 0.5 * post.lens.z; // up to half a frame of travel (180 degree shutter), scaled by strength
        let l = length(vel); if (l > 24.0) { vel *= 24.0 / l; }
    }
    let dist = select(9000.0, length(w0.xyz - post.eye.xyz), geo);
    let focus = focus_dist(size); let coc = coc_px(dist, focus);
    let moving = length(vel) > 0.75; let blurry = coc > 0.75;
    if (!moving && !blurry) { return scene(p, size); }
    var acc = scene(p, size); var ws = 1.0;
    let n = select(8, 14, tier() >= 2);
    for (var i = 0; i < n; i++) {
        let t = (f32(i) + jit) / f32(n) - 0.5;
        var o = vel * t * 2.0;
        let a = (f32(i) + jit) * 2.39996; let rr = sqrt((f32(i) + 0.5) / f32(n)); o += vec2<f32>(cos(a), sin(a)) * rr * coc;
        let q = clamp(p + vec2<i32>(o), vec2<i32>(0), size - vec2<i32>(1));
        let sq = textureLoad(hdr_scene, q, 0); let dq = select(9000.0, length(pix_ndc(q, size, textureLoad(scene_depth, q, 0)).xyz - post.eye.xyz), sq.a > 0.001);
        // A sample only contributes when its own blur reaches this pixel (no sharp foreground bleeding into the background).
        let reach = select(1.0, smoothstep(0.0, 1.0, coc_px(dq, focus) / max(length(o), 0.5)), dq < dist - 0.3);
        acc += scene(q, size) * reach; ws += reach;
    }
    return acc / ws;
}
fn grade(c: vec3<f32>, uv: vec2<f32>, p: vec2<f32>) -> vec3<f32> {
    var g = c;
    let l = luma(g); g = mix(vec3<f32>(l), g, 1.08);                                   // gentle vibrance
    g = mix(g, g * vec3<f32>(1.04, 1.0, 0.95), smoothstep(0.35, 0.9, l));              // warm highlights
    g = mix(g, g * vec3<f32>(0.96, 1.0, 1.05), 1.0 - smoothstep(0.0, 0.35, l));        // cool shadows
    g = clamp((g - 0.5) * 1.04 + 0.5, vec3<f32>(0.0), vec3<f32>(1.0));
    let v = distance(uv, vec2<f32>(0.5)); g *= 1.0 - 0.28 * smoothstep(0.35, 0.85, v);  // vignette
    g += (bh(p + post.eye.w * 7.0) - 0.5) * 0.012;                                       // film grain
    return g;
}
// Auto-exposure: log-average of a sparse screen grid, eased toward neutral so the look stays stable.
fn exposure(size: vec2<i32>) -> f32 {
    var s = 0.0;
    for (var y = 0; y < 4; y++) { for (var x = 0; x < 4; x++) {
        let q = vec2<i32>((vec2<f32>(f32(x), f32(y)) + 0.5) / 4.0 * vec2<f32>(size)); s += log(max(luma(min(scene(q, size), vec3<f32>(8.0))), 0.02));
    } }
    let avg = exp(s / 16.0); return clamp(pow(0.28 / avg, 0.35), 0.75, 1.45);
}
// ---- Screen-space reflections: geometric normal from depth, hierarchical-ish exponential march with binary refinement; misses fall back to the sky. ----
const WATER_Y: f32 = -0.8;
fn geo_normal(p: vec2<i32>, size: vec2<i32>, pw: vec3<f32>) -> vec3<f32> {
    let zx0 = textureLoad(scene_depth, clamp(p + vec2<i32>(-1, 0), vec2<i32>(0), size - vec2<i32>(1)), 0); let zx1 = textureLoad(scene_depth, clamp(p + vec2<i32>(1, 0), vec2<i32>(0), size - vec2<i32>(1)), 0);
    let zy0 = textureLoad(scene_depth, clamp(p + vec2<i32>(0, -1), vec2<i32>(0), size - vec2<i32>(1)), 0); let zy1 = textureLoad(scene_depth, clamp(p + vec2<i32>(0, 1), vec2<i32>(0), size - vec2<i32>(1)), 0);
    let a0 = pix_ndc(p + vec2<i32>(-1, 0), size, zx0).xyz - pw; let a1 = pix_ndc(p + vec2<i32>(1, 0), size, zx1).xyz - pw;
    let b0 = pix_ndc(p + vec2<i32>(0, -1), size, zy0).xyz - pw; let b1 = pix_ndc(p + vec2<i32>(0, 1), size, zy1).xyz - pw;
    let dx = select(a1, -a0, dot(a0, a0) < dot(a1, a1)); let dy = select(b1, -b0, dot(b0, b0) < dot(b1, b1));
    var n = normalize(cross(dx, dy)); if (dot(n, post.eye.xyz - pw) < 0.0) { n = -n; } return n;
}
fn ssr(c: vec3<f32>, p: vec2<i32>, size: vec2<i32>, pw: vec3<f32>, view: vec3<f32>, jit: f32) -> vec3<f32> {
    var n = geo_normal(p, size, pw);
    let water = abs(pw.y - WATER_Y) < 0.05 && n.y > 0.9;
    let under = indoors(pw); if (water) { let q = vec3<f32>(pw.xz * 0.9, post.eye.w * 0.5); n = normalize(vec3<f32>((vn3(q) - 0.5) * 0.06, 1.0, (vn3(q + vec3<f32>(7.3, 1.7, 3.1)) - 0.5) * 0.06)); }
    var pud = 0.0; if (WET > 0.0 && !water && n.y > 0.93 && indoors(pw) < 0.5) { pud = puddle(pw.xz); let s = drop_rings(pw.xz, post.eye.w) * 0.10 * smoothstep(22.0, 6.0, length(pw - post.eye.xyz)); n = normalize(vec3<f32>(s.x * pud, 1.0, s.y * pud)); }
    let ndv = clamp(dot(n, -view), 0.0, 1.0); let fres = 0.02 + 0.98 * pow(1.0 - ndv, 5.0);
    let refl0 = select(fres * 0.10 * smoothstep(0.75, 0.15, ndv) * select(1.0, 0.22, n.y > 0.92), min(0.04 + fres, 0.85), water); // flat non-water ground is matte: no wet-plastic sheen
    let refl = mix(refl0, min(0.03 + fres, 0.9), max(pud, 0.28 * WET * smoothstep(0.93, 0.98, n.y) * f32(!water) * (1.0 - indoors(pw))));
    if (refl < 0.015) { return c; }
    let r = reflect(view, n); let d0 = length(pw - post.eye.xyz);
    var t = 0.2 * (0.6 + jit * 0.8); var prev_t = 0.0; var hit = false; var hit_uv = vec2<f32>(0.0); var conf = 0.0;
    for (var i = 0; i < 28; i++) {
        let sp = pw + r * t; let cl = post.view_proj * vec4<f32>(sp, 1.0); if (cl.w <= 0.0) { break; }
        let uv = vec2<f32>(cl.x / cl.w * 0.5 + 0.5, 0.5 - cl.y / cl.w * 0.5); if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) { break; }
        let q = vec2<i32>(uv * vec2<f32>(size)); let z = textureLoad(scene_depth, q, 0);
        if (z < 0.99999) {
            let dw = length(pix_ndc(q, size, z).xyz - post.eye.xyz); let ds = length(sp - post.eye.xyz);
            if (ds >= dw && ds - dw < max(0.6 + t * 0.08, (t - prev_t) * 1.15)) { hit = true; hit_uv = uv; conf = 1.0 - smoothstep(0.7, 1.0, max(abs(uv.x - 0.5), abs(uv.y - 0.5)) * 2.0); break; }
        }
        prev_t = t; t *= 1.28;
    }
    var rc: vec3<f32>;
    if (hit) {
        var lo = prev_t; var hi = t; var uvh = hit_uv;
        for (var k = 0; k < 5; k++) {
            let m = 0.5 * (lo + hi); let sp = pw + r * m; let cl = post.view_proj * vec4<f32>(sp, 1.0); let uv = vec2<f32>(cl.x / cl.w * 0.5 + 0.5, 0.5 - cl.y / cl.w * 0.5);
            let q = vec2<i32>(clamp(uv, vec2<f32>(0.0), vec2<f32>(0.999)) * vec2<f32>(size)); let z = textureLoad(scene_depth, q, 0);
            let dw = length(pix_ndc(q, size, z).xyz - post.eye.xyz);
            if (length(sp - post.eye.xyz) >= dw) { hi = m; uvh = uv; } else { lo = m; }
        }
        let hq = vec2<i32>(clamp(uvh, vec2<f32>(0.0), vec2<f32>(0.999)) * vec2<f32>(size));
        rc = min(scene(hq, size), vec3<f32>(6.0)); rc = mix(rc, sky(r) * post.sun_dir.w, 1.0 - conf);
    } else if (water) { return c; }                    // the water shader already carries the sky reflection
    else { rc = sky(r) * post.sun_dir.w * smoothstep(-0.05, 0.25, r.y) * mix(1.0, 0.15, under); }
    return mix(c, rc, select(refl * 0.6, refl * select(conf, 1.0, hit), water || hit));
}
// Falling rain: sheets of streaks on cylinders around the camera at several distances, hidden by whatever stands in front of them and lit by what is behind and around.
fn rain(c0: vec3<f32>, p: vec2<i32>, size: vec2<i32>, glow: vec3<f32>) -> vec3<f32> {
    let z = textureLoad(scene_depth, p, 0); let wv = pix_ndc(p, size, max(min(z, 0.999999), 0.0)).xyz - post.eye.xyz; let dist = length(wv); let d = wv / max(dist, 1e-4); let flat = max(length(d.xz), 0.12); let t = post.eye.w; var c = c0;
    let light = sky(vec3<f32>(0.0, 1.0, 0.0)) * post.sun_dir.w * 0.55 + glow * 0.8 + c0 * 0.35; let px = 2.0 / (post.view_proj[1][1] * f32(size.y)); let bearing = atan2(d.x, d.z);
    for (var k = 0; k < 5; k++) {
        let r = array<f32, 5>(1.6, 3.0, 5.5, 10.0, 18.0)[k]; if (dist * flat < r) { break; } if (indoors(post.eye.xyz + d * (r / flat)) > 0.5) { continue; }
        let fall = 8.6 + 0.5 * f32(k % 2); let y = d.y / flat * r + post.eye.y + t * fall; let w = array<f32, 5>(0.05, 0.05, 0.06, 0.09, 0.14)[k]; let turns = round(6.2831853 * r / w); let u = bearing / 6.2831853 * turns + post.eye.x * 0.7 / w + (d.y / flat * r) * 0.05 / w; let col = i32(floor(u)) + 4096; let sd = u32(341 + k * 7);
        let gap = 1.5; let v = y / gap + t_hash(col, 3, sd); let row = i32(floor(v)); if (t_hash(col, row, sd + 1u) > 0.40 + 0.60 * RAIN) { continue; }
        let at = 0.2 + 0.6 * t_hash(col, row, sd + 2u); let width = 0.0009 + 0.42 * px * r; let across = abs(fract(u) - at) * w / max(width, 1e-5); let long = (fract(v) - 0.5 * t_hash(col, row, sd + 3u)) * gap; let len = 0.30 + 0.16 * t_hash(col, row, sd + 4u);
        let a = exp(-across * across * 1.6) * smoothstep(0.0, 0.05, long) * smoothstep(len, len * 0.55, long); let thin = clamp(0.0009 / width, 0.12, 1.0); c = mix(c, light * 1.35, a * 0.46 * (0.45 + 0.55 * thin));
    }
    return c;
}
@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(hdr_scene)); let p = vec2<i32>(pos.xy);
    let jit0 = bh(vec2<f32>(p) * 0.37 + post.eye.w * 3.0);
    var c = select(scene(p, size), camera_gather(p, size, jit0), tier() >= 2 && !is_portrait());
    if (taa_on() && !is_portrait() && textureLoad(hdr_scene, p, 0).a > 0.001) { // give back the crispness temporal averaging takes; never beyond the neighbours' own range
        let a = scene(p + vec2<i32>(1, 0), size); let b = scene(p - vec2<i32>(1, 0), size); let d = scene(p + vec2<i32>(0, 1), size); let e = scene(p - vec2<i32>(0, 1), size);
        c = clamp(c + (c - (a + b + d + e) * 0.25) * 0.55, min(c, min(min(a, b), min(d, e))), max(c, max(max(a, b), max(d, e))));
    }
    let s0 = textureLoad(hdr_scene, p, 0); let is_sky = s0.a <= 0.001 && !is_portrait();
    if (!is_portrait()) {
        let ndc = vec2<f32>((f32(p.x) + 0.5) / f32(size.x) * 2.0 - 1.0, 1.0 - (f32(p.y) + 0.5) / f32(size.y) * 2.0);
        let jit = bh(vec2<f32>(p) * 0.73 + post.eye.w);
        let l = normalize(-post.sun_dir.xyz);
        var dist = 9000.0; var dir: vec3<f32>;
        if (is_sky) { let far = post.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0); dir = normalize(far.xyz / far.w - post.eye.xyz); c = clouds(c, dir, jit); }
        else { let z = textureLoad(scene_depth, p, 0); let wp = post.inv_view_proj * vec4<f32>(ndc, z, 1.0); let wv = wp.xyz / wp.w - post.eye.xyz; dist = length(wv); dir = wv / max(dist, 1e-4); }
        if (!is_sky && tier() >= 1) { c = ssr(c, p, size, post.eye.xyz + dir * dist, dir, jit); }
        c = height_fog(c, dir, dist, l);
        c += god_rays(p, size, dir, l, jit) * post.sun_dir.w;
    }
    if (textureLoad(hdr_scene, p, 0).a > 0.001) { let ao_v = blurred_ao(p, size); c *= ao_v; if (tier() >= 1 && !is_portrait() && !gi_on()) { c += gi_bleed(p, size, c) * ao_v; } } // contact shading on geometry only
    // Gaussian-weighted bloom gather of thresholded highlights over rings of growing radius.
    var bloom = vec3<f32>(0.0); var wsum = 0.0;
    let rings = select(select(2, 3, tier() == 1), 4, tier() >= 2);
    for (var r = 1; r <= rings; r++) { for (var k = 0; k < 8; k++) {
        let a = f32(k) * 0.785398 + f32(r) * 0.39;
        let o = vec2<i32>(vec2<f32>(cos(a), sin(a)) * f32(r * r) * 3.0);
        // Karis-weighted: a tiny, very bright point (a catchlight) adds a soft glow, never sharp copies of itself at the taps.
        let b = bright(scene(p + o, size));
        let w = exp(-f32(r * r) / 8.0); bloom += b / (1.0 + dot(b, vec3<f32>(0.2126, 0.7152, 0.0722))) * w; wsum += w;
    } }
    c += bloom / max(wsum, 0.0001) * 0.6;
    if (RAIN > 0.0 && !is_portrait()) { c = rain(c, p, size, bloom / max(wsum, 0.0001)); }
    if (tier() >= 1 && !is_portrait()) { c *= select(1.0, exposure(size), tier() >= 2); }
    if (NIGHT > 0.9) { let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); let dim = 1.0 - smoothstep(0.02, 0.16, max(c.r, max(c.g, c.b))); c = mix(c, vec3<f32>(0.86, 0.98, 1.22) * (l + 0.3 * (c.r - l)), 0.62 * dim); } // in the dark the eye loses colour, red first; lamplight keeps it
    var mapped = tone(c);
    if (tier() >= 1 && !taa_on() && !is_portrait()) { mapped = fxaa(p, size, mapped, s0.a > 0.001); }
    if (tier() >= 1 && !is_portrait()) { mapped = grade(mapped, (vec2<f32>(p) + 0.5) / vec2<f32>(size), vec2<f32>(p)); }
    return vec4<f32>(mapped, 1.0);
}
