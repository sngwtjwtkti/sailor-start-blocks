// Spatial upscaler: Catmull-Rom resample of the internal-resolution frame to the output size, anti-ringing clamp and contrast-adaptive sharpen.
struct U { out_size: vec4<f32> }; // x,y = output pixels, z = sharpness
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var<uniform> u: U;
@vertex fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u); let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}
fn tap(p: vec2<i32>, size: vec2<i32>) -> vec3<f32> { return textureLoad(src, clamp(p, vec2<i32>(0), size - vec2<i32>(1)), 0).rgb; }
@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(src)); let sf = vec2<f32>(size);
    let pf = pos.xy / u.out_size.xy * sf - 0.5; let b = vec2<i32>(floor(pf)); let f = fract(pf);
    let wx = vec4<f32>(f.x * (-0.5 + f.x * (1.0 - 0.5 * f.x)), 1.0 + f.x * f.x * (-2.5 + 1.5 * f.x), f.x * (0.5 + f.x * (2.0 - 1.5 * f.x)), f.x * f.x * (-0.5 + 0.5 * f.x));
    let wy = vec4<f32>(f.y * (-0.5 + f.y * (1.0 - 0.5 * f.y)), 1.0 + f.y * f.y * (-2.5 + 1.5 * f.y), f.y * (0.5 + f.y * (2.0 - 1.5 * f.y)), f.y * f.y * (-0.5 + 0.5 * f.y));
    var acc = vec3<f32>(0.0);
    for (var j = 0; j < 4; j++) { for (var i = 0; i < 4; i++) { acc += tap(b + vec2<i32>(i - 1, j - 1), size) * (wx[i] * wy[j]); } }
    let t00 = tap(b, size); let t10 = tap(b + vec2<i32>(1, 0), size); let t01 = tap(b + vec2<i32>(0, 1), size); let t11 = tap(b + vec2<i32>(1, 1), size);
    let mn = min(min(t00, t10), min(t01, t11)); let mx = max(max(t00, t10), max(t01, t11));
    var c = clamp(acc, mn, mx);                                              // anti-ringing
    let avg = (t00 + t10 + t01 + t11) * 0.25;
    c = clamp(c + (c - avg) * u.out_size.z, mn - 0.02, mx + 0.02);            // sharpen within the local range
    return vec4<f32>(max(c, vec3<f32>(0.0)), 1.0);
}
