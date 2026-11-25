struct Post { inv_view_proj: mat4x4<f32>, view_proj: mat4x4<f32>, sun_dir: vec4<f32>, eye: vec4<f32>, ao: vec4<f32> };
@group(0) @binding(0) var hdr_scene: texture_2d<f32>;
@group(0) @binding(1) var<uniform> post: Post;
@group(0) @binding(2) var ao_map: texture_2d<f32>;
@group(0) @binding(3) var scene_depth: texture_depth_2d;
@vertex fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u); let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}
// Mirrored on the CPU by renderer::sky_radiance (tested there).
fn sky(dir: vec3<f32>) -> vec3<f32> {
    let d = normalize(dir); let l = normalize(-post.sun_dir.xyz); let up = max(d.y, 0.0);
    var c = mix(vec3<f32>(0.62, 0.74, 0.88), vec3<f32>(0.10, 0.25, 0.62), pow(up, 0.45));
    c += vec3<f32>(0.9, 0.82, 0.7) * pow(1.0 - abs(d.y), 8.0) * 0.35;
    if (d.y < 0.0) { c = mix(c, vec3<f32>(0.22, 0.24, 0.22), min(-d.y * 4.0, 1.0)); }
    let mu = max(dot(d, l), 0.0);
    c += vec3<f32>(1.0, 0.9, 0.7) * (pow(mu, 64.0) * 0.8 + select(0.0, 40.0, mu > 0.9995));
    return c;
}
fn scene(p: vec2<i32>, size: vec2<i32>) -> vec3<f32> {
    let q = clamp(p, vec2<i32>(0), size - vec2<i32>(1));
    let s = textureLoad(hdr_scene, q, 0);
    if (s.a > 0.001) { return s.rgb; }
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
        let w = exp(-f32(r * r) / 8.0); bloom += bright(scene(p + o, size)) * w; wsum += w;
    } }
    c += bloom / max(wsum, 0.0001) * 0.6;
    let mapped = clamp((c * (2.51 * c + vec3<f32>(0.03))) / (c * (2.43 * c + vec3<f32>(0.59)) + vec3<f32>(0.14)), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(mapped, 1.0);
}
