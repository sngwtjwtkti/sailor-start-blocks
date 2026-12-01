//! GPU particle update shader plus a CPU reference of the same math. The shader is validated at test time;
//! it has not been executed on a GPU here (no adapter in the build sandbox).
use bytemuck::{Pod, Zeroable};

pub const WGSL: &str = include_str!("fx_particles.wgsl");

#[repr(C)] #[derive(Copy, Clone, Debug, Pod, Zeroable, PartialEq)]
pub struct GpuParticle { pub pos: [f32; 3], pub age: f32, pub vel: [f32; 3], pub life: f32 }
#[repr(C)] #[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct GpuParams { pub dt: f32, pub gravity: f32, pub drag: f32, pub count: u32 }

pub fn step_cpu(p: &mut GpuParticle, q: &GpuParams) {
    if p.age >= p.life { return; }
    p.vel[1] += q.gravity * q.dt;
    let k = (1.0 - q.drag * q.dt).max(0.0); for v in &mut p.vel { *v *= k; }
    for i in 0..3 { p.pos[i] += p.vel[i] * q.dt; }
    p.age += q.dt;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shader_parses_and_validates() {
        let m = naga::front::wgsl::parse_str(WGSL).expect("wgsl parses");
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).expect("wgsl validates");
        assert!(m.entry_points.iter().any(|e| e.name == "update" && e.workgroup_size[0] == 64));
    }
    #[test]
    fn buffer_layout_matches_the_shader() { assert_eq!(std::mem::size_of::<GpuParticle>(), 32); assert_eq!(std::mem::size_of::<GpuParams>(), 16); }
    #[test]
    fn cpu_reference_matches_the_cpu_emitter_integration() {
        use crate::fx::{Emitter, EmitterDef}; use glam::Vec3;
        let mut e = Emitter::new(EmitterDef::sparks(), Vec3::ZERO, Vec3::Y, 3); e.burst(); e.update(0.0);
        let mut g: Vec<GpuParticle> = e.particles.iter().map(|p| GpuParticle { pos: p.pos.to_array(), age: p.age, vel: p.vel.to_array(), life: p.life }).collect();
        let q = GpuParams { dt: 1.0 / 60.0, gravity: e.def.gravity, drag: e.def.drag, count: g.len() as u32 };
        for _ in 0..6 { e.update(q.dt); for p in &mut g { step_cpu(p, &q); } }
        for (p, c) in e.particles.iter().zip(g.iter().filter(|p| p.age < p.life)) { assert!((p.pos - Vec3::from(c.pos)).length() < 1e-4, "{:?} vs {:?}", p.pos, c.pos); }
        assert!(!e.particles.is_empty());
    }
}
