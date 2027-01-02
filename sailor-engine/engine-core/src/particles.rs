//! GPU particle system: fire, smoke, sparks and dust. The CPU only spawns into a ring buffer; a compute pass integrates every particle
//! (buoyancy, curl-noise turbulence, wind, drag, terrain collision) and a soft billboard pass draws them with proper occlusion.
use glam::Vec3;
use crate::fx::Rng;

pub const MAX_PARTICLES: usize = 32768;
#[repr(C)] #[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable, PartialEq)]
pub struct GpuP { pub pos: [f32; 3], pub age: f32, pub vel: [f32; 3], pub life: f32, pub kind: u32, pub size: f32, pub seed: f32, pub pad: f32 }
#[derive(Copy, Clone, Debug, PartialEq, Eq)] #[repr(u32)] pub enum Kind { Fire = 0, Smoke = 1, Spark = 2, Dust = 3, /// Water thrown up by a splash or a bow.
    Spray = 4, /// A standing sheet of fire; `size` is its height.
    Flame = 5, /// A still, soft halo round a lamp.
    Glow = 6 }

pub struct ParticleSystem { rng: Rng, cursor: usize, pending: Vec<(usize, GpuP)>, acc: [f32; 4], pub wind: Vec3, pub spawned: u64 }
impl ParticleSystem {
    pub fn new(seed: u64) -> Self { Self { rng: Rng::new(seed), cursor: 0, pending: vec![], acc: [0.0; 4], wind: Vec3::new(0.8, 0.0, 0.3), spawned: 0 } }
    /// Spawns `n` particles from `pos`, thrown along `dir` within `spread` (0..1 cone width), at `speed` m/s.
    pub fn emit(&mut self, kind: Kind, pos: Vec3, dir: Vec3, spread: f32, speed: (f32, f32), life: (f32, f32), size: (f32, f32), n: u32) {
        let d = dir.normalize_or_zero(); let d = if d == Vec3::ZERO { Vec3::Y } else { d }; let a = d.any_orthonormal_vector(); let b = d.cross(a);
        for _ in 0..n {
            let (ang, r) = (self.rng.next() * std::f32::consts::TAU, self.rng.next().sqrt() * spread);
            let v = (d + (a * ang.cos() + b * ang.sin()) * r).normalize() * self.rng.range(speed.0, speed.1);
            let jitter = Vec3::new(self.rng.range(-1.0, 1.0), self.rng.range(-0.2, 0.2), self.rng.range(-1.0, 1.0)) * if matches!(kind, Kind::Flame | Kind::Glow) { 0.0 } else { 0.12 };
            let p = GpuP { pos: (pos + jitter).into(), age: 0.0, vel: v.into(), life: self.rng.range(life.0, life.1), kind: kind as u32, size: self.rng.range(size.0, size.1), seed: self.rng.next(), pad: 0.0 };
            self.pending.push((self.cursor, p)); self.cursor = (self.cursor + 1) % MAX_PARTICLES; self.spawned += 1;
        }
    }
    fn rate(&mut self, slot: usize, per_second: f32, dt: f32) -> u32 { self.acc[slot] += per_second * dt; let n = self.acc[slot].floor(); self.acc[slot] -= n; n as u32 }
    /// A burning fire at `pos`: flames, a smoke column, flying sparks. Call every frame with the frame time.
    pub fn campfire(&mut self, pos: Vec3, scale: f32, dt: f32) {
        let n = self.rate(0, 110.0, dt); self.emit(Kind::Fire, pos, Vec3::Y, 0.25, (0.6, 1.4), (0.7, 1.3), (0.28 * scale, 0.5 * scale), n);
        let n = self.rate(1, 22.0, dt); self.emit(Kind::Smoke, pos + Vec3::Y * 0.6 * scale, Vec3::Y, 0.2, (0.5, 1.0), (3.5, 6.0), (0.4 * scale, 0.7 * scale), n);
        let n = self.rate(2, 14.0, dt); self.emit(Kind::Spark, pos + Vec3::Y * 0.3 * scale, Vec3::Y, 0.7, (2.0, 5.5), (0.8, 1.8), (0.025 * scale, 0.045 * scale), n);
    }
    pub fn explosion(&mut self, pos: Vec3, scale: f32) { // drawn in this order, so the fireball sits in front of its own smoke
        self.emit(Kind::Dust, pos, Vec3::Y, 1.0, (2.5, 6.0), (0.9, 1.8), (0.7 * scale, 1.2 * scale), 22);
        self.emit(Kind::Smoke, pos + Vec3::Y * 0.6 * scale, Vec3::Y, 0.8, (2.0, 6.0), (1.8, 3.6), (0.5 * scale, 0.9 * scale), 40);
        self.emit(Kind::Fire, pos, Vec3::Y, 1.0, (0.5, 7.0), (0.45, 1.0), (0.5 * scale, 1.1 * scale), 220);
        self.emit(Kind::Spark, pos, Vec3::Y, 1.0, (6.0, 16.0), (0.8, 2.0), (0.03 * scale, 0.06 * scale), 140);
    }
    pub fn dust_puff(&mut self, pos: Vec3, scale: f32) { self.emit(Kind::Dust, pos, Vec3::Y, 0.9, (0.6, 2.0), (0.8, 1.6), (0.3 * scale, 0.6 * scale), 14); }
    pub fn pending(&self) -> usize { self.pending.len() }
    /// Writes the spawned particles into the GPU ring, coalescing consecutive slots into single uploads.
    pub fn flush(&mut self, queue: &wgpu::Queue, buf: &wgpu::Buffer) {
        if self.pending.is_empty() { return; }
        self.pending.sort_by_key(|(i, _)| *i); let mut run: Vec<GpuP> = vec![]; let mut start = 0usize;
        for (i, p) in self.pending.drain(..).collect::<Vec<_>>() {
            if !run.is_empty() && i != start + run.len() { queue.write_buffer(buf, (start * std::mem::size_of::<GpuP>()) as u64, bytemuck::cast_slice(&run)); run.clear(); }
            if run.is_empty() { start = i; } run.push(p);
        }
        if !run.is_empty() { queue.write_buffer(buf, (start * std::mem::size_of::<GpuP>()) as u64, bytemuck::cast_slice(&run)); }
    }
    pub fn take_pending(&mut self) -> Vec<(usize, GpuP)> { std::mem::take(&mut self.pending) }
}
/// Compute-shader source: the terrain mirrors from shader.wgsl (for ground collision) followed by the particle update.
pub fn sim_source() -> String { let sh = crate::terrain::shader_text(); let a = sh.find("// --- Mirrors of terrain.rs").unwrap(); let b = sh.find("fn wave_grad").unwrap(); format!("{}\n{}", &sh[a..b], include_str!("particles_sim.wgsl")) }
/// Draw-shader source: the Globals block from shader.wgsl (group 0) followed by the billboard shader.
pub fn draw_source() -> String { let sh = crate::terrain::shader_text(); let b = sh.find("@group(0) @binding(1)").unwrap(); format!("{}\n@group(0) @binding(1) var<storage, read> bones: array<mat4x4<f32>>;\n{}", &sh[..b], include_str!("particles_draw.wgsl")) }

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn layout_is_gpu_aligned() { assert_eq!(std::mem::size_of::<GpuP>(), 48); assert_eq!(std::mem::offset_of!(GpuP, kind), 32); }
    #[test] fn emission_rates_are_frame_rate_independent_and_the_ring_wraps() {
        let mut a = ParticleSystem::new(1); let mut b = ParticleSystem::new(1);
        for _ in 0..60 { a.campfire(Vec3::ZERO, 1.0, 1.0 / 60.0); } for _ in 0..30 { b.campfire(Vec3::ZERO, 1.0, 1.0 / 30.0); }
        let (na, nb) = (a.pending(), b.pending()); assert!((na as i32 - nb as i32).abs() <= 4, "{na} vs {nb}");
        let mut c = ParticleSystem::new(2); for _ in 0..(MAX_PARTICLES / 200 + 3) { c.explosion(Vec3::ZERO, 1.0); }
        assert!(c.take_pending().iter().all(|(i, _)| *i < MAX_PARTICLES)); assert!(c.spawned as usize > MAX_PARTICLES);
    }
    #[test] fn every_kind_spawns_with_positive_life_and_size() {
        let mut s = ParticleSystem::new(3); s.explosion(Vec3::new(1.0, 2.0, 3.0), 1.0); s.dust_puff(Vec3::ZERO, 1.0);
        let p = s.take_pending(); for k in 0..4u32 { assert!(p.iter().any(|(_, q)| q.kind == k), "kind {k}"); }
        assert!(p.iter().all(|(_, q)| q.life > 0.0 && q.size > 0.0 && q.vel.iter().all(|v| v.is_finite())));
    }
    #[test] fn gpu_particles_rise_collide_with_the_terrain_and_expire() {
        let instance = wgpu::Instance::default();
        let Some(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else { eprintln!("no GPU adapter: particle test skipped"); return };
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default(), None)).unwrap();
        use wgpu::util::DeviceExt;
        let h0 = crate::terrain::height(10.0, 10.0);
        let mk = |kind: Kind, y: f32, vel: [f32; 3], life: f32| GpuP { pos: [10.0, y, 10.0], age: 0.0, vel, life, kind: kind as u32, size: 0.3, seed: 0.5, pad: 0.0 };
        let init = [mk(Kind::Fire, h0 + 1.0, [0.0; 3], 3.0), mk(Kind::Spark, h0 + 2.0, [0.0, -6.0, 0.0], 5.0), mk(Kind::Smoke, h0 + 1.0, [0.0; 3], 0.2)];
        let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&init), usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST });
        let uni = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 32, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(sim_source().into()) });
        let pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("update"), compilation_options: Default::default(), cache: None });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: uni.as_entire_binding() }] });
        let read = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 144, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut min_spark_gap = f32::MAX;
        for step in 0..150 {
            queue.write_buffer(&uni, 0, bytemuck::cast_slice(&[1.0f32 / 60.0, step as f32 / 60.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0]));
            let mut enc = device.create_command_encoder(&Default::default());
            { let mut pass = enc.begin_compute_pass(&Default::default()); pass.set_pipeline(&pipe); pass.set_bind_group(0, &bg, &[]); pass.dispatch_workgroups(1, 1, 1); }
            if step == 149 || step % 10 == 9 { enc.copy_buffer_to_buffer(&buf, 0, &read, 0, 144); queue.submit([enc.finish()]);
                let s = read.slice(..); s.map_async(wgpu::MapMode::Read, |r| r.unwrap()); device.poll(wgpu::Maintain::Wait);
                let d: Vec<GpuP> = bytemuck::cast_slice(&s.get_mapped_range()).to_vec(); read.unmap();
                let g = crate::terrain::height(d[1].pos[0], d[1].pos[2]); min_spark_gap = min_spark_gap.min(d[1].pos[1] - g);
                if step == 149 { assert!(d[0].pos[1] > h0 + 1.5, "fire should rise, y={}", d[0].pos[1]); assert!(d[2].age > 0.0 && d[2].age <= d[2].life + 0.02, "smoke aged {} / {}", d[2].age, d[2].life); }
            } else { queue.submit([enc.finish()]); }
        }
        assert!(min_spark_gap > -0.05, "a spark fell through the terrain by {min_spark_gap}");
    }
}
