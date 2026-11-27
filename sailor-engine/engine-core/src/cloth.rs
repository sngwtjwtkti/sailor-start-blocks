//! Pattern-cut garments: flat 2D panels are meshed, placed around the body, sewn edge-to-edge and draped with a
//! position-based cloth solver (stretch, shear and bend constraints, seam tension, gravity, body-SDF collision).
use crate::canon::geometry_bundle::SimulationCache;
use crate::canon::ids::content_hash;
use glam::{Vec2, Vec3};

pub struct Panel { pub width: f32, pub height: f32, pub cols: usize, pub rows: usize, pub place: Box<dyn Fn(Vec2) -> Vec3> }
/// Sew the right edge of panel `a` to the left edge of panel `b` (or any pairing of edges).
#[derive(Clone, Copy)] pub enum Edge { Left, Right, Top, Bottom }
pub struct Seam { pub a: usize, pub ea: Edge, pub b: usize, pub eb: Edge }

pub struct Cloth { pub pos: Vec<Vec3>, prev: Vec<Vec3>, pub tris: Vec<[u32; 3]>, links: Vec<(u32, u32, f32, f32)>, pub seams: Vec<(u32, u32)>, pub pinned: Vec<bool> }

fn edge_ids(p: &Panel, off: u32, e: Edge) -> Vec<u32> {
    let (c, r) = (p.cols + 1, p.rows + 1);
    match e { Edge::Left => (0..r).map(|y| off + (y * c) as u32).collect(), Edge::Right => (0..r).map(|y| off + (y * c + c - 1) as u32).collect(),
        Edge::Bottom => (0..c).map(|x| off + x as u32).collect(), Edge::Top => (0..c).map(|x| off + ((r - 1) * c + x) as u32).collect() }
}

impl Cloth {
    pub fn sew(panels: &[Panel], seams: &[Seam]) -> Result<Self, String> {
        if panels.is_empty() { return Err("at least one cloth panel is required".into()); }
        let mut total_vertices = 0usize;
        for (i, panel) in panels.iter().enumerate() {
            if !panel.width.is_finite() || !panel.height.is_finite() || panel.width <= 0.0 || panel.height <= 0.0 {
                return Err(format!("panel {i} dimensions must be finite and positive"));
            }
            if panel.cols == 0 || panel.rows == 0 || panel.cols > 1024 || panel.rows > 1024 {
                return Err(format!("panel {i} resolution must be 1..=1024 per axis"));
            }
            let count = panel.cols.checked_add(1).and_then(|c| panel.rows.checked_add(1).and_then(|r| c.checked_mul(r)))
                .ok_or_else(|| format!("panel {i} vertex count overflow"))?;
            total_vertices = total_vertices.checked_add(count).ok_or("cloth vertex count overflow")?;
            if total_vertices > 2_000_000 { return Err("cloth exceeds the 2,000,000 vertex safety limit".into()); }
        }
        for (i, seam) in seams.iter().enumerate() {
            if seam.a >= panels.len() || seam.b >= panels.len() {
                return Err(format!("seam {i} references an unknown panel"));
            }
        }
        let (mut pos, mut tris, mut links, mut offs) = (vec![], vec![], vec![], vec![]);
        for p in panels {
            let off = pos.len() as u32; offs.push(off); let c = p.cols + 1;
            let uv = |x: usize, y: usize| Vec2::new(x as f32 / p.cols as f32 * p.width, y as f32 / p.rows as f32 * p.height);
            for y in 0..=p.rows { for x in 0..=p.cols { pos.push((p.place)(uv(x, y))); } }
            let id = |x: usize, y: usize| off + (y * c + x) as u32;
            let mut link = |a: u32, b: u32, ua: Vec2, ub: Vec2, k: f32| links.push((a, b, (ua - ub).length(), k));
            for y in 0..=p.rows { for x in 0..=p.cols {
                if x < p.cols { link(id(x, y), id(x + 1, y), uv(x, y), uv(x + 1, y), 1.0); }
                if y < p.rows { link(id(x, y), id(x, y + 1), uv(x, y), uv(x, y + 1), 1.0); }
                if x < p.cols && y < p.rows { link(id(x, y), id(x + 1, y + 1), uv(x, y), uv(x + 1, y + 1), 0.6); link(id(x + 1, y), id(x, y + 1), uv(x + 1, y), uv(x, y + 1), 0.6);
                    tris.push([id(x, y), id(x + 1, y), id(x + 1, y + 1)]); tris.push([id(x, y), id(x + 1, y + 1), id(x, y + 1)]); }
                if x + 2 <= p.cols { link(id(x, y), id(x + 2, y), uv(x, y), uv(x + 2, y), 0.15); }
                if y + 2 <= p.rows { link(id(x, y), id(x, y + 2), uv(x, y), uv(x, y + 2), 0.15); }
            } }
        }
        let mut sewn = vec![];
        for s in seams {
            let (a, b) = (edge_ids(&panels[s.a], offs[s.a], s.ea), edge_ids(&panels[s.b], offs[s.b], s.eb));
            if a.len() != b.len() { return Err("seam edges have different stitch counts".into()); }
            for (x, y) in a.into_iter().zip(b) { sewn.push((x, y)); links.push((x, y, 0.0, 1.0)); }
        }
        if pos.iter().any(|p| !p.is_finite()) { return Err("non-finite panel placement".into()); }
        let n = pos.len(); Ok(Self { prev: pos.clone(), pos, tris, links, seams: sewn, pinned: vec![false; n] })
    }
    /// One substep: Verlet integration, constraint projection, then push out of the body by `thick`.
    pub fn step(&mut self, dt: f32, body: &dyn Fn(Vec3) -> f32, thick: f32, iters: u32) {
        let g = Vec3::new(0.0, -9.81, 0.0) * dt * dt;
        for i in 0..self.pos.len() { if self.pinned[i] { continue; } let p = self.pos[i]; self.pos[i] += (p - self.prev[i]) * 0.985 + g; self.prev[i] = p; }
        for _ in 0..iters {
            for &(a, b, rest, k) in &self.links { let (a, b) = (a as usize, b as usize); let d = self.pos[b] - self.pos[a]; let l = d.length();
                if l < 1e-9 { continue; } let wa = if self.pinned[a] { 0.0 } else { 1.0 }; let wb = if self.pinned[b] { 0.0 } else { 1.0 };
                if wa + wb == 0.0 { continue; } let c = d * ((l - rest) / l) * k / (wa + wb); self.pos[a] += c * wa; self.pos[b] -= c * wb; }
            for (i, p) in self.pos.iter_mut().enumerate() { if self.pinned[i] { continue; } let s = body(*p);
                if s < thick { let e = 0.0005; let n = Vec3::new(body(*p + Vec3::X * e) - body(*p - Vec3::X * e), body(*p + Vec3::Y * e) - body(*p - Vec3::Y * e), body(*p + Vec3::Z * e) - body(*p - Vec3::Z * e)).normalize_or(Vec3::Y);
                    *p += n * (thick - s); } }
        }
    }
    pub fn seam_gap(&self) -> f32 { self.seams.iter().map(|(a, b)| (self.pos[*a as usize] - self.pos[*b as usize]).length()).fold(0.0, f32::max) }

