// Screen-space ambient occlusion from the scene depth buffer, written to a single-channel AO target.
// Kernel and range check mirror lighting.rs (`ao_kernel`, `ao_range`); keep in sync.
struct Post { inv_view_proj: mat4x4<f32>, view_proj: mat4x4<f32>, sun_dir: vec4<f32>, eye: vec4<f32>, ao: vec4<f32>, transport: vec4<f32> };
@group(0) @binding(0) var scene_depth: texture_depth_2d;
@group(0) @binding(1) var<uniform> post: Post;
@vertex fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u); let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}
fn ao_kernel(k: u32, n: u32) -> vec3<f32> {
    let z = 1.0 - (f32(k) + 0.5) / f32(n); let r = sqrt(max(1.0 - z * z, 0.0));
    let phi = f32(k) * 2.399963; let s = (f32(k) + 1.0) / f32(n); let scale = 0.1 + 0.9 * s * s;
    return vec3<f32>(r * cos(phi), r * sin(phi), z) * scale;
}
fn ao_range(radius: f32, depth_gap: f32) -> f32 { return smoothstep(0.0, 1.0, clamp(radius / max(abs(depth_gap), 0.0001), 0.0, 1.0)); }
fn world_at(p: vec2<i32>, size: vec2<i32>) -> vec4<f32> {
    let q = clamp(p, vec2<i32>(0), size - vec2<i32>(1)); let d = textureLoad(scene_depth, q, 0);
    let ndc = vec2<f32>((f32(q.x) + 0.5) / f32(size.x) * 2.0 - 1.0, 1.0 - (f32(q.y) + 0.5) / f32(size.y) * 2.0);
    let w = post.inv_view_proj * vec4<f32>(ndc, d, 1.0);
    return vec4<f32>(w.xyz / w.w, d);
}
@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(scene_depth)); let p = vec2<i32>(pos.xy);
    let c = world_at(p, size);
    if (c.w >= 1.0 || post.ao.y <= 0.0) { return vec4<f32>(1.0); } // sky or AO disabled
    // Normal from depth neighbours (pick the smaller step on each axis so edges stay sharp).
    let px = world_at(p + vec2<i32>(1, 0), size).xyz; let nx = world_at(p - vec2<i32>(1, 0), size).xyz;
    let py = world_at(p + vec2<i32>(0, 1), size).xyz; let ny = world_at(p - vec2<i32>(0, 1), size).xyz;
    let dx = select(c.xyz - nx, px - c.xyz, distance(px, c.xyz) < distance(nx, c.xyz));
    let dy = select(c.xyz - ny, py - c.xyz, distance(py, c.xyz) < distance(ny, c.xyz));
    var n = normalize(cross(dy, dx)); if (dot(n, post.eye.xyz - c.xyz) < 0.0) { n = -n; }
    // Per-pixel rotation of the kernel (4x4 interleaved pattern, removed by the blur in the tonemap pass).
    let rot = f32((p.x & 3) * 4 + (p.y & 3)) * 0.392699;
    var t = normalize(cross(n, select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(n.x) > 0.9)));
    var b = cross(n, t); let ct = cos(rot); let st = sin(rot); let t2 = t * ct + b * st; b = cross(n, t2); t = t2;
    let radius = post.ao.x; let count = u32(post.ao.z); var occ = 0.0;
    for (var k = 0u; k < count; k++) {
        let o = ao_kernel(k, count); let sp = c.xyz + (t * o.x + b * o.y + n * o.z) * radius;
        let clip = post.view_proj * vec4<f32>(sp, 1.0); let ndc = clip.xyz / clip.w;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) { continue; }
        let hit = world_at(vec2<i32>(uv * vec2<f32>(size)), size);
        if (hit.w >= 1.0) { continue; }
        let to_eye_sample = distance(post.eye.xyz, sp); let to_eye_hit = distance(post.eye.xyz, hit.xyz);
        if (to_eye_hit < to_eye_sample - 0.02) { occ += ao_range(radius, to_eye_sample - to_eye_hit); }
    }
    let ao = clamp(1.0 - occ / f32(max(count, 1u)) * post.ao.y, 0.0, 1.0);
    return vec4<f32>(ao, ao, ao, 1.0);
}
