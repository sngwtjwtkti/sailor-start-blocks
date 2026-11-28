//! Pose evaluation plus linear-blend and dual-quaternion skinning. Bind rotations are identity, so a
//! joint's skinning transform is "rotate about its bind head by the accumulated world rotation,
//! then follow the parent". DQS aligns every quaternion to the first influence's hemisphere.
use super::skeleton::Skeleton;
use crate::canon::geometry_bundle::Articulation;
use glam::{Quat, Vec3};

#[derive(Debug, Clone, Copy)]
pub struct Xf { pub r: Quat, pub t: Vec3 }
impl Xf { pub fn apply(&self, p: Vec3) -> Vec3 { self.r * p + self.t } }

/// Local rotations (one per joint, about the joint head) → bind-to-posed transforms.
pub fn pose(sk: &Skeleton, local: &[Quat]) -> Vec<Xf> {
    let mut out: Vec<Xf> = Vec::with_capacity(sk.joints.len());
    for (i, j) in sk.joints.iter().enumerate() {
        let (pr, pivot) = match j.parent { Some(p) => (out[p].r, out[p].apply(j.head)), None => (Quat::IDENTITY, j.head) };
        let r = (pr * local[i]).normalize();
        out.push(Xf { r, t: pivot - r * j.head });
    }
    out
}

/// Evaluates the actual generalized coordinates declared by each joint.
/// Translational coordinates are measured in metres; rotational coordinates
/// are radians. Free joints use axes 0..3 for translation and 3..6 for rotation.
/// Planar joints use their first two axes for translation and the third for yaw.
pub fn pose_with_coordinates(
    sk: &Skeleton,
    coordinates: &[Vec<f32>],
) -> Result<Vec<Xf>, String> {
    if coordinates.len() != sk.joints.len() {
        return Err(format!(
            "coordinate array has {} joints; skeleton has {}",
            coordinates.len(), sk.joints.len()
        ));
    }
    let mut out: Vec<Xf> = Vec::with_capacity(sk.joints.len());
    for (index, joint) in sk.joints.iter().enumerate() {
        let values = &coordinates[index];
        if values.len() != joint.dofs.len() {
            return Err(format!(
                "joint '{}' expects {} DOF coordinates, received {}",
                joint.name, joint.dofs.len(), values.len()
            ));
        }
        let (parent_rotation, pivot) = match joint.parent {
            Some(parent) if parent < index => {
                (out[parent].r, out[parent].apply(joint.head))
            }
            Some(parent) => return Err(format!(
                "joint '{}' parent index {} must precede the child",
                joint.name, parent
            )),
            None => (Quat::IDENTITY, joint.head),
        };

        let mut local_translation = Vec3::ZERO;
        let mut local_rotation = Quat::IDENTITY;
        for (axis_index, (dof, value)) in joint.dofs.iter().zip(values).enumerate() {
            if !value.is_finite() {
                return Err(format!("joint '{}' has a non-finite coordinate", joint.name));
            }
            if !dof.min.is_finite() || !dof.max.is_finite() || dof.min > dof.max {
                return Err(format!("joint '{}' has invalid DOF limits", joint.name));
            }
            let value = value.clamp(dof.min, dof.max);
            let axis = Vec3::from(dof.axis).normalize_or_zero();
            if axis.length_squared() < 1e-8 {
                return Err(format!("joint '{}' has a zero-length DOF axis", joint.name));
            }
            let translational = match joint.kind {
                crate::canon::graph::JointKind::Slider => true,
                crate::canon::graph::JointKind::Free => axis_index < 3,
                crate::canon::graph::JointKind::Planar => axis_index < 2,
                _ => false,
            };
            if translational {
                local_translation += axis * value;
            } else {
                local_rotation = (local_rotation * Quat::from_axis_angle(axis, value)).normalize();
            }
        }

        let world_rotation = (parent_rotation * local_rotation).normalize();
        let world_translation = pivot + parent_rotation * local_translation - world_rotation * joint.head;
        out.push(Xf { r: world_rotation, t: world_translation });
    }
    Ok(out)
}

/// Coordinates at the authored rest pose, respecting per-axis rest values.
pub fn rest_coordinates(sk: &Skeleton) -> Vec<Vec<f32>> {
    sk.joints.iter().map(|joint| joint.dofs.iter().map(|dof| dof.rest).collect()).collect()
}

pub fn lbs(p: Vec3, ix: &[u16; 4], w: &[f32; 4], x: &[Xf]) -> Vec3 {
    let mut o = Vec3::ZERO; for k in 0..4 { if w[k] > 0.0 { o += x[ix[k] as usize].apply(p) * w[k]; } } o
}

