// Temporal anti-aliasing resolve. The scene is rendered with a sub-pixel jitter each frame; here the current frame is blended with the
// reprojected history, with the history clamped to the colour range of the current 3x3 neighbourhood (rejects ghosts from disocclusion).
struct U { prev_vp: mat4x4<f32>, inv_vp: mat4x4<f32>, params: vec4<f32> }; // params: x = reset (1 = ignore history), y = base blend
@group(0) @binding(0) var cur: texture_2d<f32>;
@group(0) @binding(1) var hist: texture_2d<f32>;
@group(0) @binding(2) var depth: texture_depth_2d;
@group(0) @binding(3) var<uniform> u: U;
@vertex fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u); let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}
fn luma(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }
fn to_tm(c: vec3<f32>) -> vec3<f32> { return c / (1.0 + luma(c)); }          // compress HDR so a bright pixel cannot dominate the clamp box
fn from_tm(c: vec3<f32>) -> vec3<f32> { return c / max(1.0 - luma(c), 0.02); }
fn ycc(c: vec3<f32>) -> vec3<f32> { return vec3<f32>(c.r * 0.25 + c.g * 0.5 + c.b * 0.25, c.r * 0.5 - c.b * 0.5, -c.r * 0.25 + c.g * 0.5 - c.b * 0.25); }
fn rgb(c: vec3<f32>) -> vec3<f32> { let t = c.x - c.z; return vec3<f32>(t + c.y, c.x + c.z, t - c.y); }
fn cubic(f: f32) -> array<f32, 4> { let f2 = f * f; let f3 = f2 * f; return array<f32, 4>(-0.5 * f3 + f2 - 0.5 * f, 1.5 * f3 - 2.5 * f2 + 1.0, -1.5 * f3 + 2.0 * f2 + 0.5 * f, 0.5 * f3 - 0.5 * f2); }
fn hist_px(p: vec2<i32>, size: vec2<i32>) -> vec4<f32> { return textureLoad(hist, clamp(p, vec2<i32>(0), size - vec2<i32>(1)), 0); }
@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(cur)); let p = vec2<i32>(pos.xy);
    let c = textureLoad(cur, p, 0);
    if (c.a <= 0.001) { return c; } // sky is analytic; it has no jitter shimmer
    // Colour statistics of the 3x3 neighbourhood (geometry texels only) in YCoCg: history outside mean +- 1.1 sigma belongs to something that has moved away.
    let ct = ycc(to_tm(c.rgb)); var m1 = ct; var m2 = ct * ct; var n = 1.0; var mn = ct; var mx = ct;
    for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
        if (x == 0 && y == 0) { continue; }
        let s = textureLoad(cur, clamp(p + vec2<i32>(x, y), vec2<i32>(0), size - vec2<i32>(1)), 0);
        if (s.a <= 0.001) { continue; }
        let t = ycc(to_tm(s.rgb)); m1 += t; m2 += t * t; n += 1.0; mn = min(mn, t); mx = max(mx, t);
    } }
    m1 /= n; let sd = sqrt(max(m2 / n - m1 * m1, vec3<f32>(0.0))) * 1.1; let lo = max(m1 - sd, mn); let hi = min(m1 + sd, mx);
    if (u.params.x > 0.5) { return c; }
    let ndc = vec2<f32>((f32(p.x) + 0.5) / f32(size.x) * 2.0 - 1.0, 1.0 - (f32(p.y) + 0.5) / f32(size.y) * 2.0);
    let wp = u.inv_vp * vec4<f32>(ndc, textureLoad(depth, p, 0), 1.0); let world = wp.xyz / wp.w;
    let pc = u.prev_vp * vec4<f32>(world, 1.0); if (pc.w <= 0.0) { return c; }
    let uv = vec2<f32>(pc.x / pc.w * 0.5 + 0.5, 0.5 - pc.y / pc.w * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) { return c; }
    // Catmull-Rom history: a bilinear fetch here softens the picture a little every frame until nothing is sharp.
    let px = uv * vec2<f32>(size) - 0.5; let base = vec2<i32>(floor(px)); let f = fract(px);
    var wx = cubic(f.x); var wy = cubic(f.y); var acc = vec3<f32>(0.0); var ws = 0.0; var near = 0.0;
    for (var y = 0; y < 4; y++) { for (var x = 0; x < 4; x++) {
        let w = wx[x] * wy[y]; if (abs(w) < 0.002) { continue; }
        let h = hist_px(base + vec2<i32>(x - 1, y - 1), size); if (h.a <= 0.001) { continue; }
        acc += to_tm(h.rgb) * w; ws += w; if (x > 0 && x < 3 && y > 0 && y < 3) { near = 1.0; }
    } }
    if (ws < 0.5 || near < 0.5) { return c; } // history here was sky: nothing valid to blend
    let hy = ycc(max(acc / ws, vec3<f32>(0.0)));
    let e = max((hi - lo) * 0.5, vec3<f32>(1e-4)); let k = abs((hy - (lo + hi) * 0.5) / e); let far = max(k.x, max(k.y, k.z));
    let ht = select(hy, (lo + hi) * 0.5 + (hy - (lo + hi) * 0.5) / far, far > 1.0); // clip toward the box centre, keeping the hue
    let motion = length(uv * vec2<f32>(size) - (vec2<f32>(p) + 0.5)); // pixels moved since last frame
    var blend = mix(u.params.y, 0.3, clamp(motion / 12.0, 0.0, 1.0)); blend = clamp(mix(blend, 0.5, clamp((far - 1.5) * 0.25, 0.0, 1.0)), 0.05, 1.0); // badly wrong history converges faster
    return vec4<f32>(from_tm(max(rgb(mix(ht, ct, blend)), vec3<f32>(0.0))), c.a);
}
