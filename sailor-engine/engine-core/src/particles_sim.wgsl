// GPU particle simulation (appended after the terrain mirrors from shader.wgsl so particles can collide with the real ground height).
struct P { pos: vec3<f32>, age: f32, vel: vec3<f32>, life: f32, kind: u32, size: f32, seed: f32, pad: f32 };
struct SimU { a: vec4<f32>, wind: vec4<f32> }; // a = (dt, time, count, 0)
@group(0) @binding(0) var<storage, read_write> parts: array<P>;
@group(0) @binding(1) var<uniform> su: SimU;
fn ph3(p: vec3<f32>) -> f32 { return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453); }
fn pn3(p: vec3<f32>) -> f32 {
    let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(mix(ph3(i), ph3(i + vec3<f32>(1.0, 0.0, 0.0)), u.x), mix(ph3(i + vec3<f32>(0.0, 1.0, 0.0)), ph3(i + vec3<f32>(1.0, 1.0, 0.0)), u.x), u.y),
               mix(mix(ph3(i + vec3<f32>(0.0, 0.0, 1.0)), ph3(i + vec3<f32>(1.0, 0.0, 1.0)), u.x), mix(ph3(i + vec3<f32>(0.0, 1.0, 1.0)), ph3(i + vec3<f32>(1.0, 1.0, 1.0)), u.x), u.y), u.z);
}
// Divergence-free turbulence: curl of a vector potential built from three offset noise fields.
fn curl(p: vec3<f32>) -> vec3<f32> {
    let e = 0.35;
    let dx = vec3<f32>(e, 0.0, 0.0); let dy = vec3<f32>(0.0, e, 0.0); let dz = vec3<f32>(0.0, 0.0, e);
    let o1 = vec3<f32>(31.4, 17.2, 5.9); let o2 = vec3<f32>(11.1, 47.3, 23.7);
    let a_y = (pn3(p + dy) - pn3(p - dy)); let a_z = (pn3(p + dz) - pn3(p - dz));
    let b_x = (pn3(p + o1 + dx) - pn3(p + o1 - dx)); let b_z = (pn3(p + o1 + dz) - pn3(p + o1 - dz));
    let c_x = (pn3(p + o2 + dx) - pn3(p + o2 - dx)); let c_y = (pn3(p + o2 + dy) - pn3(p + o2 - dy));
    return vec3<f32>(c_y - b_z, a_z - c_x, b_x - a_y) / (2.0 * e);
}
@compute @workgroup_size(64) fn update(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x; if (f32(i) >= su.a.z) { return; }
    var p = parts[i]; if (p.age >= p.life) { return; }
    let dt = su.a.x; let t = p.age / p.life;
    var acc = vec3<f32>(0.0); var drag = 1.0; var turb = 0.0; var buoy = 0.0;
    switch (p.kind) {
        case 0u: { buoy = 3.2 * (1.0 - t); turb = 2.6; drag = 1.1; }                       // fire: rises fast, cools, churns
        case 1u: { buoy = 0.9; turb = 1.5 + t * 1.2; drag = 0.45; acc += su.wind.xyz; }    // smoke: slow, swirling, pushed by wind
        case 2u: { acc.y = -9.8; turb = 0.25; drag = 0.25; }                               // spark: ballistic
        case 4u: { acc.y = -9.8; turb = 0.4; drag = 0.45; }                                // spray: falls back into the sea
        case 5u, 6u: { drag = 60.0; }                                                          // flame sheet: stays where it burns
        default: { buoy = 0.15; turb = 0.7; drag = 1.8; acc += su.wind.xyz * 0.6; }        // dust
    }
    acc.y += buoy;
    acc += curl(p.pos * 0.9 + vec3<f32>(0.0, su.a.y * 0.6, 0.0) + vec3<f32>(p.seed * 13.0)) * turb;
    p.vel = (p.vel + acc * dt) * max(1.0 - drag * dt, 0.0);
    p.pos += p.vel * dt; p.age += dt;
    let h = t_height(p.pos.x, p.pos.z);
    if (p.pos.y < h + 0.02) {
        if (p.kind == 2u) { p.pos.y = h + 0.02; p.vel.y = abs(p.vel.y) * 0.35; p.vel.x *= 0.7; p.vel.z *= 0.7; }
        else { p.pos.y = h + 0.02; p.vel.y = max(p.vel.y, 0.0) * 0.2; }
    }
    parts[i] = p;
}