pub fn dqs(p: Vec3, ix: &[u16; 4], w: &[f32; 4], x: &[Xf]) -> Vec3 {
    let q0 = x[ix[0] as usize].r;
    let (mut real, mut dual) = (Quat::from_xyzw(0.0, 0.0, 0.0, 0.0), Quat::from_xyzw(0.0, 0.0, 0.0, 0.0));
    for k in 0..4 {
        if w[k] <= 0.0 { continue; }
        let t = &x[ix[k] as usize]; let mut r = t.r; let mut wk = w[k];
        if r.dot(q0) < 0.0 { wk = -wk; }
        let d = Quat::from_xyzw(t.t.x, t.t.y, t.t.z, 0.0) * r * 0.5;
        r = r * wk; real = real + r; dual = dual + d * wk;
    }
    let n = real.length(); if n < 1e-8 { return x[ix[0] as usize].apply(p); }
    let (real, dual) = (real / n, dual / n);
    let t = dual * real.conjugate() * 2.0;
    real * p + Vec3::new(t.x, t.y, t.z)
}

/// Skins every vertex in `verts` (or all when empty) with the binding.
pub fn skin(pos: &[[f32; 3]], a: &Articulation, x: &[Xf], dq: bool, verts: &[u32]) -> Vec<Vec3> {
    let one = |v: usize| { let p = Vec3::from(pos[v]); if dq { dqs(p, &a.influences[v], &a.weights[v], x) } else { lbs(p, &a.influences[v], &a.weights[v], x) } };
    if verts.is_empty() { (0..pos.len()).map(one).collect() } else { verts.iter().map(|&v| one(v as usize)).collect() }
}


#[cfg(test)]
mod coordinate_tests {
    use super::*;
    use crate::canon::graph::{Dof, JointKind};
    use crate::articulate::skeleton::{Role, SkJoint, Skeleton};

    fn dof(axis: Vec3, min: f32, max: f32) -> Dof {
        Dof { axis: axis.to_array(), min, max, rest: 0.0 }
    }

    fn test_skeleton() -> Skeleton {
        Skeleton {
            joints: vec![
                SkJoint {
                    name: "root".into(), parent: None,
                    head: Vec3::ZERO, tail: Vec3::X, radius: 0.2,
                    kind: JointKind::Free,
                    dofs: vec![
                        dof(Vec3::X, -10.0, 10.0),
                        dof(Vec3::Y, -10.0, 10.0),
                        dof(Vec3::Z, -10.0, 10.0),
                        dof(Vec3::X, -3.2, 3.2),
                        dof(Vec3::Y, -3.2, 3.2),
                        dof(Vec3::Z, -3.2, 3.2),
                    ],
                    segment: None, role: Role::Body, twist: None,
                },
                SkJoint {
                    name: "slider".into(), parent: Some(0),
                    head: Vec3::X, tail: Vec3::X * 2.0, radius: 0.1,
                    kind: JointKind::Slider, dofs: vec![dof(Vec3::Y, -1.0, 1.0)],
                    segment: None, role: Role::Body, twist: None,
                },
                SkJoint {
                    name: "end".into(), parent: Some(1),
                    head: Vec3::X * 2.0, tail: Vec3::X * 3.0, radius: 0.1,
                    kind: JointKind::Fixed, dofs: Vec::new(),
                    segment: None, role: Role::Body, twist: None,
                },
            ],
            loops: Vec::new(), jaw: None, eyes: Vec::new(),
        }
    }

    #[test]
    fn slider_translates_child_chain_in_metres() {
        let skeleton = test_skeleton();
        let mut coordinates = rest_coordinates(&skeleton);
        coordinates[0][0] = 2.0;
        coordinates[1][0] = 0.5;
        let transforms = pose_with_coordinates(&skeleton, &coordinates).unwrap();
        let end = transforms[2].apply(skeleton.joints[2].head);
        assert!((end - Vec3::new(4.0, 0.5, 0.0)).length() < 1e-5, "{end:?}");
    }

    #[test]
    fn free_joint_combines_root_translation_and_rotation() {
        let skeleton = test_skeleton();
        let mut coordinates = rest_coordinates(&skeleton);
        coordinates[0][0] = 2.0;
        coordinates[0][5] = std::f32::consts::FRAC_PI_2;
        let transforms = pose_with_coordinates(&skeleton, &coordinates).unwrap();
        let point = transforms[0].apply(Vec3::X);
        assert!((point - Vec3::Y * 1.0 - Vec3::X * 2.0).length() < 1e-4, "{point:?}");
    }

    #[test]
    fn coordinate_pose_rejects_wrong_dimension_and_clamps_limits() {
        let skeleton = test_skeleton();
        let mut coordinates = rest_coordinates(&skeleton);
        coordinates[1][0] = 4.0;
        let transforms = pose_with_coordinates(&skeleton, &coordinates).unwrap();
        let end = transforms[2].apply(skeleton.joints[2].head);
        assert!((end.y - 1.0).abs() < 1e-5);
        coordinates[1].clear();
        assert!(pose_with_coordinates(&skeleton, &coordinates).is_err());
    }
}

pub fn rest_pose(sk: &Skeleton) -> Vec<Quat> { vec![Quat::IDENTITY; sk.joints.len()] }
