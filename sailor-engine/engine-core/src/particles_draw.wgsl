// Camera-facing soft particles: fire (hot additive-ish glow), smoke (lit, growing), sparks (velocity-stretched), dust.
struct P { pos: vec3<f32>, age: f32, vel: vec3<f32>, life: f32, kind: u32, size: f32, seed: f32, pad: f32 };
struct DrawU { right: vec4<f32>, up: vec4<f32>, params: vec4<f32> }; // params = (near, far, soft metres, time)
@group(1) @binding(0) var<storage, read> parts: array<P>;
@group(1) @binding(1) var<uniform> du: DrawU;
@group(1) @binding(2) var scene_depth: texture_depth_2d;
struct VOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) col: vec4<f32>, @location(2) soft: vec2<f32>, @location(3) seed: f32 };
fn lin_depth(z: f32) -> f32 { return du.params.x * du.params.y / (du.params.y - z * (du.params.y - du.params.x)); }
@vertex fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    var o: VOut; let p = parts[ii];
    o.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0); o.uv = vec2<f32>(0.0); o.col = vec4<f32>(0.0); o.soft = vec2<f32>(0.0); o.seed = p.seed;
    if (p.age >= p.life) { return o; }
    let t = clamp(p.age / p.life, 0.0, 1.0);
    var corners = array<vec2<f32>, 6>(vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    let c = corners[vi]; var size = p.size; var col = vec3<f32>(1.0); var alpha = 1.0;
    let r = du.right.xyz; let u = du.up.xyz; var ax = r; var ay = u;
    switch (p.kind) {
        case 0u: { // fire
            size *= 0.5 + 0.8 * sin(3.14159 * min(t * 1.4, 1.0)) + 0.2;
            col = mix(mix(vec3<f32>(5.5, 4.0, 1.6), vec3<f32>(3.0, 1.0, 0.18), smoothstep(0.0, 0.35, t)), vec3<f32>(0.55, 0.08, 0.01), smoothstep(0.35, 1.0, t));
            alpha = 0.55 * (1.0 - t) * smoothstep(0.0, 0.06, t);
        }
        case 1u: { // smoke: lit by sun and sky, darker toward the core
            size *= 1.0 + 3.2 * t;
            let lit = pow(g.sky.rgb, vec3<f32>(2.2)) * 1.25 * 0.55 + g.sun_color.rgb * 0.06; col = lit * mix(0.35, 0.75, smoothstep(0.0, 0.8, t)) + vec3<f32>(0.20, 0.075, 0.02) * NIGHT * pow(1.0 - t, 4.0);
            alpha = mix(0.24, 0.10, NIGHT) * (1.0 - t) * smoothstep(0.0, 0.12, t);
        }
        case 2u: { // spark: stretched along its screen-space velocity
            let v = vec2<f32>(dot(p.vel, r), dot(p.vel, u)); let sp = length(v); let d2 = select(vec2<f32>(1.0, 0.0), v / sp, sp > 1e-3);
            let stretch = 1.0 + sp * 0.07; ax = (r * d2.x + u * d2.y) * stretch; ay = (-r * d2.y + u * d2.x) * 0.35;
            col = mix(vec3<f32>(9.0, 5.5, 1.8), vec3<f32>(3.0, 0.7, 0.1), t); alpha = 1.0 - t * t;
        }
        case 4u: { // spray: bright droplets that spread as they fall
            size *= 1.0 + 2.0 * t; col = pow(g.sky.rgb, vec3<f32>(2.2)) * 1.25 * 0.55 + g.sun_color.rgb * 0.16; alpha = 0.42 * (1.0 - t) * smoothstep(0.0, 0.05, t);
        }
        case 5u: { // flame: one upright sheet per fire, fading into the next one; `size` is its height
            alpha = pow(sin(3.14159 * t), 2.0); let flat = normalize(vec3<f32>(r.x, 0.0, r.z) + vec3<f32>(1e-5, 0.0, 0.0)); ax = flat * 0.62; ay = vec3<f32>(0.0, 1.0, 0.0);
            o.seed = fract(p.pos.x * 3.17 + p.pos.z * 7.31); let w = p.pos + ax * c.x * size + ay * (c.y * 0.5 + 0.42) * size; o.pos = g.view_proj * vec4<f32>(w, 1.0); o.uv = c; o.col = vec4<f32>(1.0, 1.0, 1.0, alpha); o.soft = vec2<f32>(0.1, 5.0); return o;
        }
        case 6u: { // halo: two cross-fading copies add up to a steady light
            col = vec3<f32>(1.0, 0.58, 0.24) * 0.17; alpha = pow(sin(3.14159 * t), 2.0);
        }
        default: { // dust
            size *= 1.0 + 1.6 * t; col = pow(g.sky.rgb, vec3<f32>(2.2)) * 1.25 * 0.5 + g.sun_color.rgb * 0.045 + vec3<f32>(0.05, 0.035, 0.02); alpha = 0.18 * (1.0 - t);
        }
    }
    let world = p.pos + (ax * c.x + ay * c.y) * size;
    o.pos = g.view_proj * vec4<f32>(world, 1.0); o.uv = c; o.col = vec4<f32>(col, alpha); o.soft = vec2<f32>(size, f32(p.kind));
    return o;
}
fn ph2(p: vec2<f32>) -> f32 { return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453); }
fn puff_noise(p: vec2<f32>) -> f32 { let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f); return mix(mix(ph2(i), ph2(i + vec2<f32>(1.0, 0.0)), u.x), mix(ph2(i + vec2<f32>(0.0, 1.0)), ph2(i + vec2<f32>(1.0, 1.0)), u.x), u.y); }
struct FOut { @location(0) color: vec4<f32>, @location(1) cover: vec4<f32> };
/// Tongues of fire: noise that climbs, pulls the sheet sideways more the higher it gets, and eats it away toward the top.
fn flame(i: VOut) -> FOut {
    var o: FOut; let t = du.params.w; let s = i.seed * 57.0; let y = i.uv.y * 0.5 + 0.5; let gust = sin(t * 2.1 + s) * 0.10 + sin(t * 5.3 + s * 1.7) * 0.05;
    let n1 = puff_noise(vec2<f32>(i.uv.x * 1.6 + s, y * 2.1 - t * 2.3)); let n2 = puff_noise(vec2<f32>(i.uv.x * 3.9 - s, y * 4.6 - t * 3.9)); let n3 = puff_noise(vec2<f32>(i.uv.x * 9.0 + s * 2.0, y * 9.5 - t * 6.0)); let n = n1 * 0.55 + n2 * 0.30 + n3 * 0.15;
    let x = i.uv.x + (n1 - 0.5) * 1.15 * y + (n2 - 0.5) * 0.42 * y - gust * y * y * 1.6; let wide = 0.60 * pow(max(1.0 - y, 0.0), 0.62) * smoothstep(-0.02, 0.16, y) + 0.02;
    let body = 1.0 - abs(x) / wide; let heat = body * 1.15 + (n - 0.5) * 1.5 - y * 0.55; let a = smoothstep(0.02, 0.42, heat); if (a <= 0.003) { discard; }
    let hot = clamp(heat * 1.1 + 0.25 * (1.0 - y), 0.0, 1.0); var c = mix(vec3<f32>(0.5, 0.045, 0.005), vec3<f32>(1.35, 0.31, 0.03), smoothstep(0.05, 0.42, hot)); c = mix(c, vec3<f32>(1.9, 0.92, 0.22), smoothstep(0.40, 0.85, hot)); c = mix(c, vec3<f32>(0.25, 0.42, 1.0), smoothstep(0.10, 0.0, y) * 0.5);
    let z = textureLoad(scene_depth, vec2<i32>(i.pos.xy), 0); let fade = clamp((lin_depth(z) - lin_depth(i.pos.z) + 0.25) / 0.3, 0.0, 1.0); let k = a * i.col.a * fade;
    o.color = vec4<f32>(c * k, k * 0.35 * smoothstep(0.3, 0.8, hot)); o.cover = vec4<f32>(k, 0.0, 0.0, k); return o;
}
@fragment fn fs(i: VOut) -> FOut {
    var o: FOut;
    if (i.soft.y > 5.5) { let r2 = dot(i.uv, i.uv); if (r2 >= 1.0) { discard; } var h: FOut; let zz = textureLoad(scene_depth, vec2<i32>(i.pos.xy), 0); let f = clamp((lin_depth(zz) - lin_depth(i.pos.z) + i.soft.x * 0.5) / max(i.soft.x, 0.05), 0.0, 1.0); let k = pow(1.0 - r2, 3.0) / (1.0 + 9.0 * r2) * i.col.a * f; h.color = vec4<f32>(i.col.rgb * k, 0.0); h.cover = vec4<f32>(k * 0.3, 0.0, 0.0, k * 0.3); return h; }
    if (i.soft.y > 4.5) { return flame(i); }
    let d2 = dot(i.uv, i.uv); if (d2 >= 1.0) { discard; }
    var a = (1.0 - d2) * (1.0 - d2);
    let kind = u32(i.soft.y + 0.5);
    if (kind == 0u || kind == 1u || kind >= 3u) { // break the disc up with noise so puffs read as turbulent, not as round sprites
        let an = i.seed * 6.2832; let q = mat2x2<f32>(cos(an), sin(an), -sin(an), cos(an)) * i.uv * 1.5 + vec2<f32>(i.seed * 61.0, i.seed * 23.0);
        let n = puff_noise(q) * 0.55 + puff_noise(q * 2.3 + 7.1) * 0.3 + puff_noise(q * 5.1 + 3.7) * 0.15; a = smoothstep(0.30, 0.95, n * 0.75 + (1.0 - d2) * 0.62) * (1.0 - d2); if (kind == 0u) { a = pow(1.0 - d2, 1.6) * mix(0.45, 1.25, n); } // a fireball has no holes
    }
    // Soft particles: fade where the quad meets scene geometry.
    let z = textureLoad(scene_depth, vec2<i32>(i.pos.xy), 0);
    let fade = clamp((lin_depth(z) - lin_depth(i.pos.z)) / max(du.params.z * max(i.soft.x, 0.2), 0.05), 0.0, 1.0);
    if (kind == 1u || kind == 3u) { a *= smoothstep(0.6, 3.5, lin_depth(i.pos.z)); } // a puff around the lens must not white out the picture
    let al = clamp(i.col.a * a * fade, 0.0, 1.0);
    o.color = vec4<f32>(i.col.rgb * al, al); o.cover = vec4<f32>(al, 0.0, 0.0, al);
    return o;
}
