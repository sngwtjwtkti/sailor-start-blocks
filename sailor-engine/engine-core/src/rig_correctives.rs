//! Production-style body deformation helpers: pose-space deformation (RBF corrective shapes driven by
//! a joint's rotation) and twist-bone distribution along a limb. Pure, deterministic, f64 solve.
//! Correctives are SCULPTED/BAKED data (from a sculptor, a physics sim or scan); this module stores and
//! interpolates them, it does not invent anatomy.
use glam::{Quat, Vec3};

/// A joint rotation as a 3-vector (rotation vector / scaled axis).
pub fn pose_of(q: Quat) -> [f32; 3] { let v = q.normalize().to_scaled_axis(); [v.x, v.y, v.z] }

fn dist(a: &[f32; 3], b: &[f32; 3]) -> f64 { (0..3).map(|i| ((a[i] - b[i]) as f64).powi(2)).sum::<f64>().sqrt() }

pub struct Psd { poses: Vec<[f32; 3]>, w: Vec<Vec<[f64; 3]>>, sigma: f64, verts: usize }

impl Psd {
    /// `exemplars`: (joint pose, per-vertex corrective offset in rest space). The rest pose with zero
    /// offset is always added, so the corrective vanishes at rest. Gaussian RBF, width `sigma` (radians).
    pub fn solve(exemplars: &[([f32; 3], Vec<Vec3>)], sigma: f32) -> Result<Self, String> {
        let verts = exemplars.first().ok_or("no exemplars")?.1.len();
        if exemplars.iter().any(|e| e.1.len() != verts) { return Err("exemplar vertex counts differ".into()); }
        if !(sigma.is_finite() && sigma > 0.0) { return Err("sigma must be > 0".into()); }
        let mut poses = vec![[0.0f32; 3]]; let mut d: Vec<&[Vec3]> = Vec::new(); let zero = vec![Vec3::ZERO; verts]; d.push(&zero);
        for (p, v) in exemplars {
            if poses.iter().any(|q| dist(q, p) < 1e-6) { return Err("duplicate exemplar pose".into()); }
            poses.push(*p); d.push(v);
        }
        let n = poses.len(); let s = sigma as f64;
        let phi = |r: f64| (-(r / s).powi(2)).exp();
        // A W = D with A_ij = phi(|p_i - p_j|) + tiny ridge; one LU for all vertices.
        let mut a = vec![vec![0.0f64; n]; n];
        for i in 0..n { for j in 0..n { a[i][j] = phi(dist(&poses[i], &poses[j])) + if i == j { 1e-9 } else { 0.0 }; } }
        let mut b: Vec<Vec<[f64; 3]>> = (0..n).map(|i| d[i].iter().map(|v| [v.x as f64, v.y as f64, v.z as f64]).collect()).collect();
        for c in 0..n {
            let piv = (c..n).max_by(|&x, &y| a[x][c].abs().partial_cmp(&a[y][c].abs()).unwrap()).unwrap();
            if a[piv][c].abs() < 1e-12 { return Err("exemplar poses are degenerate for this sigma".into()); }
            a.swap(c, piv); b.swap(c, piv);
            for r in 0..n { if r != c {
                let f = a[r][c] / a[c][c];
                if f != 0.0 { for k in c..n { a[r][k] -= f * a[c][k]; } for v in 0..verts { for x in 0..3 { b[r][v][x] -= f * b[c][v][x]; } } }
            } }
        }
        for i in 0..n { for v in 0..verts { for x in 0..3 { b[i][v][x] /= a[i][i]; } } }
        Ok(Self { poses, w: b, sigma: s, verts })
    }
    pub fn vertex_count(&self) -> usize { self.verts }
    pub fn eval(&self, pose: [f32; 3]) -> Vec<Vec3> {
        let k: Vec<f64> = self.poses.iter().map(|p| (-(dist(p, &pose) / self.sigma).powi(2)).exp()).collect();
        (0..self.verts).map(|v| {
            let mut o = [0.0f64; 3];
            for (i, ki) in k.iter().enumerate() { for x in 0..3 { o[x] += ki * self.w[i][v][x]; } }
            Vec3::new(o[0] as f32, o[1] as f32, o[2] as f32)
        }).collect()
    }
}

