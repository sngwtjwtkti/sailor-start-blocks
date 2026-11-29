//! Sprint 006 Stage 3 — hair/fur/feather grooms. A small set of simulated guide strands drives
//! many render children by weighted blending, so a full head of hair costs a few dozen solves.
use super::xpbd::{strand, Collider, Params, Sim};
use glam::Vec3;

#[derive(Debug, Clone)]
pub struct Guide { pub sim: Sim, pub root: Vec3 }

#[derive(Debug, Clone)]
pub struct Child { pub guides: [usize; 3], pub weights: [f32; 3], pub offset: Vec3 }

#[derive(Debug, Clone)]
pub struct Groom { pub guides: Vec<Guide>, pub children: Vec<Child> }

impl Groom {
    /// Guides grow from `roots` along `dir`; every child binds to its 3 nearest guides (inverse-distance weights).
    pub fn build(roots: &[Vec3], children_roots: &[Vec3], dir: Vec3, length: f32, points: usize, params: Params) -> Self {
        let guides: Vec<Guide> = roots.iter().map(|&r| Guide { sim: strand(points, length, r, dir, 0.02, 1e-7, 5e-3, params), root: r }).collect();
        let children = children_roots.iter().map(|&p| {
            let mut idx: Vec<(usize, f32)> = roots.iter().enumerate().map(|(i, r)| (i, (*r - p).length())).collect();
            idx.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap().then(a.0.cmp(&b.0)));
            let k = idx.len().min(3);
            let mut g = [idx[0].0; 3]; let mut w = [0.0f32; 3];
            for j in 0..k { g[j] = idx[j].0; w[j] = 1.0 / (idx[j].1 + 1e-4) }
            let s: f32 = w.iter().sum();
            for x in w.iter_mut() { *x /= s }
            let blended: Vec3 = (0..3).map(|j| roots[g[j]] * w[j]).sum();
            Child { guides: g, weights: w, offset: p - blended }
        }).collect();
        Self { guides, children }
    }

    pub fn set_roots(&mut self, roots: &[Vec3]) { for (g, r) in self.guides.iter_mut().zip(roots) { g.sim.set_anchor(0, *r); g.root = *r } }
    pub fn add_collider(&mut self, c: Collider) { for g in &mut self.guides { g.sim.colliders.push(c) } }
    pub fn step(&mut self, dt: f32) { for g in &mut self.guides { g.sim.step(dt) } }

    /// Child strand points: blended guide curves carrying the child's root offset.
    pub fn child_points(&self, ci: usize) -> Vec<Vec3> {
        let c = &self.children[ci];
        let n = self.guides[c.guides[0]].sim.x.len();
        (0..n).map(|k| (0..3).map(|j| self.guides[c.guides[j]].sim.x[k] * c.weights[j]).sum::<Vec3>() + c.offset).collect()
    }
    pub fn finite(&self) -> bool { self.guides.iter().all(|g| g.sim.finite()) }
    pub fn worst_stretch(&self) -> f32 { self.guides.iter().map(|g| g.sim.max_stretch()).fold(0.0, f32::max) }
}

/// A feather: a stiff rachis strand; barbs hang off it at fixed angles and follow it rigidly.
pub fn feather(length: f32, root: Vec3, dir: Vec3, stiffness: f32, params: Params) -> Sim { strand(14, length, root, dir, 0.004, 1e-8, stiffness, params) }

#[cfg(test)]
mod tests {
    use super::*;

    fn groom() -> Groom {
        let roots: Vec<Vec3> = (0..6).map(|i| Vec3::new(i as f32 * 0.05, 1.5, 0.0)).collect();
        let kids: Vec<Vec3> = (0..40).map(|i| Vec3::new(0.0125 + i as f32 * 0.006, 1.5, 0.01)).collect();
        Groom::build(&roots, &kids, -Vec3::Y, 0.4, 14, Params { substeps: 6, iterations: 4, ..Default::default() })
    }

    #[test]
    fn children_interpolate_guides_and_stay_inside_their_hull() {
        let mut g = groom();
        for f in 0..120 {
            let sway = (f as f32 * 0.1).sin() * 0.05;
            let roots: Vec<Vec3> = (0..6).map(|i| Vec3::new(i as f32 * 0.05 + sway, 1.5, 0.0)).collect();
            g.set_roots(&roots); g.step(1.0 / 60.0);
        }
        assert!(g.finite() && g.worst_stretch() < 0.03, "stretch {}", g.worst_stretch());
        for ci in 0..g.children.len() {
            let pts = g.child_points(ci);
            let c = &g.children[ci];
            for k in 0..pts.len() {
                let lo = (0..3).map(|j| g.guides[c.guides[j]].sim.x[k].x).fold(f32::MAX, f32::min) + c.offset.x;
                let hi = (0..3).map(|j| g.guides[c.guides[j]].sim.x[k].x).fold(f32::MIN, f32::max) + c.offset.x;
                assert!(pts[k].x >= lo - 1e-5 && pts[k].x <= hi + 1e-5, "child {ci} point {k} outside guide hull");
            }
            let w: f32 = c.weights.iter().sum(); assert!((w - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn groom_collides_with_the_head() {
        let mut g = groom();
        g.add_collider(Collider::Sphere { c: Vec3::new(0.12, 1.3, 0.0), r: 0.18 });
        for _ in 0..180 { g.step(1.0 / 60.0) }
        let worst = g.guides.iter().map(|x| x.sim.penetration()).fold(0.0, f32::max);
        assert!(g.finite() && worst < 2e-3, "penetration {worst}");
    }

    #[test]
    fn stiff_feather_bends_less_than_soft() {
        let p = Params { substeps: 8, iterations: 6, ..Default::default() };
        let droop = |stiff: f32| { let mut f = feather(0.25, Vec3::new(0.0, 1.0, 0.0), Vec3::X, stiff, p); for _ in 0..240 { f.step(1.0 / 60.0) } 1.0 - f.x[13].y };
        let (soft, stiff) = (droop(0.5), droop(1e-6));
        assert!(stiff < soft, "stiff {stiff} soft {soft}");
    }
}
