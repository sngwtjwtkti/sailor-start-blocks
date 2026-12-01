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
fn hist_px(p: vec2<i32>, size: vec2<i32>) -> vec4<f32> { return textureLoad(hist, clamp(p, vec2<i32>(0), size - vec2<i32>(1)), 0); }
@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(cur)); let p = vec2<i32>(pos.xy);
    let c = textureLoad(cur, p, 0);
    if (c.a <= 0.001) { return c; } // sky is analytic; it has no jitter shimmer
    // Neighbourhood box from geometry texels only (sky texels hold no colour).
    let ct = to_tm(c.rgb); var mn = ct; var mx = ct; var mean = ct; var n = 1.0;
    for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
        if (x == 0 && y == 0) { continue; }
        let s = textureLoad(cur, clamp(p + vec2<i32>(x, y), vec2<i32>(0), size - vec2<i32>(1)), 0);
        if (s.a <= 0.001) { continue; }
        let t = to_tm(s.rgb); mn = min(mn, t); mx = max(mx, t); mean += t; n += 1.0;
    } }
    if (u.params.x > 0.5) { return c; }
    let ndc = vec2<f32>((f32(p.x) + 0.5) / f32(size.x) * 2.0 - 1.0, 1.0 - (f32(p.y) + 0.5) / f32(size.y) * 2.0);
    let wp = u.inv_vp * vec4<f32>(ndc, textureLoad(depth, p, 0), 1.0); let world = wp.xyz / wp.w;
    let pc = u.prev_vp * vec4<f32>(world, 1.0); if (pc.w <= 0.0) { return c; }
    let uv = vec2<f32>(pc.x / pc.w * 0.5 + 0.5, 0.5 - pc.y / pc.w * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) { return c; }
    let px = uv * vec2<f32>(size) - 0.5; let base = vec2<i32>(floor(px)); let f = fract(px);
    let h00 = hist_px(base, size); let h10 = hist_px(base + vec2<i32>(1, 0), size); let h01 = hist_px(base + vec2<i32>(0, 1), size); let h11 = hist_px(base + vec2<i32>(1, 1), size);
    let hv = mix(mix(h00, h10, f.x), mix(h01, h11, f.x), f.y);
    if (hv.a <= 0.001) { return c; } // history here was sky: nothing valid to blend
    let ht = clamp(to_tm(hv.rgb), mn, mx);
    let motion = length(uv * vec2<f32>(size) - (vec2<f32>(p) + 0.5)); // pixels moved since last frame
    let blend = clamp(mix(u.params.y, 0.5, clamp(motion / 6.0, 0.0, 1.0)), 0.05, 1.0);
    return vec4<f32>(from_tm(mix(ht, ct, blend)), c.a);
}
