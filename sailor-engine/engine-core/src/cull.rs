//! Visibility and level-of-detail for object instances: bounding spheres, frustum culling against any view-projection
//! (camera or a shadow cascade), and vertex-clustering LODs that reuse the original vertex buffer (no new vertices).
use glam::{Mat4, Vec3, Vec4};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)] pub struct Bound { pub centre: Vec3, pub radius: f32 }
impl Bound {
    /// Sphere around the vertex bounding box (tight enough for culling, stable under rotation).
    pub fn of(positions: impl Iterator<Item = [f32; 3]>) -> Bound {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)); let mut any = false;
        for p in positions { let p = Vec3::from(p); if !p.is_finite() { continue; } lo = lo.min(p); hi = hi.max(p); any = true; }
        if !any { return Bound { centre: Vec3::ZERO, radius: f32::MAX }; }
        Bound { centre: (lo + hi) * 0.5, radius: ((hi - lo) * 0.5).length() }
    }
    /// World-space sphere for an instance transform (uniform bound on non-uniform scale: the largest axis).
    pub fn transformed(&self, m: &Mat4) -> Bound {
        let s = m.x_axis.truncate().length().max(m.y_axis.truncate().length()).max(m.z_axis.truncate().length());
        Bound { centre: m.transform_point3(self.centre), radius: self.radius * s }
    }
}

/// The six clip planes of a view-projection (depth range 0..1), normals pointing inward.
pub struct Frustum { planes: [Vec4; 6] }
impl Frustum {
    pub fn from_view_proj(m: &Mat4) -> Frustum {
        let (r0, r1, r2, r3) = (m.row(0), m.row(1), m.row(2), m.row(3));
        let mut planes = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2];
        for p in &mut planes { let l = p.truncate().length(); if l > 0.0 { *p /= l; } }
        Frustum { planes }
    }
    pub fn sphere_visible(&self, b: &Bound) -> bool {
        if !b.radius.is_finite() || b.radius > 1.0e6 { return true; }
        self.planes.iter().all(|p| p.truncate().dot(b.centre) + p.w >= -b.radius)
    }
}

/// Which detail level to draw: 0 = full, then coarser as the object covers less of the view.
pub fn lod_for(radius: f32, distance: f32, levels: usize) -> usize {
    let r = radius / distance.max(0.01);
    let want = if r > 0.05 { 0 } else if r > 0.016 { 1 } else { 2 };
    want.min(levels)
}

/// Vertex-clustering decimation: vertices in one `cell`-sized grid cell collapse onto the first vertex seen there;
/// triangles that degenerate are dropped. The result indexes the ORIGINAL vertex buffer.
pub fn cluster_lod(positions: &[[f32; 3]], indices: &[u32], cell: f32) -> Vec<u32> {
    let mut rep: HashMap<(i32, i32, i32), u32> = HashMap::new(); let mut map = vec![0u32; positions.len()];
    for (i, p) in positions.iter().enumerate() {
        let key = ((p[0] / cell).floor() as i32, (p[1] / cell).floor() as i32, (p[2] / cell).floor() as i32);
        map[i] = *rep.entry(key).or_insert(i as u32);
    }
    let mut out = Vec::with_capacity(indices.len() / 2);
    for t in indices.chunks_exact(3) {
        let (a, b, c) = (map[t[0] as usize], map[t[1] as usize], map[t[2] as usize]);
        if a != b && b != c && a != c { out.extend([a, b, c]); }
    }
    out
}

#[cfg(test)] mod tests {
    use super::*;
    fn cam_vp() -> Mat4 { Mat4::perspective_rh(60f32.to_radians(), 16.0 / 9.0, 0.1, 200.0) * Mat4::look_at_rh(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y) }
    #[test] fn frustum_keeps_what_is_in_view_and_drops_what_is_not() {
        let f = Frustum::from_view_proj(&cam_vp());
        assert!(f.sphere_visible(&Bound { centre: Vec3::new(0.0, 0.0, -20.0), radius: 1.0 }));
        assert!(!f.sphere_visible(&Bound { centre: Vec3::new(0.0, 0.0, 20.0), radius: 1.0 }), "behind the camera");
        assert!(!f.sphere_visible(&Bound { centre: Vec3::new(0.0, 0.0, -500.0), radius: 1.0 }), "beyond far");
        assert!(!f.sphere_visible(&Bound { centre: Vec3::new(300.0, 0.0, -20.0), radius: 1.0 }), "far to the side");
        assert!(f.sphere_visible(&Bound { centre: Vec3::new(21.0, 0.0, -20.0), radius: 8.0 }), "a big sphere straddling the edge stays");
    }
    #[test] fn orthographic_cascade_volumes_cull_too() {
        let m = Mat4::orthographic_rh(-10.0, 10.0, -10.0, 10.0, -50.0, 50.0);
        let f = Frustum::from_view_proj(&m);
        assert!(f.sphere_visible(&Bound { centre: Vec3::new(0.0, 0.0, 0.0), radius: 1.0 }));
        assert!(!f.sphere_visible(&Bound { centre: Vec3::new(40.0, 0.0, 0.0), radius: 1.0 }));
    }
    #[test] fn instance_bounds_follow_scale_and_translation() {
        let b = Bound::of([[-1.0, 0.0, 0.0], [1.0, 2.0, 0.0]].into_iter()); assert!((b.radius - 2f32.sqrt()).abs() < 1e-5);
        let w = b.transformed(&Mat4::from_scale_rotation_translation(Vec3::splat(3.0), glam::Quat::IDENTITY, Vec3::new(10.0, 0.0, 0.0)));
        assert!((w.radius - 3.0 * 2f32.sqrt()).abs() < 1e-4 && (w.centre - Vec3::new(10.0, 3.0, 0.0)).length() < 1e-4);
    }
    #[test] fn lod_gets_coarser_with_distance_and_respects_available_levels() {
        assert_eq!(lod_for(2.0, 10.0, 2), 0); assert_eq!(lod_for(2.0, 60.0, 2), 1); assert_eq!(lod_for(2.0, 400.0, 2), 2); assert_eq!(lod_for(2.0, 400.0, 0), 0);
    }
    #[test] fn clustering_shrinks_a_dense_grid_without_inventing_vertices() {
        let n = 33usize; let mut pos = vec![]; for z in 0..n { for x in 0..n { pos.push([x as f32 * 0.1, 0.0, z as f32 * 0.1]); } }
        let mut idx = vec![]; for z in 0..n - 1 { for x in 0..n - 1 { let a = (z * n + x) as u32; let b = a + 1; let c = a + n as u32; let d = c + 1; idx.extend([a, c, b, b, c, d]); } }
        let lod = cluster_lod(&pos, &idx, 0.4);
        assert!(!lod.is_empty() && lod.len() < idx.len() / 4, "{} -> {}", idx.len(), lod.len());
        assert!(lod.iter().all(|i| (*i as usize) < pos.len()) && lod.len() % 3 == 0);
    }
}
