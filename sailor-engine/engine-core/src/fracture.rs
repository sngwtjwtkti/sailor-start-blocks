//! Destruction: Voronoi fracture of a box into convex chunks (cells are the box clipped by bisector planes between seeds),
//! impact-biased seed density (finer debris near the hit), and Rapier chunk bodies that fly apart radially from the impact.
use glam::Vec3;
use rapier3d::math::Vector;
use rapier3d::prelude::{ColliderBuilder, PhysicsWorld, RigidBodyBuilder, RigidBodyHandle};

#[derive(Clone, Debug)]
pub struct Chunk { pub centre: Vec3, /// Convex hull vertices relative to `centre`.
    pub verts: Vec<Vec3>, pub volume: f32 }

fn rng(state: &mut u64) -> f32 { *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((*state >> 40) as f32) / 16777216.0 }
fn plane_vertices(planes: &[(Vec3, f32)]) -> Vec<Vec3> { // planes as n·x <= d; vertices = triple intersections inside all planes
    let mut out: Vec<Vec3> = Vec::new(); let n = planes.len();
    for i in 0..n { for j in i + 1..n { for k in j + 1..n {
        let (a, b, c) = (planes[i].0, planes[j].0, planes[k].0); let det = a.dot(b.cross(c)); if det.abs() < 1e-7 { continue; }
        let p = (b.cross(c) * planes[i].1 + c.cross(a) * planes[j].1 + a.cross(b) * planes[k].1) / det;
        if planes.iter().all(|(nn, d)| nn.dot(p) <= d + 1e-4) && !out.iter().any(|q| q.distance_squared(p) < 1e-8) { out.push(p); }
    } } }
    out
}
fn hull_volume(points: &[Vec3]) -> f32 {
    let pts: Vec<Vector> = points.iter().map(|p| Vector::new(p.x, p.y, p.z)).collect();
    ColliderBuilder::convex_hull(&pts).map(|b| b.build().mass()).unwrap_or(0.0) // unit density: mass == volume
}
/// Fractures a box (half extents) into `count` convex chunks. `impact` is in box-local space; `bias` in 0..1 packs seeds toward it.
pub fn fracture_box(half: Vec3, count: usize, impact: Vec3, bias: f32, seed: u64) -> Vec<Chunk> {
    let mut st = seed.wrapping_mul(2654435761).wrapping_add(12345); let mut seeds: Vec<Vec3> = Vec::new();
    for _ in 0..count {
        let u = Vec3::new(rng(&mut st), rng(&mut st), rng(&mut st)) * 2.0 - Vec3::ONE; let p = u * half;
        seeds.push(impact.lerp(p, 1.0 - bias * (1.0 - rng(&mut st).powi(2)))); // pulled toward the impact point
        let l = seeds.len() - 1; seeds[l] = seeds[l].clamp(-half * 0.98, half * 0.98);
    }
    let boxp = [(Vec3::X, half.x), (Vec3::NEG_X, half.x), (Vec3::Y, half.y), (Vec3::NEG_Y, half.y), (Vec3::Z, half.z), (Vec3::NEG_Z, half.z)];
    let mut chunks = Vec::new();
    for (i, s) in seeds.iter().enumerate() {
        let mut planes: Vec<(Vec3, f32)> = boxp.to_vec();
        for (j, o) in seeds.iter().enumerate() { if i == j { continue; } let n = (*o - *s).normalize_or_zero(); if n == Vec3::ZERO { continue; } planes.push((n, n.dot((*s + *o) * 0.5))); }
        let verts = plane_vertices(&planes); if verts.len() < 4 { continue; }
        let vol = hull_volume(&verts); if vol < 1e-6 { continue; }
        let centre = verts.iter().copied().sum::<Vec3>() / verts.len() as f32;
        chunks.push(Chunk { centre, verts: verts.iter().map(|v| *v - centre).collect(), volume: vol });
    }
    chunks
}