/// Split a bone's twist about `axis` across `n` twist joints: joint k carries (k+1)/n of the twist
/// (the last one equals the full twist, so the wrist/hand sees the whole roll and the shoulder none).
pub fn twist_chain(q: Quat, axis: Vec3, n: usize) -> Vec<Quat> {
    let tw = crate::rig::solve::twist(q, axis);
    (0..n).map(|k| Quat::IDENTITY.slerp(tw, (k + 1) as f32 / n as f32)).collect()
}
/// Forearm: twist comes from the hand, distributed back up (elbow side carries none).
pub fn twist_from_end(end: Quat, axis: Vec3, n: usize) -> Vec<Quat> {
    let tw = crate::rig::solve::twist(end, axis);
    (0..n).map(|k| Quat::IDENTITY.slerp(tw, k as f32 / (n.max(2) - 1) as f32)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(x: f32) -> Vec3 { Vec3::new(x, 0.0, 0.0) }
    #[test] fn psd_reproduces_exemplars_and_vanishes_at_rest() {
        let ex = vec![([1.0, 0.0, 0.0], vec![v(0.01), v(-0.02)]), ([0.0, 1.5, 0.0], vec![v(0.03), v(0.04)]), ([0.7, 0.7, 0.0], vec![v(-0.01), v(0.0)])];
        let p = Psd::solve(&ex, 1.0).unwrap();
        for (pose, off) in &ex { let o = p.eval(*pose); for (a, b) in o.iter().zip(off) { assert!((*a - *b).length() < 1e-5, "{a:?} vs {b:?}"); } }
        assert!(p.eval([0.0; 3]).iter().all(|d| d.length() < 1e-5));
    }
    #[test] fn psd_is_smooth_between_poses() {
        let p = Psd::solve(&[([1.0, 0.0, 0.0], vec![v(0.05)])], 0.8).unwrap();
        let mut prev = 0.0f32; let mut maxstep = 0.0f32;
        for i in 0..=100 { let x = p.eval([i as f32 / 100.0, 0.0, 0.0])[0].x; if i > 0 { maxstep = maxstep.max((x - prev).abs()); } prev = x; }
        assert!(maxstep < 0.003, "step {maxstep}"); assert!((prev - 0.05).abs() < 1e-5);
    }
    #[test] fn psd_rejects_bad_input() {
        assert!(Psd::solve(&[], 1.0).is_err());
        assert!(Psd::solve(&[([1.0, 0.0, 0.0], vec![v(0.0)]), ([1.0, 0.0, 0.0], vec![v(0.0)])], 1.0).is_err());
        assert!(Psd::solve(&[([1.0, 0.0, 0.0], vec![v(0.0)]), ([2.0, 0.0, 0.0], vec![v(0.0), v(0.0)])], 1.0).is_err());
        assert!(Psd::solve(&[([1.0, 0.0, 0.0], vec![v(0.0)])], 0.0).is_err());
    }
    #[test] fn twist_distributes_monotonically_and_sums_to_full() {
        let q = Quat::from_axis_angle(Vec3::X, 1.2) * Quat::from_axis_angle(Vec3::Y, 0.4);
        let ch = twist_chain(q, Vec3::X, 4);
        let ang: Vec<f32> = ch.iter().map(|c| c.to_scaled_axis().x.abs()).collect();
        assert!(ang.windows(2).all(|w| w[1] > w[0]));
        let full = crate::rig::solve::twist(q, Vec3::X).to_scaled_axis().x.abs();
        assert!((ang[3] - full).abs() < 1e-4);
        let up = twist_from_end(q, Vec3::X, 3); assert!(up[0].to_scaled_axis().length() < 1e-5);
        assert!((up[2].to_scaled_axis().x.abs() - full).abs() < 1e-4);
    }
}
