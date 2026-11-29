//! Deterministic mechanical constraint evaluation for Sprint 003.
//!
//! Supports translation-level point-attachment/loop closure projection and
//! affine joint couplings. It is not a full rigid-body dynamics engine: angular
//! constraint impulses, contact friction and inertial integration remain the
//! responsibility of a dedicated physics backend.
use crate::canon::articulation::{ConstraintType, JointCoupling, MechanicalConstraint};
use glam::{Quat, Vec3};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RigidBodyPose {
    pub translation: Vec3,
    pub rotation: Quat,
}

impl Default for RigidBodyPose {
    fn default() -> Self { Self { translation: Vec3::ZERO, rotation: Quat::IDENTITY } }
}

impl RigidBodyPose {
    pub fn transform_point(&self, local: Vec3) -> Vec3 {
        self.translation + self.rotation * local
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConstraintSolveReport {
    pub iterations: usize,
    pub constraints_solved: usize,
    pub max_residual: f32,
    pub residuals: BTreeMap<String, f32>,
    pub angular_residuals: BTreeMap<String, f32>,
    pub unsatisfied_hard_constraints: Vec<String>,
    pub finite: bool,
}

/// Projects two-body point constraints by distributing translation correction
/// according to inverse mass. attachment_frames stores the local anchor frame
/// for each body in body_ids; absent frames default to body origins.
pub fn solve_point_constraints(
    poses: &mut BTreeMap<String, RigidBodyPose>,
    inverse_masses: &BTreeMap<String, f32>,
    constraints: &[MechanicalConstraint],
    iterations: usize,
    tolerance: f32,
) -> Result<ConstraintSolveReport, String> {
    if iterations == 0 || !tolerance.is_finite() || tolerance < 0.0 {
        return Err("constraint solver settings are invalid".into());
    }
    if poses.values().any(|p| !p.translation.is_finite() || !p.rotation.is_finite())
        || inverse_masses.values().any(|m| !m.is_finite() || *m < 0.0) {
        return Err("constraint solver input contains non-finite transforms or negative inverse mass".into());
    }
    for constraint in constraints {
        if let Some(compliance) = constraint.scalar_parameters.get("compliance") {
            if !compliance.is_finite() || *compliance < 0.0 {
                return Err(format!("constraint '{}' has invalid compliance", constraint.id));
            }
        }
    }
    let supported: Vec<&MechanicalConstraint> = constraints.iter()
        .filter(|c| matches!(c.kind, ConstraintType::Connect | ConstraintType::Weld | ConstraintType::ClosedLoop | ConstraintType::Distance))
        .collect();
    for c in &supported {
        if c.body_ids.len() != 2 { return Err(format!("constraint '{}' must connect exactly two bodies", c.id)); }
        if c.body_ids.iter().any(|id| !poses.contains_key(id)) {
            return Err(format!("constraint '{}' references a body with no pose", c.id));
        }
        if !c.attachment_frames.is_empty() && c.attachment_frames.len() != 2 {
            return Err(format!("constraint '{}' must have two attachment frames", c.id));
        }
    }

    for _ in 0..iterations {
        for c in &supported {
            let (a_id, b_id) = (&c.body_ids[0], &c.body_ids[1]);
            let frame_a = c.attachment_frames.get(0).copied().unwrap_or_default();
            let frame_b = c.attachment_frames.get(1).copied().unwrap_or_default();
            let (pa, pb) = {
                let a = poses.get(a_id).expect("validated body");
                let b = poses.get(b_id).expect("validated body");
                (
                    a.transform_point(Vec3::from(frame_a.translation)),
                    b.transform_point(Vec3::from(frame_b.translation)),
                )
            };
            let delta = pa - pb;
            let distance = delta.length();
            let target_distance = if c.kind == ConstraintType::Distance {
                *c.scalar_parameters.get("rest_distance")
                    .ok_or_else(|| format!("distance constraint '{}' requires a rest_distance parameter", c.id))?
            } else { 0.0 };
            if !target_distance.is_finite() || target_distance < 0.0 {
                return Err(format!("constraint '{}' has an invalid rest_distance", c.id));
            }
            if distance <= 1e-9 { continue; }
            let wa = *inverse_masses.get(a_id).unwrap_or(&0.0);
            let wb = *inverse_masses.get(b_id).unwrap_or(&0.0);
            let compliance = c.scalar_parameters.get("compliance").copied().unwrap_or(0.0).max(0.0);
            let denom = wa + wb + compliance;
            if denom <= 1e-12 { continue; }
            let correction = delta * ((distance - target_distance) / (distance * denom));
            if let Some(a) = poses.get_mut(a_id) { a.translation -= correction * wa; }
            if let Some(b) = poses.get_mut(b_id) { b.translation += correction * wb; }
        }
    }

    let mut max_residual = 0.0f32;
    let mut residuals = BTreeMap::new();
    let mut unsatisfied = Vec::new();
    let mut finite = true;
    for c in &supported {
        let frame_a = c.attachment_frames.get(0).copied().unwrap_or_default();
        let frame_b = c.attachment_frames.get(1).copied().unwrap_or_default();
        let a = poses.get(&c.body_ids[0]).expect("validated body");
        let b = poses.get(&c.body_ids[1]).expect("validated body");
        let distance = (a.transform_point(Vec3::from(frame_a.translation))
            - b.transform_point(Vec3::from(frame_b.translation))).length();
        let target_distance = if c.kind == ConstraintType::Distance {
            *c.scalar_parameters.get("rest_distance").unwrap_or(&f32::NAN)
        } else { 0.0 };
        let residual = (distance - target_distance).abs();
        finite &= residual.is_finite();
        max_residual = max_residual.max(residual);
        residuals.insert(c.id.clone(), residual);
        if c.hard && residual > tolerance { unsatisfied.push(c.id.clone()); }
    }
    finite &= poses.values().all(|p| p.translation.is_finite() && p.rotation.is_finite());
    if !finite { return Err("constraint projection produced non-finite body transforms".into()); }
    Ok(ConstraintSolveReport {
        iterations, constraints_solved: supported.len(), max_residual, residuals,
        angular_residuals: BTreeMap::new(),
        unsatisfied_hard_constraints: unsatisfied, finite,
    })
}

/// Projects translational anchor constraints and angular weld constraints.
/// inverse_inertias are scalar inverse inertias used for angular projection;
/// this is a deterministic position-based solver, not time-integrated rigid-body
/// dynamics or a substitute for a full contact solver.
pub fn solve_rigid_constraints(
    poses: &mut BTreeMap<String, RigidBodyPose>,
    inverse_masses: &BTreeMap<String, f32>,
    inverse_inertias: &BTreeMap<String, f32>,
    constraints: &[MechanicalConstraint],
    iterations: usize,
    linear_tolerance: f32,
    angular_tolerance: f32,
) -> Result<ConstraintSolveReport, String> {
    if inverse_inertias.values().any(|v| !v.is_finite() || *v < 0.0)
        || !angular_tolerance.is_finite() || angular_tolerance < 0.0 {
        return Err("rigid constraint angular settings or inverse inertias are invalid".into());
    }
    let mut report = solve_point_constraints(
        poses, inverse_masses, constraints, iterations, linear_tolerance
    )?;
    let welds: Vec<&MechanicalConstraint> = constraints.iter()
        .filter(|c| c.kind == ConstraintType::Weld).collect();
    for constraint in &welds {
        if constraint.body_ids.len() != 2 || constraint.body_ids.iter().any(|id| !poses.contains_key(id)) {
            return Err(format!("weld '{}' must reference two posed bodies", constraint.id));
        }
    }
    for _ in 0..iterations {
        for constraint in &welds {
            let a_id = &constraint.body_ids[0];
            let b_id = &constraint.body_ids[1];
            let frame_a = constraint.attachment_frames.get(0).copied().unwrap_or_default();
            let frame_b = constraint.attachment_frames.get(1).copied().unwrap_or_default();
            let qa = poses[a_id].rotation * Quat::from_array(frame_a.rotation);
            let qb = poses[b_id].rotation * Quat::from_array(frame_b.rotation);
            let wa = *inverse_inertias.get(a_id).unwrap_or(&0.0);
            let wb = *inverse_inertias.get(b_id).unwrap_or(&0.0);
            let total = wa + wb;
            if total <= 1e-12 { continue; }
            let qb_aligned = if qa.dot(qb) < 0.0 { -qb } else { qb };
            let qa_new = qa.slerp(qb_aligned, (wa / total).clamp(0.0, 1.0)).normalize();
            let qb_new = qb.slerp(qa, (wb / total).clamp(0.0, 1.0)).normalize();
            if let Some(a) = poses.get_mut(a_id) {
                a.rotation = (qa_new * Quat::from_array(frame_a.rotation).inverse()).normalize();
            }
            if let Some(b) = poses.get_mut(b_id) {
                b.rotation = (qb_new * Quat::from_array(frame_b.rotation).inverse()).normalize();
            }
        }
    }

    let mut angular_residuals = BTreeMap::new();
    let mut unsatisfied = report.unsatisfied_hard_constraints;
    for constraint in &welds {
        let frame_a = constraint.attachment_frames.get(0).copied().unwrap_or_default();
        let frame_b = constraint.attachment_frames.get(1).copied().unwrap_or_default();
        let qa = poses[&constraint.body_ids[0]].rotation * Quat::from_array(frame_a.rotation);
        let qb = poses[&constraint.body_ids[1]].rotation * Quat::from_array(frame_b.rotation);
        let delta = (qa * qb.inverse()).normalize();
        let angle = 2.0 * delta.w.abs().clamp(-1.0, 1.0).acos();
        if !angle.is_finite() { return Err(format!("weld '{}' produced a non-finite angular residual", constraint.id)); }
        angular_residuals.insert(constraint.id.clone(), angle);
        if constraint.hard && angle > angular_tolerance {
            unsatisfied.push(constraint.id.clone());
        }
    }
    report.angular_residuals = angular_residuals;
    report.unsatisfied_hard_constraints = unsatisfied;
    Ok(report)
}

/// Solves a set of gear/mimic couplings for scalar generalized coordinates.
/// The first joint in declaration order is authoritative; dependent coordinates
/// are projected to target = source * ratio + offset and clamped to limits.
pub fn solve_joint_couplings(
    couplings: &[JointCoupling],
    coordinates: &mut BTreeMap<(String, u8), f32>,
    limits: &BTreeMap<(String, u8), (Option<f32>, Option<f32>)>,
) -> Result<BTreeMap<String, f32>, String> {
    let mut residuals = BTreeMap::new();
    for c in couplings {
        let source_key = (c.source_joint_id.clone(), c.source_axis);
        let target_key = (c.target_joint_id.clone(), c.target_axis);
        let source = *coordinates.get(&source_key)
            .ok_or_else(|| format!("coupling '{}' has no source coordinate", c.id))?;
        if !source.is_finite() || !c.ratio.is_finite() || !c.offset.is_finite() {
            return Err(format!("coupling '{}' contains non-finite input", c.id));
        }
        let (min, max) = limits.get(&target_key).copied().unwrap_or((None, None));
        if min.map_or(false, |v| !v.is_finite()) || max.map_or(false, |v| !v.is_finite())
            || matches!((min, max), (Some(a), Some(b)) if a > b) {
            return Err(format!("coupling '{}' has invalid target limits", c.id));
        }
        let raw = source * c.ratio + c.offset;
        if !raw.is_finite() { return Err(format!("coupling '{}' produced a non-finite raw coordinate", c.id)); }
        let solved = raw.clamp(min.unwrap_or(f32::NEG_INFINITY), max.unwrap_or(f32::INFINITY));
        if !solved.is_finite() { return Err(format!("coupling '{}' produced a non-finite coordinate", c.id)); }
        coordinates.insert(target_key, solved);
        residuals.insert(c.id.clone(), (raw - solved).abs());
    }
    Ok(residuals)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canon::articulation::MechanicalConstraint;
    use crate::canon::coords::Transform;
    use std::collections::BTreeMap;

    fn point_constraint(id: &str, a: &str, b: &str) -> MechanicalConstraint {
        MechanicalConstraint {
            id: id.into(), kind: ConstraintType::ClosedLoop,
            body_ids: vec![a.into(), b.into()], joint_ids: Vec::new(),
            attachment_frames: vec![Transform::default(), Transform::default()],
            scalar_parameters: BTreeMap::new(), notes: "test loop".into(), hard: true,
        }
    }

    #[test]
    fn projects_closed_loop_anchor_positions() {
        let mut poses = BTreeMap::from([
            ("body/a".into(), RigidBodyPose { translation: Vec3::ZERO, rotation: Quat::IDENTITY }),
            ("body/b".into(), RigidBodyPose { translation: Vec3::new(2.0, 0.0, 0.0), rotation: Quat::IDENTITY }),
        ]);
        let masses = BTreeMap::from([("body/a".into(), 0.0), ("body/b".into(), 1.0)]);
        let report = solve_point_constraints(&mut poses, &masses, &[point_constraint("loop/a/b", "body/a", "body/b")], 4, 1e-5).unwrap();
        assert!(report.finite);
        assert!(report.unsatisfied_hard_constraints.is_empty());
        assert!(poses["body/b"].translation.length() < 1e-4);
    }

    #[test]
    fn rejects_invalid_joint_coupling_limits_and_non_finite_inputs() {
        let coupling = JointCoupling {
            id: "gear/invalid".into(), source_joint_id: "joint/a".into(), target_joint_id: "joint/b".into(),
            ratio: 1.0, offset: 0.0, source_axis: 0, target_axis: 0, relationship: "gear".into(),
        };
        let target = ("joint/b".into(), 0);
        let mut coordinates = BTreeMap::from([(("joint/a".into(), 0), 1.0), (target.clone(), 0.0)]);
        let inverted = BTreeMap::from([(target.clone(), (Some(1.0), Some(-1.0)))]);
        assert!(solve_joint_couplings(&[coupling.clone()], &mut coordinates, &inverted).is_err());
        coordinates.insert(("joint/a".into(), 0), f32::NAN);
        assert!(solve_joint_couplings(&[coupling], &mut coordinates, &BTreeMap::new()).is_err());
    }

    #[test]
    fn weld_projects_relative_orientation_and_records_angular_residual() {
        let mut poses = BTreeMap::from([
            ("body/a".into(), RigidBodyPose { translation: Vec3::ZERO, rotation: Quat::IDENTITY }),
            ("body/b".into(), RigidBodyPose { translation: Vec3::ZERO, rotation: Quat::from_rotation_y(0.8) }),
        ]);
        let mut constraint = point_constraint("weld/a/b", "body/a", "body/b");
        constraint.kind = ConstraintType::Weld;
        let inverse_mass = BTreeMap::from([("body/a".into(), 1.0), ("body/b".into(), 1.0)]);
        let inverse_inertia = BTreeMap::from([("body/a".into(), 1.0), ("body/b".into(), 1.0)]);
        let report = solve_rigid_constraints(
            &mut poses, &inverse_mass, &inverse_inertia, &[constraint], 8, 1e-5, 1e-4
        ).unwrap();
        assert!(report.angular_residuals["weld/a/b"] <= 1e-4);
        assert!(report.unsatisfied_hard_constraints.is_empty());
    }

    #[test]
    fn weld_keeps_zero_inverse_inertia_body_fixed() {
        let mut poses = BTreeMap::from([
            ("body/fixed".into(), RigidBodyPose { translation: Vec3::ZERO, rotation: Quat::IDENTITY }),
            ("body/free".into(), RigidBodyPose { translation: Vec3::ZERO, rotation: Quat::from_rotation_y(0.8) }),
        ]);
        let fixed_rotation = poses["body/fixed"].rotation;
        let mut constraint = point_constraint("weld/fixed-free", "body/fixed", "body/free");
        constraint.kind = ConstraintType::Weld;
        let masses = BTreeMap::from([("body/fixed".into(), 0.0), ("body/free".into(), 0.0)]);
        let inertias = BTreeMap::from([("body/fixed".into(), 0.0), ("body/free".into(), 1.0)]);
        let report = solve_rigid_constraints(
            &mut poses, &masses, &inertias, &[constraint], 8, 1e-5, 1e-4
        ).unwrap();
        assert_eq!(poses["body/fixed"].rotation, fixed_rotation);
        assert!(report.angular_residuals["weld/fixed-free"] <= 1e-4);
    }

    #[test]
    fn distance_constraint_preserves_a_nonzero_anchor_separation() {
        let mut poses = BTreeMap::from([
            ("body/a".into(), RigidBodyPose { translation: Vec3::ZERO, rotation: Quat::IDENTITY }),
            ("body/b".into(), RigidBodyPose { translation: Vec3::new(3.0, 0.0, 0.0), rotation: Quat::IDENTITY }),
        ]);
        let mut constraint = point_constraint("distance/a/b", "body/a", "body/b");
        constraint.kind = ConstraintType::Distance;
        constraint.scalar_parameters.insert("rest_distance".into(), 1.0);
        let inverse_mass = BTreeMap::from([("body/a".into(), 0.0), ("body/b".into(), 1.0)]);
        let report = solve_point_constraints(&mut poses, &inverse_mass, &[constraint], 8, 1e-4).unwrap();
        assert!((poses["body/b"].translation.x - 1.0).abs() <= 1e-4);
        assert!(report.residuals["distance/a/b"] <= 1e-4);
    }

    #[test]
    fn applies_gear_and_mimic_couplings_with_limits() {
        let coupling = JointCoupling {
            id: "gear/one-two".into(), source_joint_id: "joint/one".into(), target_joint_id: "joint/two".into(),
            ratio: -2.0, offset: 0.25, source_axis: 0, target_axis: 0, relationship: "gear".into(),
        };
        let key = ("joint/two".into(), 0);
        let mut q = BTreeMap::from([(("joint/one".into(), 0), 0.5), (key.clone(), 0.0)]);
        let limits = BTreeMap::from([(key.clone(), (Some(-0.5), Some(0.5)))]);
        let residual = solve_joint_couplings(&[coupling], &mut q, &limits).unwrap();
        assert!((q[&key] + 0.5).abs() < 1e-6);
        // raw = 0.5 * -2 + 0.25 = -0.75, clamped to -0.5 by the limit, so the residual is the 0.25 rad the limit removed.
        assert!((residual["gear/one-two"] - 0.25).abs() < 1e-6);
    }
}