pub struct Rubble { pub world: PhysicsWorld, pub bodies: Vec<RigidBodyHandle>, pub chunks: Vec<Chunk> }
impl Rubble {
    /// Spawns the chunks of a box whose centre is at `pos`, then blasts them radially away from the impact point (world space).
    pub fn burst(chunks: Vec<Chunk>, pos: Vec3, impact_world: Vec3, speed: f32, density: f32, ground_y: f32) -> Self {
        let mut world = PhysicsWorld::new(); world.gravity = Vector::new(0.0, -9.81, 0.0); world.integration_parameters.dt = 1.0 / 120.0;
        world.insert_collider(ColliderBuilder::halfspace(rapier3d::na::Unit::new_unchecked(Vector::Y)).translation(Vector::new(0.0, ground_y, 0.0)).friction(0.8), None);
        let mut bodies = Vec::new();
        for c in &chunks {
            let wp = pos + c.centre; let dir = (wp - impact_world).normalize_or_zero(); let fall = 1.0 / (1.0 + wp.distance(impact_world));
            let b = RigidBodyBuilder::dynamic().translation(Vector::new(wp.x, wp.y, wp.z)).linvel(Vector::new(dir.x, dir.y, dir.z) * speed * (0.4 + fall) );
            let h = world.insert_body(b);
            let pts: Vec<Vector> = c.verts.iter().map(|v| Vector::new(v.x, v.y, v.z)).collect();
            if let Some(cb) = ColliderBuilder::convex_hull(&pts) { world.insert_collider(cb.density(density).friction(0.7).restitution(0.1), Some(h)); }
            bodies.push(h);
        }
        Self { world, bodies, chunks }
    }
    pub fn step(&mut self, seconds: f32) { for _ in 0..((seconds / self.world.integration_parameters.dt).round().max(1.0) as usize) { self.world.step(); } }
    pub fn centre_of(&self, i: usize) -> Vec3 { let t = self.world.bodies.get(self.bodies[i]).unwrap().translation(); Vec3::new(t.x, t.y, t.z) }
    pub fn max_speed(&self) -> f32 { self.bodies.iter().map(|h| self.world.bodies.get(*h).unwrap().linvel().length()).fold(0.0, f32::max) }
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn chunks_tile_the_box_exactly() {
        let half = Vec3::new(1.0, 0.6, 0.4); let chunks = fracture_box(half, 18, Vec3::new(0.3, 0.0, 0.0), 0.5, 7);
        let total: f32 = chunks.iter().map(|c| c.volume).sum(); let box_v = 8.0 * half.x * half.y * half.z;
        assert!(chunks.len() >= 12 && (total - box_v).abs() / box_v < 0.02, "{} chunks, volume {total} vs {box_v}", chunks.len());
        assert!(chunks.iter().all(|c| c.volume > 1e-4 && c.verts.len() >= 4));
    }
    #[test] fn impact_bias_makes_smaller_debris_near_the_hit() {
        let half = Vec3::new(2.0, 1.0, 1.0); let hit = Vec3::new(-1.5, 0.0, 0.0); let chunks = fracture_box(half, 40, hit, 0.8, 3);
        let near: Vec<f32> = chunks.iter().filter(|c| c.centre.distance(hit) < 1.0).map(|c| c.volume).collect();
        let far: Vec<f32> = chunks.iter().filter(|c| c.centre.distance(hit) > 2.5).map(|c| c.volume).collect();
        let avg = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32; assert!(!near.is_empty() && !far.is_empty());
        assert!(avg(&near) < avg(&far), "near {} far {}", avg(&near), avg(&far));
    }
    #[test] fn debris_flies_away_from_impact_lands_and_rests_above_ground() {
        let half = Vec3::new(1.0, 1.0, 1.0); let chunks = fracture_box(half, 16, Vec3::new(-1.0, 0.0, 0.0), 0.4, 11); let n = chunks.len();
        let pos = Vec3::new(0.0, 1.0, 0.0); let mut r = Rubble::burst(chunks, pos, Vec3::new(-1.0, 1.0, 0.0), 6.0, 2400.0, 0.0);
        let mean_x0: f32 = (0..n).map(|i| r.centre_of(i).x).sum::<f32>() / n as f32;
        r.step(0.5); assert!(r.max_speed().is_finite());
        for _ in 0..8 { r.step(1.0); }
        let mean_x1: f32 = (0..n).map(|i| r.centre_of(i).x).sum::<f32>() / n as f32; assert!(mean_x1 > mean_x0 + 0.5, "blast pushed debris downrange {mean_x0} -> {mean_x1}");
        for i in 0..n { assert!(r.centre_of(i).y > -0.05 && r.centre_of(i).y.is_finite(), "chunk {i} under ground: {}", r.centre_of(i).y); }
        assert!(r.max_speed() < 0.6, "debris settled: {}", r.max_speed());
    }
}
