// World-space diffuse GI: a camera-centred grid of irradiance probes. Each probe traces rays against the analytic terrain, gathers sky
// (from the environment cube) or bounced sun/sky light from the terrain it hits, and stores the result as L1 spherical harmonics per colour channel.
// Appended after the terrain mirrors from shader.wgsl (t_height, t_grass_weight).
struct GiU { origin: vec4<f32>, sun: vec4<f32>, sun_color: vec4<f32>, params: vec4<f32> }; // origin.w = spacing; sun.xyz points TO the sun; params.x = slab (0..3) or 99 = all
@group(0) @binding(0) var<uniform> gi: GiU;
@group(0) @binding(1) var env: texture_cube<f32>;
@group(0) @binding(2) var env_s: sampler;
@group(0) @binding(3) var out_r: texture_storage_3d<rgba16float, write>;
@group(0) @binding(4) var out_g: texture_storage_3d<rgba16float, write>;
@group(0) @binding(5) var out_b: texture_storage_3d<rgba16float, write>;
const RAYS: u32 = 32u;
fn terrain_n(x: f32, z: f32) -> vec3<f32> { let e = 0.4; return normalize(vec3<f32>(t_height(x - e, z) - t_height(x + e, z), 2.0 * e, t_height(x, z - e) - t_height(x, z + e))); }
fn sun_visible(q: vec3<f32>) -> f32 {
    var t = 1.2;
    for (var i = 0; i < 6; i++) { let p = q + gi.sun.xyz * t; if (p.y < t_height(p.x, p.z) - 0.05) { return 0.0; } t *= 1.7; }
    return 1.0;
}
@compute @workgroup_size(4, 4, 4) fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= 32u || id.y >= 8u || id.z >= 32u) { return; }
    let idx = id.x + id.z * 32u + id.y * 1024u;
    if (gi.params.x < 50.0 && (idx % 4u) != u32(gi.params.x)) { return; }
    var pos = gi.origin.xyz + vec3<f32>(f32(id.x), f32(id.y), f32(id.z)) * gi.origin.w;
    let ground = t_height(pos.x, pos.z); if (pos.y < ground + 0.6) { pos.y = ground + 0.6; } // probes below the surface sample just above it
    var c0 = vec3<f32>(0.0); var cx = vec3<f32>(0.0); var cy = vec3<f32>(0.0); var cz = vec3<f32>(0.0);
    let rot = fract(sin(dot(vec2<f32>(f32(id.x), f32(id.z)) + f32(id.y) * 7.0, vec2<f32>(12.9898, 78.233))) * 43758.5453) * 6.2831853;
    for (var k = 0u; k < RAYS; k++) {
        let z = 1.0 - (f32(k) * 2.0 + 1.0) / f32(RAYS); let r = sqrt(max(1.0 - z * z, 0.0)); let ph = f32(k) * 2.399963 + rot;
        let d = vec3<f32>(r * cos(ph), z, r * sin(ph));
        var radiance = textureSampleLevel(env, env_s, d, 3.0).rgb; // sky unless the terrain is hit first
        var t = 0.8; var hit = false; var tprev = 0.0;
        for (var s = 0; s < 18; s++) {
            let p = pos + d * t; let h = t_height(p.x, p.z);
            if (p.y < h) { // refine the crossing with a few bisections
                var lo = tprev; var hi = t;
                for (var b = 0; b < 4; b++) { let m = 0.5 * (lo + hi); let q = pos + d * m; if (q.y < t_height(q.x, q.z)) { hi = m; } else { lo = m; } }
                let q = pos + d * hi; let n = terrain_n(q.x, q.z);
                let alb = select(mix(vec3<f32>(0.30, 0.24, 0.16), vec3<f32>(0.25, 0.25, 0.12), t_grass_weight(q.x, q.z)), gi.params.yzw, gi.params.y >= 0.0); // the game's own ground colour when it has one
                let sky_e = textureSampleLevel(env, env_s, n, 5.0).rgb;
                radiance = alb * (gi.sun_color.rgb * max(dot(n, gi.sun.xyz), 0.0) * sun_visible(q + n * 0.1) * 0.3183 + sky_e * 0.95 * gi.sun.w);
                hit = true; break;
            }
            tprev = t; t *= 1.3;
        }
        c0 += radiance; cx += radiance * d.x; cy += radiance * d.y; cz += radiance * d.z;
    }
    let w = 12.566371 / f32(RAYS); let y0 = 0.282095 * w; let y1 = 0.488603 * w; // 4*pi / N, folded into the SH basis constants
    c0 *= y0; cx *= y1; cy *= y1; cz *= y1;
    let at = vec3<i32>(id);
    textureStore(out_r, at, vec4<f32>(c0.r, cx.r, cy.r, cz.r));
    textureStore(out_g, at, vec4<f32>(c0.g, cx.g, cy.g, cz.g));
    textureStore(out_b, at, vec4<f32>(c0.b, cx.b, cy.b, cz.b));
}