    /// Bake deterministic, topology-bound cloth samples at a fixed output rate.
    /// Every output frame is produced by a fixed number of solver substeps.
    pub fn bake_cache(
        &mut self,
        geometry_part: &str,
        frame_count: usize,
        sample_rate_hz: f32,
        substeps: u32,
        body: &dyn Fn(Vec3) -> f32,
        thick: f32,
        iters: u32,
    ) -> Result<SimulationCache, String> {
        if geometry_part.trim().is_empty() { return Err("cache geometry part is empty".into()); }
        if frame_count == 0 || frame_count > 36_000 { return Err("cache frame count must be 1..=36000".into()); }
        if !sample_rate_hz.is_finite() || !(1.0..=240.0).contains(&sample_rate_hz) {
            return Err("cache sample rate must be 1..=240 Hz".into());
        }
        if !(1..=16).contains(&substeps) || !(1..=64).contains(&iters) || !thick.is_finite() || thick < 0.0 {
            return Err("invalid cloth cache solver settings".into());
        }
        if self.pos.is_empty() || self.pos.iter().any(|p| !p.is_finite()) {
            return Err("cloth has no finite vertices to cache".into());
        }
        let dt = 1.0 / (sample_rate_hz * substeps as f32);
        let mut frames = Vec::with_capacity(frame_count);
        let mut velocities = Vec::with_capacity(frame_count);
        for _ in 0..frame_count {
            for _ in 0..substeps { self.step(dt, body, thick, iters); }
            frames.push(self.pos.iter().map(|p| p.to_array()).collect());
            velocities.push(self.pos.iter().zip(&self.prev)
                .map(|(p, prev)| ((*p - *prev) / dt).to_array()).collect());
        }
        let topology_hash = content_hash(&(&self.tris, &self.seams, &self.pinned));
        let cache = SimulationCache {
            geometry_part: geometry_part.into(),
            solver: "sailor_cloth_pbd_v1".into(),
            topology_hash,
            topology: Some(crate::canon::geometry_bundle::SimulationTopology {
                triangles: self.tris.clone(),
                seams: self.seams.iter().map(|(a, b)| [*a, *b]).collect(),
                pinned: self.pinned.clone(),
            }),
            sample_rate_hz,
            vertex_count: self.pos.len() as u32,
            frames,
            velocities,
        };
        cache.validate()?;
        Ok(cache)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A tube skirt from a front and back panel sewn at both sides, draped on a cylinder torso, waist pinned.
    fn skirt() -> (Cloth, impl Fn(Vec3) -> f32) {
        let body = |p: Vec3| Vec2::new(p.x, p.z).length() - 0.12;
        let half = |sign: f32| Panel { width: 0.42, height: 0.4, cols: 14, rows: 12, place: Box::new(move |uv: Vec2| {
            let a = (uv.x / 0.42 - 0.5) * std::f32::consts::PI; Vec3::new(a.sin() * 0.16 * sign, 1.0 - uv.y, a.cos() * 0.16 * sign) }) };
        let mut c = Cloth::sew(&[half(1.0), half(-1.0)], &[Seam { a: 0, ea: Edge::Right, b: 1, eb: Edge::Left }, Seam { a: 1, ea: Edge::Right, b: 0, eb: Edge::Left }]).unwrap();
        for i in 0..c.pos.len() { if c.pos[i].y > 0.999 { c.pinned[i] = true; } }
        for _ in 0..240 { c.step(1.0 / 240.0, &body, 0.004, 8); } (c, body)
    }
    #[test]
    fn cloth_rejects_invalid_panel_and_seam_inputs_without_panicking() {
        assert!(Cloth::sew(&[], &[]).is_err());
        let zero = Panel { width: 0.2, height: 0.2, cols: 0, rows: 2, place: Box::new(|_| Vec3::ZERO) };
        assert!(Cloth::sew(&[zero], &[]).is_err());
        let good = |x: f32| Panel { width: 0.2, height: 0.2, cols: 2, rows: 2,
            place: Box::new(move |uv| Vec3::new(x + uv.x, uv.y, 0.0)) };
        assert!(Cloth::sew(&[good(0.0)], &[Seam { a: 0, ea: Edge::Right, b: 2, eb: Edge::Left }]).is_err());
        let huge_a = Panel { width: 1.0, height: 1.0, cols: 1024, rows: 1024, place: Box::new(|_| Vec3::ZERO) };
        let huge_b = Panel { width: 1.0, height: 1.0, cols: 1024, rows: 1024, place: Box::new(|_| Vec3::ZERO) };
        assert!(Cloth::sew(&[huge_a, huge_b], &[]).is_err());
    }

    #[test] fn seams_close_and_cloth_never_enters_the_body() {
        let (c, body) = skirt(); assert!(c.seam_gap() < 0.004, "gap {}", c.seam_gap());
        assert!(c.pos.iter().all(|p| body(*p) > 0.0025));
    }
    #[test] fn cloth_hangs_under_gravity_without_overstretching() {
        let (c, _) = skirt(); let low = c.pos.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        assert!(low < 0.64 && low > 0.52, "hem at {low}");
    }
    #[test] fn draping_is_deterministic() { assert_eq!(skirt().0.pos, skirt().0.pos); }

    fn cache_panel() -> Panel {
        Panel { width: 0.2, height: 0.2, cols: 2, rows: 2,
            place: Box::new(|uv| Vec3::new(uv.x, 1.0 - uv.y, 0.0)) }
    }

    #[test]
    fn cloth_bakes_a_valid_topology_bound_cache_and_samples_it() {
        let body = |_p: Vec3| 1.0;
        let mut cloth = Cloth::sew(&[cache_panel()], &[]).unwrap();
        let cache = cloth.bake_cache("shirt", 4, 30.0, 2, &body, 0.0, 4).unwrap();
        assert_eq!(cache.vertex_count, 9);
        assert_eq!(cache.frames.len(), 4);
        assert_eq!(cache.velocities.len(), 4);
        assert!(cache.validate().is_ok());
        assert_eq!(cache.sample_positions(0.0).unwrap(), cache.frames[0]);
        assert!(cache.duration_s() > 0.09 && cache.duration_s() < 0.11);
    }

    #[test]
    fn cloth_cache_rejects_topology_drift_and_is_deterministic() {
        let body = |_p: Vec3| 1.0;
        let mut a = Cloth::sew(&[cache_panel()], &[]).unwrap();
        let mut b = Cloth::sew(&[cache_panel()], &[]).unwrap();
        let ca = a.bake_cache("shirt", 5, 30.0, 2, &body, 0.0, 4).unwrap();
        let cb = b.bake_cache("shirt", 5, 30.0, 2, &body, 0.0, 4).unwrap();
        assert_eq!(ca, cb);
        let mut broken = ca;
        broken.frames[1].pop();
        assert!(broken.validate().is_err());
    }
}
