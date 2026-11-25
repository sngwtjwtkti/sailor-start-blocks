//! Procedural UV/tangent meshes and a continuously weighted humanoid test asset.
#[cfg(test)]
use crate::animation::Rig;
use glam::Vec3;
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3], pub normal: [f32; 3], pub uv: [f32; 2], pub tangent: [f32; 4],
    pub joints: [u32; 4], pub weights: [f32; 4],
}
fn vertex(p: Vec3, n: Vec3, uv: [f32; 2], tangent: Vec3) -> Vertex {
    Vertex { pos: p.into(), normal: n.into(), uv, tangent: tangent.extend(1.0).into(), joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] }
}
pub fn cube() -> (Vec<Vertex>, Vec<u16>) {
    let (mut v, mut i) = (vec![], vec![]);
    for n in [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z] {
        let u = if n.y.abs() > 0.5 { Vec3::X } else { Vec3::Y };
        let w = n.cross(u); let b = v.len() as u16;
        for (a, c) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            v.push(vertex((n + u * a + w * c) * 0.5, n, [a * 0.5 + 0.5, c * 0.5 + 0.5], u));
        }
        i.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    (v, i)
}
pub fn crossing_quads() -> (Vec<Vertex>, Vec<u16>) {
    let mut v = vec![];
    for n in [Vec3::Z, Vec3::X] {
        let u = if n.z > 0.5 { Vec3::X } else { -Vec3::Z }; let w = n.cross(u);
        for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
            v.push(vertex(u * a + w * b, n, [a + 0.5, b + 0.5], u));
        }
    }
    (v, vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7])
}
pub fn sphere(seg: u16, rings: u16) -> (Vec<Vertex>, Vec<u16>) {
    let (mut v, mut i) = (vec![], vec![]);
    for r in 0..=rings {
        let th = r as f32 / rings as f32 * std::f32::consts::PI;
        for s in 0..=seg {
            let ph = s as f32 / seg as f32 * std::f32::consts::TAU;
            let n = Vec3::new(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin());
            v.push(vertex(n * 0.5, n, [s as f32 / seg as f32, r as f32 / rings as f32], Vec3::new(-ph.sin(), 0.0, ph.cos())));
        }
    }
    for r in 0..rings { for s in 0..seg {
        let a = r * (seg + 1) + s; let b = a + seg + 1;
        i.extend([a, a + 1, b, a + 1, b + 1, b]); // counter-clockwise from outside, so shading sees front faces
    } }
    (v, i)
}
/// Continuous watertight sculpted humanoid (see mesh_gen).
pub fn humanoid() -> (Vec<Vertex>, Vec<u32>) { crate::mesh_gen::humanoid() }
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn humanoid_has_valid_blended_weights_uvs_and_indices() {
        let (v, i) = humanoid(); assert!(v.len() > 2000);
        assert!(v.iter().any(|v| v.weights[0] > 0.0 && v.weights[1] > 0.0));
        for p in &v {
            assert!((p.weights.iter().sum::<f32>() - 1.0).abs() < 1e-6);
            assert!(p.joints.iter().all(|j| (*j as usize) < crate::character::JOINT_COUNT));
            assert!(p.pos.iter().chain(p.normal.iter()).chain(p.uv.iter()).all(|n| n.is_finite()));
        }
        assert!(i.iter().all(|n| (*n as usize) < v.len()));
    }
    #[test]
    fn weighted_vertex_deforms_when_pose_changes() {
        let (v, _) = humanoid(); let mut rig = Rig::humanoid();
        for _ in 0..20 { rig.step(1.0 / 60.0, 6.0, true, 0.0); }
        let p = v.iter().find(|p| p.joints[0] == 9 && p.weights[0] > 0.9 && p.pos[1] < 0.6 && p.pos[1] > 0.4).unwrap();
        let rest = Vec3::from(p.pos);
        let deformed = rig.skin_matrices[9].transform_point3(rest);
        assert!((deformed - rest).length() > 0.02);
    }
    #[test] fn sphere_triangles_face_outward() {
        let (v, i) = sphere(20, 12);
        for t in i.chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|k| glam::Vec3::from(v[k as usize].pos));
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            if n.length() > 1e-6 { assert!(n.dot(p[0] + p[1] + p[2]) > 0.0, "inward triangle {t:?}"); }
        }
    }
}
