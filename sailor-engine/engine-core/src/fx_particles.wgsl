// GPU particle integration. Same math as fx::Emitter::update, so CPU and GPU agree.
struct Particle { pos: vec3<f32>, age: f32, vel: vec3<f32>, life: f32 };
struct Params { dt: f32, gravity: f32, drag: f32, count: u32 };

@group(0) @binding(0) var<storage, read_write> particles: array<Particle>;
@group(0) @binding(1) var<uniform> params: Params;

@compute @workgroup_size(64)
fn update(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= params.count) { return; }
    var p = particles[i];
    if (p.age >= p.life) { return; }
    p.vel.y = p.vel.y + params.gravity * params.dt;
    p.vel = p.vel * max(1.0 - params.drag * params.dt, 0.0);
    p.pos = p.pos + p.vel * params.dt;
    p.age = p.age + params.dt;
    particles[i] = p;
}
