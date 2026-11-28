//! Rapier-backed dynamic mechanics and contact simulation for Sailor articulation.
//!
//! The canonical articulation IR remains the authoritative description of the
//! character. This module compiles supported rigid joints and constraints into
//! Rapier, inserts collision proxies from semantic geometry bounds, advances a
//! fixed-step simulation, and returns measured body/contact state. Unsupported
//! relationships are returned explicitly; they are never silently discarded.
use crate::canon::articulation::{
    ConstraintType, ContinuumKind, ContinuumSystem, JointAxis as SailorJointAxis,
    JointType, SailorArticulationIR, TetrahedralVolumeMesh,
};
use crate::canon::coords::Transform;
use crate::canon::geometry_bundle::SailorCharacterGeometryBundle;
use rapier3d::glamx::{Quat as RQuat, Vec3 as RVec3};
use rapier3d::math::{Pose, Rotation, Vector};
use rapier3d::prelude::{
    ColliderBuilder, GenericJointBuilder, IntegrationParameters, JointAxesMask, JointAxis,
    PhysicsWorld, RigidBodyBuilder, RigidBodyHandle, SoftBodyBuilder,
    SoftBodyCellModel, SoftBodyHandle, SoftBodyMaterial, SoftBodySolver,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RapierSimulationConfig {
    pub gravity: [f32; 3],
    pub timestep_seconds: f32,
    pub steps: usize,
    pub solver_iterations: usize,
    pub fallback_collider_half_extent: f32,
    /// Fix every kinematic-forest root in place so a posed mechanism can be driven without
    /// the whole character free-falling. Off by default (the smoke test wants free bodies).
    pub fix_roots: bool,
}

impl Default for RapierSimulationConfig {
    fn default() -> Self {
        Self {
            gravity: [0.0, -9.81, 0.0],
            timestep_seconds: 1.0 / 60.0,
            steps: 120,
            solver_iterations: 8,
            fallback_collider_half_extent: 0.05,
            fix_roots: false,
        }
    }
}

impl RapierSimulationConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !self.gravity.iter().all(|v| v.is_finite())
            || !self.timestep_seconds.is_finite()
            || self.timestep_seconds <= 0.0
            || self.steps == 0
            || self.solver_iterations == 0
            || !self.fallback_collider_half_extent.is_finite()
            || self.fallback_collider_half_extent <= 0.0 {
            return Err("invalid Rapier simulation configuration".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RapierBodyState {
    pub body_id: String,
    pub translation: [f32; 3],
    pub rotation_xyzw: [f32; 4],
    pub linear_velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub is_sleeping: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RapierSimulationReport {
    pub steps: usize,
    pub simulated_seconds: f32,
    pub body_states: Vec<RapierBodyState>,
    pub contact_pair_count: usize,
    pub supported_joint_count: usize,
    pub supported_constraint_count: usize,
    pub unsupported_joint_ids: Vec<String>,
    pub unsupported_constraint_ids: Vec<String>,
    pub soft_body_count: usize,
    pub unsupported_continuum_ids: Vec<String>,
}

#[derive(Clone)]
struct JointRuntime {
    handle: rapier3d::prelude::ImpulseJointHandle,
    axis: JointAxis,
    parent: RigidBodyHandle,
    child: RigidBodyHandle,
    frame1: Pose,
    frame2: Pose,
    limits: Option<(f32, f32)>,
}

#[derive(Clone)]
struct ConstraintRuntime {
    id: String,
    a: RigidBodyHandle,
    b: RigidBodyHandle,
    frame_a: Pose,
    frame_b: Pose,
}

/// Measured behaviour of a coupled, driven motion sequence.
#[derive(Debug, Clone, PartialEq)]
pub struct CoupledSequenceReport {
    pub steps: usize,
    /// Worst |measured dependent coordinate − affine coupling target| after the first settle window.
    pub max_coupling_error: f32,
    /// Worst |measured driver coordinate − commanded value| after the settle window.
    pub max_tracking_error: f32,
    /// Worst anchor separation (m) of any compiled weld/loop/distance constraint.
    pub max_anchor_residual: f32,
    /// Worst excursion beyond a joint limit, in the joint's own unit.
    pub max_limit_violation: f32,
    pub max_body_speed: f32,
    pub finite: bool,
    pub coupling_count: usize,
}

pub struct RapierArticulationWorld {
    world: PhysicsWorld,
    joint_runtime: BTreeMap<String, JointRuntime>,
    constraint_runtime: Vec<ConstraintRuntime>,
    couplings: Vec<crate::canon::articulation::JointCoupling>,
    body_handles: BTreeMap<String, RigidBodyHandle>,
    body_ids: Vec<String>,
    unsupported_joint_ids: Vec<String>,
    unsupported_constraint_ids: Vec<String>,
    soft_body_handles: Vec<SoftBodyHandle>,
    unsupported_continuum_ids: Vec<String>,
    supported_joint_count: usize,
    supported_constraint_count: usize,
    config: RapierSimulationConfig,
}

fn rapier_pose(transform: &Transform) -> Pose {
    Pose {
        rotation: RQuat::from_xyzw(
            transform.rotation[0],
            transform.rotation[1],
            transform.rotation[2],
            transform.rotation[3],
        ).normalize(),
        translation: RVec3::new(
            transform.translation[0],
            transform.translation[1],
            transform.translation[2],
        ),
        padding: 0,
    }
}

fn frame_with_axis(frame: &Transform, axis: [f32; 3]) -> Pose {
    let mut pose = rapier_pose(frame);
    let local_axis = RVec3::new(axis[0], axis[1], axis[2]).normalize_or_zero();
    if local_axis.length_squared() > 1e-8 {
        let alignment = RQuat::from_rotation_arc(RVec3::X, local_axis);
        pose.rotation = (pose.rotation * alignment).normalize();
    }
    pose
}

fn rapier_axis_for(unit: crate::canon::articulation::AxisUnit, axis: [f32; 3]) -> Option<JointAxis> {
    let v = glam::Vec3::from(axis).normalize_or_zero();
    let components = [v.x.abs(), v.y.abs(), v.z.abs()];
    let (index, magnitude) = components.iter().enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, value)| (i, *value))?;
    if magnitude < 0.999 {
        return None;
    }
    Some(match (unit, index) {
        (crate::canon::articulation::AxisUnit::Meters, 0) => JointAxis::LinX,
        (crate::canon::articulation::AxisUnit::Meters, 1) => JointAxis::LinY,
        (crate::canon::articulation::AxisUnit::Meters, 2) => JointAxis::LinZ,
        (crate::canon::articulation::AxisUnit::Radians, 0) => JointAxis::AngX,
        (crate::canon::articulation::AxisUnit::Radians, 1) => JointAxis::AngY,
        (crate::canon::articulation::AxisUnit::Radians, 2) => JointAxis::AngZ,
        _ => return None,
    })
}

fn compile_joint(
    kind: JointType,
    axes: &[SailorJointAxis],
    parent_frame: &Transform,
    child_frame: &Transform,
) -> Result<rapier3d::dynamics::GenericJoint, String> {
    let mut mask = match kind {
        JointType::Fixed => JointAxesMask::LOCKED_FIXED_AXES,
        JointType::Revolute => JointAxesMask::LOCKED_REVOLUTE_AXES,
        JointType::Prismatic => JointAxesMask::LOCKED_PRISMATIC_AXES,
        JointType::Spherical => JointAxesMask::LOCKED_SPHERICAL_AXES,
        JointType::Free => JointAxesMask::empty(),
        // A planar joint allows two in-plane translations and one normal-axis rotation.
        JointType::Planar => JointAxesMask::from_bits_retain(
            JointAxesMask::LOCKED_FIXED_AXES.bits()
                & !(JointAxesMask::LIN_X.bits() | JointAxesMask::LIN_Y.bits() | JointAxesMask::ANG_Z.bits())
        ),
        JointType::Composite => JointAxesMask::LOCKED_FIXED_AXES,
    };

    let mut axis_frames = axes.to_vec();
    if matches!(kind, JointType::Revolute | JointType::Prismatic) && axis_frames.len() != 1 {
        return Err(format!("{kind:?} joint expects exactly one degree-of-freedom axis"));
    }
    if matches!(kind, JointType::Spherical) && axis_frames.len() != 3 {
        return Err("spherical joint expects three rotational axes".into());
    }
    if matches!(kind, JointType::Free) && axis_frames.len() != 6 {
        return Err("free joint expects six axes".into());
    }
    if matches!(kind, JointType::Planar) && axis_frames.len() != 3 {
        return Err("planar joint expects two translation axes and one rotation axis".into());
    }

    let mut builder = GenericJointBuilder::new(mask)
        .local_frame1(rapier_pose(parent_frame))
        .local_frame2(rapier_pose(child_frame));

    match kind {
        JointType::Revolute => {
            let axis = &axes[0];
            if axis.unit != crate::canon::articulation::AxisUnit::Radians {
                return Err("revolute joint axis must be angular".into());
            }
            builder = builder
                .local_frame1(frame_with_axis(parent_frame, axis.axis))
                .local_frame2(frame_with_axis(child_frame, axis.axis));
            if let (Some(min), Some(max)) = (axis.min, axis.max) {
                builder = builder.limits(JointAxis::AngX, [min, max]);
            }
        }
        JointType::Prismatic => {
            let axis = &axes[0];
            if axis.unit != crate::canon::articulation::AxisUnit::Meters {
                return Err("prismatic joint axis must be translational".into());
            }
            builder = builder
                .local_frame1(frame_with_axis(parent_frame, axis.axis))
                .local_frame2(frame_with_axis(child_frame, axis.axis));
            if let (Some(min), Some(max)) = (axis.min, axis.max) {
                builder = builder.limits(JointAxis::LinX, [min, max]);
            }
        }
        JointType::Planar => {
            for (axis, rapier_axis) in axes.iter().zip([JointAxis::LinX, JointAxis::LinY, JointAxis::AngZ]) {
                if let (Some(min), Some(max)) = (axis.min, axis.max) {
                    builder = builder.limits(rapier_axis, [min, max]);
                }
            }
        }
        JointType::Composite => {
            for axis in &axis_frames {
                let rapier_axis = rapier_axis_for(axis.unit, axis.axis)
                    .ok_or_else(|| "composite joint has an oblique DOF axis not representable by Rapier's cardinal-axis joint mask".to_string())?;
                mask.remove(match rapier_axis {
                    JointAxis::LinX => JointAxesMask::LIN_X,
                    JointAxis::LinY => JointAxesMask::LIN_Y,
                    JointAxis::LinZ => JointAxesMask::LIN_Z,
                    JointAxis::AngX => JointAxesMask::ANG_X,
                    JointAxis::AngY => JointAxesMask::ANG_Y,
                    JointAxis::AngZ => JointAxesMask::ANG_Z,
                });
                if let (Some(min), Some(max)) = (axis.min, axis.max) {
                    builder = builder.limits(rapier_axis, [min, max]);
                }
            }
            builder = builder.locked_axes(mask);
        }
        JointType::Fixed | JointType::Spherical | JointType::Free => {}
    }
    Ok(builder.build())
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RapierFemMaterialConfig {
    pub total_mass_kg: f32,
    pub young_modulus_pa: f32,
    pub poisson_ratio: f32,
    pub damping_ratio: f32,
}

impl Default for RapierFemMaterialConfig {
    fn default() -> Self {
        Self {
            total_mass_kg: 1.0,
            young_modulus_pa: 1.0e4,
            poisson_ratio: 0.3,
            damping_ratio: 1.0,
        }
    }
}

impl RapierFemMaterialConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !self.total_mass_kg.is_finite() || self.total_mass_kg <= 0.0
            || !self.young_modulus_pa.is_finite() || self.young_modulus_pa <= 0.0
            || !self.poisson_ratio.is_finite() || !(0.0..0.5).contains(&self.poisson_ratio)
            || !self.damping_ratio.is_finite() || self.damping_ratio < 0.0 {
            return Err("invalid Rapier FEM material settings".into());
        }
        Ok(())
    }
}

/// Inserts a true tetrahedral FEM body. A surface-only triangle mesh is not
/// accepted as a volume mesh; callers must supply a positive, hash-matched
/// tetrahedralization and its corresponding skinned production surface.
pub struct RapierFemBackend;

impl RapierFemBackend {
    pub fn insert(
        world: &mut PhysicsWorld,
        system: &ContinuumSystem,
        material: RapierFemMaterialConfig,
    ) -> Result<SoftBodyHandle, String> {
        material.validate()?;
        let volume: &TetrahedralVolumeMesh = system.volume_mesh.as_ref()
            .ok_or_else(|| format!("continuum '{}' has no tetrahedral volume mesh; surface-only geometry cannot run FEM", system.id))?;
        if volume.vertices.len() < 4 || volume.tetrahedra.is_empty()
            || volume.skin_vertices.len() < 3 || volume.skin_triangles.is_empty() {
            return Err(format!("continuum '{}' has incomplete FEM volume or skin data", system.id));
        }
        let vertices: Vec<Vector> = volume.vertices.iter()
            .map(|v| Vector::new(v[0], v[1], v[2])).collect();
        let skin_vertices: Vec<Vector> = volume.skin_vertices.iter()
            .map(|v| Vector::new(v[0], v[1], v[2])).collect();
        let rapier_material = SoftBodyMaterial {
            young_modulus: material.young_modulus_pa,
            poisson_ratio: material.poisson_ratio,
            elastic_damping_ratio: material.damping_ratio,
            ..SoftBodyMaterial::default()
        };
        let builder = SoftBodyBuilder::new(vertices)
            .cells(volume.tetrahedra.clone())
            .skin(skin_vertices, volume.skin_triangles.clone())
            .cell_model(SoftBodyCellModel::Corotational)
            .material(rapier_material)
            .mass(material.total_mass_kg)
            .solver(SoftBodySolver::Fem);
        Ok(world.insert_soft_body(builder))
    }
}

fn semantic_part_bounds(
    bundle: &SailorCharacterGeometryBundle,
    body: &crate::canon::articulation::ArticulatedBody,
) -> Option<(glam::Vec3, glam::Vec3)> {
    let mesh = bundle.mesh.as_ref()?;
    let mut points = Vec::new();
    let body_rotation = glam::Quat::from_array(body.rest_frame.rotation).normalize();
    let body_origin = glam::Vec3::from(body.rest_frame.translation);
    for part_name in &body.geometry_ids {
        let Some(part_index) = bundle.parts.iter().position(|part| &part.label == part_name) else { continue };
        for (triangle, &part_index_for_triangle) in mesh.triangle_parts.iter().enumerate() {
            if part_index_for_triangle as usize != part_index { continue; }
            let start = triangle * 3;
            if start + 2 >= mesh.indices.len() { continue; }
            for &vertex in &mesh.indices[start..start + 3] {
                if let Some(position) = mesh.positions.get(vertex as usize) {
                    let world = glam::Vec3::from(*position);
                    let local = body_rotation.inverse() * (world - body_origin);
                    if local.is_finite() { points.push(local); }
                }
            }
        }
    }
    if points.is_empty() { return None; }
    let mut min = glam::Vec3::splat(f32::INFINITY);
    let mut max = glam::Vec3::splat(f32::NEG_INFINITY);
    for point in points {
        min = min.min(point);
        max = max.max(point);
    }
    Some((min, max))
}

impl RapierArticulationWorld {
    pub fn from_ir(
        ir: &SailorArticulationIR,
        bundle: Option<&SailorCharacterGeometryBundle>,
        config: RapierSimulationConfig,
    ) -> Result<Self, String> {
        config.validate()?;
        let issues = ir.validate();
        if !issues.is_empty() {
            return Err(format!("cannot simulate invalid articulation IR: {}",
                issues.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")));
        }

        let mut world = PhysicsWorld::new();
        world.gravity = Vector::new(config.gravity[0], config.gravity[1], config.gravity[2]);
        world.integration_parameters.dt = config.timestep_seconds;
        world.integration_parameters.num_solver_iterations = config.solver_iterations;

        let mut body_handles = BTreeMap::new();
        let mut unsupported_joint_ids = Vec::new();
        let mut unsupported_constraint_ids = Vec::new();
        let root_bodies: BTreeSet<&str> = ir.joints.iter()
            .filter(|joint| joint.parent_body_id.is_none())
            .map(|joint| joint.child_body_id.as_str()).collect();
        for body in &ir.bodies {
            let builder = if config.fix_roots && root_bodies.contains(body.id.as_str()) {
                RigidBodyBuilder::fixed()
            } else { RigidBodyBuilder::dynamic() }.position(rapier_pose(&body.rest_frame));
            let handle = world.insert_body(builder);
            body_handles.insert(body.id.clone(), handle);

            let bounds = bundle.and_then(|bundle| semantic_part_bounds(bundle, body));
            let (center, half) = bounds.map(|(min, max)| {
                ((min + max) * 0.5, ((max - min) * 0.5).max(glam::Vec3::splat(config.fallback_collider_half_extent)))
            }).unwrap_or((
                glam::Vec3::ZERO,
                glam::Vec3::splat(config.fallback_collider_half_extent),
            ));
            let mass = body.mass_kg.unwrap_or(1.0).max(1e-4);
            let collider = ColliderBuilder::cuboid(half.x, half.y, half.z)
                .position(Pose {
                    rotation: RQuat::IDENTITY,
                    translation: RVec3::new(center.x, center.y, center.z),
                    padding: 0,
                })
                .mass(mass);
            world.insert_collider(collider, Some(handle));
        }

        let mut supported_joint_count = 0usize;
        let mut joint_runtime = BTreeMap::new();
        for joint in &ir.joints {
            let Some(parent_id) = &joint.parent_body_id else { continue };
            let parent = *body_handles.get(parent_id)
                .ok_or_else(|| format!("joint '{}' references missing parent body '{}'", joint.id, parent_id))?;
            let child = *body_handles.get(&joint.child_body_id)
                .ok_or_else(|| format!("joint '{}' references missing child body '{}'", joint.id, joint.child_body_id))?;
            match compile_joint(joint.joint_type, &joint.axes, &joint.parent_frame, &joint.child_frame) {
                Ok(data) => {
                    let (frame1, frame2) = (data.local_frame1, data.local_frame2);
                    let limits_of = |axis: JointAxis| {
                        let l = data.limits[axis as usize];
                        if l.min.is_finite() && l.max.is_finite() { Some((l.min, l.max)) } else { None }
                    };
                    let motor_axis = match joint.joint_type {
                        JointType::Revolute => Some(JointAxis::AngX),
                        JointType::Prismatic => Some(JointAxis::LinX),
                        _ => None,
                    };
                    let limits = motor_axis.and_then(limits_of);
                    let handle = world.insert_impulse_joint(parent, child, data);
                    if let Some(axis) = motor_axis {
                        joint_runtime.insert(joint.id.clone(), JointRuntime { handle, axis, parent, child, frame1, frame2, limits });
                    }
                    supported_joint_count += 1;
                }
                Err(error) => unsupported_joint_ids.push(format!("{}: {error}", joint.id)),
            }
        }

        let joint_id_set: BTreeSet<&str> = ir.joints.iter().map(|joint| joint.id.as_str()).collect();
        let mut supported_constraint_count = 0usize;
        let mut constraint_runtime = Vec::new();
        for constraint in &ir.constraint_graph.constraints {
            if constraint.kind == ConstraintType::Connect
                && constraint.joint_ids.iter().any(|joint_id| joint_id_set.contains(joint_id.as_str())) {
                // This edge is already compiled from its canonical JointDefinition.
                continue;
            }
            if constraint.body_ids.len() != 2 {
                unsupported_constraint_ids.push(format!("{}: Rapier bridge expects two-body constraints", constraint.id));
                continue;
            }
            let Some(&body_a) = body_handles.get(&constraint.body_ids[0]) else {
                unsupported_constraint_ids.push(format!("{}: missing first body", constraint.id));
                continue;
            };
            let Some(&body_b) = body_handles.get(&constraint.body_ids[1]) else {
                unsupported_constraint_ids.push(format!("{}: missing second body", constraint.id));
                continue;
            };
            let frame_a = constraint.attachment_frames.get(0).copied().unwrap_or_default();
            let frame_b = constraint.attachment_frames.get(1).copied().unwrap_or_default();
            let (builder, supported) = match constraint.kind {
                ConstraintType::Weld => (
                    Some(GenericJointBuilder::new(JointAxesMask::LOCKED_FIXED_AXES)
                        .local_frame1(rapier_pose(&frame_a))
                        .local_frame2(rapier_pose(&frame_b))),
                    true
                ),
                ConstraintType::ClosedLoop => (
                    Some(GenericJointBuilder::new(JointAxesMask::LOCKED_SPHERICAL_AXES)
                        .local_frame1(rapier_pose(&frame_a))
                        .local_frame2(rapier_pose(&frame_b))),
                    true
                ),
                ConstraintType::Distance => {
                    let Some(distance) = constraint.scalar_parameters.get("rest_distance").copied() else {
                        unsupported_constraint_ids.push(format!("{}: missing rest_distance", constraint.id));
                        continue;
                    };
                    let mask = JointAxesMask::from_bits_retain(
                        JointAxesMask::LOCKED_FIXED_AXES.bits()
                            & !(JointAxesMask::LIN_X.bits())
                    );
                    let joint = GenericJointBuilder::new(mask)
                        .local_frame1(rapier_pose(&frame_a))
                        .local_frame2(rapier_pose(&frame_b))
                        .limits(JointAxis::LinX, [distance, distance]);
                    (Some(joint), true)
                }
                ConstraintType::Connect => (None, false),
                // Gear / mimic / tendon relationships are executed as live motor couplings by
                // `step_coupled` using the IR's affine JointCoupling records, so they are
                // supported as long as every coupling they imply has a drivable joint.
                ConstraintType::Gear | ConstraintType::Mimic | ConstraintType::Tendon => {
                    let coupled = ir.constraint_graph.couplings.iter().any(|c|
                        constraint.joint_ids.contains(&c.source_joint_id) || constraint.joint_ids.contains(&c.target_joint_id));
                    if coupled { supported_constraint_count += 1; continue; }
                    (None, false)
                }
                ConstraintType::Contact | ConstraintType::Custom => (None, false),
            };
            if let Some(builder) = builder {
                world.insert_impulse_joint(body_a, body_b, builder.build());
                constraint_runtime.push(ConstraintRuntime {
                    id: constraint.id.clone(), a: body_a, b: body_b,
                    frame_a: rapier_pose(&frame_a), frame_b: rapier_pose(&frame_b),
                });
                supported_constraint_count += 1;
            } else if !supported {
                unsupported_constraint_ids.push(format!(
                    "{}: runtime backend has no executable representation for {:?} constraints without JointCoupling records",
                    constraint.id, constraint.kind
                ));
            }
        }

        let mut soft_body_handles = Vec::new();
        let mut unsupported_continuum_ids = Vec::new();
        for continuum in &ir.continuum_systems {
            if let Some(_volume_mesh) = &continuum.volume_mesh {
                match RapierFemBackend::insert(
                    &mut world, continuum, RapierFemMaterialConfig::default()
                ) {
                    Ok(handle) => soft_body_handles.push(handle),
                    Err(error) => unsupported_continuum_ids.push(format!("{}: {error}", continuum.id)),
                }
            } else if matches!(continuum.kind, ContinuumKind::Spline | ContinuumKind::Volume | ContinuumKind::SoftBody) {
                unsupported_continuum_ids.push(format!(
                    "{}: flexible volume simulation requested but no valid tetrahedral volume was generated",
                    continuum.id
                ));
            }
        }

        let body_ids = body_handles.keys().cloned().collect();
        let couplings = ir.constraint_graph.couplings.clone();
        for coupling in &couplings {
            for id in [&coupling.source_joint_id, &coupling.target_joint_id] {
                if !joint_runtime.contains_key(id) {
                    unsupported_constraint_ids.push(format!(
                        "{}: coupling joint '{}' is not a drivable revolute/prismatic joint", coupling.id, id));
                }
            }
        }
        Ok(Self {
            joint_runtime, constraint_runtime, couplings,
            world, body_handles, body_ids,
            unsupported_joint_ids, unsupported_constraint_ids,
            soft_body_handles, unsupported_continuum_ids,
            supported_joint_count, supported_constraint_count, config,
        })
    }

    pub fn step(&mut self, steps: usize) -> Result<RapierSimulationReport, String> {
        if steps == 0 { return Err("Rapier step count must be positive".into()); }
        for _ in 0..steps {
            self.world.step();
        }
        let mut body_states = Vec::new();
        for body_id in &self.body_ids {
            let handle = self.body_handles.get(body_id)
                .ok_or_else(|| format!("body handle '{body_id}' disappeared during simulation"))?;
            let body = self.world.bodies.get(*handle)
                .ok_or_else(|| format!("body '{body_id}' missing from Rapier world after simulation"))?;
            let translation = body.translation();
            let rotation = body.rotation();
            let linvel = body.linvel();
            let angvel = body.angvel();
            body_states.push(RapierBodyState {
                body_id: body_id.clone(),
                translation: [translation.x, translation.y, translation.z],
                rotation_xyzw: [rotation.x, rotation.y, rotation.z, rotation.w],
                linear_velocity: [linvel.x, linvel.y, linvel.z],
                angular_velocity: [angvel.x, angvel.y, angvel.z],
                is_sleeping: body.is_sleeping(),
            });
        }
        let contact_pair_count = self.world.narrow_phase.contact_pairs().count();
        Ok(RapierSimulationReport {
            steps,
            simulated_seconds: steps as f32 * self.config.timestep_seconds,
            body_states,
            contact_pair_count,
            supported_joint_count: self.supported_joint_count,
            supported_constraint_count: self.supported_constraint_count,
            unsupported_joint_ids: self.unsupported_joint_ids.clone(),
            unsupported_constraint_ids: self.unsupported_constraint_ids.clone(),
            soft_body_count: self.soft_body_handles.len(),
            unsupported_continuum_ids: self.unsupported_continuum_ids.clone(),
        })
    }

    fn coordinate_of(&self, rt: &JointRuntime) -> Option<f32> {
        let b1 = self.world.bodies.get(rt.parent)?;
        let b2 = self.world.bodies.get(rt.child)?;
        let q1 = *b1.rotation() * rt.frame1.rotation;
        let q2 = *b2.rotation() * rt.frame2.rotation;
        let mut rel = q1.inverse() * q2;
        match rt.axis {
            JointAxis::AngX => {
                if rel.w < 0.0 { rel = -rel; }
                Some(2.0 * rel.x.atan2(rel.w))
            }
            JointAxis::LinX => {
                let p1 = b1.translation() + *b1.rotation() * rt.frame1.translation;
                let p2 = b2.translation() + *b2.rotation() * rt.frame2.translation;
                Some((q1.inverse() * (p2 - p1)).x)
            }
            _ => None,
        }
    }

    /// Measured generalized coordinate (radians or metres) of a revolute/prismatic joint.
    pub fn joint_coordinate(&self, joint_id: &str) -> Option<f32> {
        self.coordinate_of(self.joint_runtime.get(joint_id)?)
    }

    /// Commands a joint's position motor.
    pub fn set_joint_target(&mut self, joint_id: &str, value: f32, stiffness: f32, damping: f32) -> Result<(), String> {
        self.set_joint_motor(joint_id, value, 0.0, stiffness, damping)
    }

    /// Position motor with a velocity feed-forward, so damping does not drag a moving target.
    pub fn set_joint_motor(&mut self, joint_id: &str, value: f32, velocity: f32, stiffness: f32, damping: f32) -> Result<(), String> {
        if !value.is_finite() || !velocity.is_finite() { return Err(format!("non-finite target for joint '{joint_id}'")); }
        let rt = self.joint_runtime.get(joint_id).ok_or_else(|| format!("joint '{joint_id}' is not drivable"))?.clone();
        let joint = self.world.impulse_joints.get_mut(rt.handle, true)
            .ok_or_else(|| format!("joint '{joint_id}' disappeared from the Rapier world"))?;
        joint.data.set_motor(rt.axis, value, velocity, stiffness, damping);
        Ok(())
    }

    pub fn anchor_residuals(&self) -> BTreeMap<String, f32> {
        let mut out = BTreeMap::new();
        for c in &self.constraint_runtime {
            let (Some(a), Some(b)) = (self.world.bodies.get(c.a), self.world.bodies.get(c.b)) else { continue };
            let pa = a.translation() + *a.rotation() * c.frame_a.translation;
            let pb = b.translation() + *b.rotation() * c.frame_b.translation;
            out.insert(c.id.clone(), (pa - pb).length());
        }
        out
    }

    /// Runs a driven motion sequence. `commands(step)` yields (joint id, target coordinate) pairs;
    /// every IR affine coupling then re-targets its dependent joint from the *measured* source
    /// coordinate, so gear/mimic/tendon relationships are enforced dynamically through motors.
    pub fn step_coupled(
        &mut self,
        steps: usize,
        stiffness: f32,
        damping: f32,
        mut commands: impl FnMut(usize) -> Vec<(String, f32)>,
    ) -> Result<CoupledSequenceReport, String> {
        if steps == 0 { return Err("sequence needs at least one step".into()); }
        let settle = steps / 4;
        let mut report = CoupledSequenceReport {
            steps, max_coupling_error: 0.0, max_tracking_error: 0.0, max_anchor_residual: 0.0,
            max_limit_violation: 0.0, max_body_speed: 0.0, finite: true, coupling_count: self.couplings.len(),
        };
        let couplings = self.couplings.clone();
        let dt = self.config.timestep_seconds;
        let mut previous: BTreeMap<String, f32> = BTreeMap::new();
        for step in 0..steps {
            let cmds = commands(step);
            for (id, value) in &cmds {
                let lo_hi = self.joint_runtime.get(id).and_then(|rt| rt.limits);
                let v = lo_hi.map(|(lo, hi)| value.clamp(lo, hi)).unwrap_or(*value);
                let vel = previous.get(id).map(|p| (v - p) / dt).unwrap_or(0.0);
                previous.insert(id.clone(), v);
                self.set_joint_motor(id, v, vel, stiffness, damping)?;
            }
            for c in &couplings {
                let Some(src) = self.joint_runtime.get(&c.source_joint_id).cloned() else { continue };
                let Some(tgt) = self.joint_runtime.get(&c.target_joint_id).cloned() else { continue };
                let source = self.coordinate_of(&src).ok_or("source coordinate unavailable")?;
                let mut target = source * c.ratio + c.offset;
                if let Some((lo, hi)) = tgt.limits { target = target.clamp(lo, hi); }
                let vel = previous.get(&c.target_joint_id).map(|p| (target - p) / dt).unwrap_or(0.0);
                previous.insert(c.target_joint_id.clone(), target);
                self.set_joint_motor(&c.target_joint_id, target, vel, stiffness, damping)?;
            }
            self.world.step();
            let measuring = step >= settle;
            for c in &couplings {
                let (Some(src), Some(tgt)) = (self.joint_runtime.get(&c.source_joint_id), self.joint_runtime.get(&c.target_joint_id)) else { continue };
                let (Some(s), Some(t)) = (self.coordinate_of(src), self.coordinate_of(tgt)) else { continue };
                if !s.is_finite() || !t.is_finite() { report.finite = false; continue; }
                let mut want = s * c.ratio + c.offset;
                if let Some((lo, hi)) = tgt.limits { want = want.clamp(lo, hi); }
                if measuring { report.max_coupling_error = report.max_coupling_error.max((t - want).abs()); }
            }
            if measuring {
                for (id, value) in &cmds {
                    if let Some(rt) = self.joint_runtime.get(id) {
                        if let Some(m) = self.coordinate_of(rt) {
                            let v = rt.limits.map(|(lo, hi)| value.clamp(lo, hi)).unwrap_or(*value);
                            report.max_tracking_error = report.max_tracking_error.max((m - v).abs());
                        }
                    }
                }
            }
            for rt in self.joint_runtime.values() {
                if let (Some(m), Some((lo, hi))) = (self.coordinate_of(rt), rt.limits) {
                    report.max_limit_violation = report.max_limit_violation.max((lo - m).max(m - hi).max(0.0));
                }
            }
            for r in self.anchor_residuals().values() {
                if !r.is_finite() { report.finite = false } else { report.max_anchor_residual = report.max_anchor_residual.max(*r) }
            }
            for handle in self.body_handles.values() {
                if let Some(b) = self.world.bodies.get(*handle) {
                    let v = b.linvel();
                    let speed = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
                    if !speed.is_finite() { report.finite = false } else { report.max_body_speed = report.max_body_speed.max(speed) }
                }
            }
        }
        Ok(report)
    }

    pub fn contact_pair_count(&self) -> usize {
        self.world.narrow_phase.contact_pairs().count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canon::articulation::{
        ArticulatedBody, BodyClass, JointDefinition, KinematicForest,
    };

    fn minimal_ir() -> SailorArticulationIR {
        let mut ir = SailorArticulationIR::empty("rapier.test");
        ir.bodies.push(ArticulatedBody {
            id: "body/root".into(),
            semantic_label: "root".into(),
            structure_id: "structure/root".into(),
            geometry_ids: Vec::new(),
            physical_class: BodyClass::Rigid,
            rest_frame: Transform::at([0.0, 5.0, 0.0]),
            mass_kg: Some(1.0),
            center_of_mass: None,
            collision_shape_ids: Vec::new(),
            inference_confidence: 1.0,
        });
        ir.joints.push(JointDefinition {
            id: "joint/root".into(), name: "root".into(),
            parent_body_id: None, child_body_id: "body/root".into(),
            joint_type: JointType::Fixed,
            parent_frame: Transform::default(),
            child_frame: Transform::default(),
            axes: Vec::new(), drive: None, source_confidence: 1.0,
            source: "test".into(),
        });
        ir.kinematic_forests.push(KinematicForest {
            id: "forest/root".into(),
            root_body_ids: vec!["body/root".into()],
            joint_ids: vec!["joint/root".into()],
            transform_convention: "right_handed_meters_y_up_negative_z_forward".into(),
        });
        ir
    }

    #[test]
    fn rapier_backend_advances_a_dynamic_body_and_reports_its_state() {
        let ir = minimal_ir();
        assert!(ir.validate().is_empty(), "{:?}", ir.validate());
        let mut world = RapierArticulationWorld::from_ir(
            &ir, None, RapierSimulationConfig {
                steps: 1, ..RapierSimulationConfig::default()
            }
        ).unwrap();
        let report = world.step(60).unwrap();
        assert_eq!(report.body_states.len(), 1);
        assert!(report.body_states[0].translation[1] < 5.0);
        assert!(report.body_states[0].linear_velocity[1] < 0.0);
    }

    #[test]
    fn fem_backend_steps_a_valid_tetrahedral_volume_mesh() {
        let volume = TetrahedralVolumeMesh {
            vertices: vec![
                [0.0, 0.0, 0.0], [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0], [0.0, 0.0, 1.0],
            ],
            tetrahedra: vec![[0, 2, 1, 3]],
            skin_vertex_indices: vec![0, 1, 2, 3],
            skin_vertices: vec![
                [0.0, 0.0, 0.0], [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0], [0.0, 0.0, 1.0],
            ],
            skin_triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
            source_geometry_hash: None,
        };
        // The bridge accepts FEM data only when the continuum has a declared
        // volume. Its hash is validated by the canonical IR before this call.
        let continuum = ContinuumSystem {
            id: "continuum/test".into(),
            kind: crate::canon::articulation::ContinuumKind::SoftBody,
            structure_ids: vec!["structure/test".into()],
            geometry_ids: vec!["part/test".into()],
            control_points: Vec::new(),
            constraints: Vec::new(),
            volume_mesh: Some(volume),
            stretch_limit: 1.1,
            twist_limit_radians: 1.0,
            simulation_profile: "rapier_fem_test".into(),
            source_confidence: 1.0,
        };
        let mut world = PhysicsWorld::new();
        let handle = RapierFemBackend::insert(&mut world, &continuum, RapierFemMaterialConfig::default()).unwrap();
        assert!(world.soft_bodies.get(handle).is_some());
        world.step();
    }

    #[test]
    fn fem_backend_rejects_surface_only_continua() {
        let continuum = ContinuumSystem {
            id: "continuum/no-volume".into(),
            kind: crate::canon::articulation::ContinuumKind::Spline,
            structure_ids: vec!["structure/test".into()],
            geometry_ids: vec!["part/test".into()],
            control_points: Vec::new(),
            constraints: Vec::new(),
            volume_mesh: None,
            stretch_limit: 1.1,
            twist_limit_radians: 1.0,
            simulation_profile: "surface_only".into(),
            source_confidence: 1.0,
        };
        let mut world = PhysicsWorld::new();
        let error = RapierFemBackend::insert(&mut world, &continuum, RapierFemMaterialConfig::default()).unwrap_err();
        assert!(error.contains("tetrahedral volume mesh"));
    }

    fn mechanism_ir(target_prismatic: bool, ratio: f32) -> SailorArticulationIR {
        use crate::canon::articulation::{
            ArticulatedBody, BodyClass, ConstraintType, JointAxis as Ax, JointCoupling, JointDefinition,
            KinematicForest, MechanicalConstraint,
        };
        let mut ir = SailorArticulationIR::empty("mechanism.test");
        let body = |id: &str, x: f32| ArticulatedBody {
            id: format!("body/{id}"), semantic_label: id.into(), structure_id: format!("structure/{id}"),
            geometry_ids: Vec::new(), physical_class: BodyClass::Rigid, rest_frame: Transform::at([x, 0.0, 0.0]),
            mass_kg: Some(1.0), center_of_mass: None, collision_shape_ids: Vec::new(), inference_confidence: 1.0,
        };
        ir.bodies = vec![body("frame", 0.0), body("a", 0.3), body("b", 1.0)];
        let root = JointDefinition {
            id: "joint/frame".into(), name: "frame".into(), parent_body_id: None, child_body_id: "body/frame".into(),
            joint_type: JointType::Fixed, parent_frame: Transform::default(), child_frame: Transform::default(),
            axes: Vec::new(), drive: None, source_confidence: 1.0, source: "test".into(),
        };
        let a = JointDefinition {
            id: "joint/a".into(), name: "a".into(), parent_body_id: Some("body/frame".into()), child_body_id: "body/a".into(),
            joint_type: JointType::Revolute, parent_frame: Transform::at([0.3, 0.0, 0.0]), child_frame: Transform::default(),
            axes: vec![Ax { axis: [0.0, 0.0, 1.0], unit: crate::canon::articulation::AxisUnit::Radians, min: Some(-1.2), max: Some(1.2) }],
            drive: None, source_confidence: 1.0, source: "test".into(),
        };
        let b = JointDefinition {
            id: "joint/b".into(), name: "b".into(), parent_body_id: Some("body/frame".into()), child_body_id: "body/b".into(),
            joint_type: if target_prismatic { JointType::Prismatic } else { JointType::Revolute },
            parent_frame: Transform::at([1.0, 0.0, 0.0]), child_frame: Transform::default(),
            axes: vec![if target_prismatic {
                Ax { axis: [0.0, 1.0, 0.0], unit: crate::canon::articulation::AxisUnit::Meters, min: Some(-0.2), max: Some(0.2) }
            } else {
                Ax { axis: [0.0, 0.0, 1.0], unit: crate::canon::articulation::AxisUnit::Radians, min: Some(-1.2), max: Some(1.2) }
            }],
            drive: None, source_confidence: 1.0, source: "test".into(),
        };
        ir.joints = vec![root, a, b];
        ir.kinematic_forests.push(KinematicForest {
            id: "forest/frame".into(), root_body_ids: vec!["body/frame".into()],
            joint_ids: vec!["joint/frame".into(), "joint/a".into(), "joint/b".into()],
            transform_convention: "right_handed_meters_y_up_negative_z_forward".into(),
        });
        ir.constraint_graph.constraints.push(MechanicalConstraint {
            id: "constraint/gear".into(), kind: ConstraintType::Gear, body_ids: vec!["body/a".into(), "body/b".into()],
            joint_ids: vec!["joint/a".into(), "joint/b".into()], attachment_frames: Vec::new(),
            scalar_parameters: BTreeMap::new(), notes: "gear".into(), hard: true,
        });
        ir.constraint_graph.couplings.push(JointCoupling {
            id: "coupling/gear".into(), source_joint_id: "joint/a".into(), target_joint_id: "joint/b".into(),
            ratio, offset: 0.0, source_axis: 0, target_axis: 0, relationship: "gear".into(),
        });
        ir
    }

    fn drive(step: usize) -> Vec<(String, f32)> {
        vec![("joint/a".into(), 0.8 * (step as f32 / 60.0 * std::f32::consts::TAU * 0.5).sin())]
    }

    #[test]
    fn gear_coupling_is_enforced_dynamically_across_a_motion_sequence() {
        let ir = mechanism_ir(false, -1.5);
        assert!(ir.validate().is_empty(), "{:?}", ir.validate());
        let mut world = RapierArticulationWorld::from_ir(&ir, None, RapierSimulationConfig {
            gravity: [0.0, -9.81, 0.0], fix_roots: true, ..RapierSimulationConfig::default()
        }).unwrap();
        let r = world.step_coupled(210, 600.0, 60.0, drive).unwrap();
        assert!(r.finite && r.coupling_count == 1);
        assert!(r.max_tracking_error < 0.06, "driver tracking {}", r.max_tracking_error);
        assert!(r.max_coupling_error < 0.06, "gear ratio held within {} rad", r.max_coupling_error);
        assert!(r.max_limit_violation < 0.03, "limits {}", r.max_limit_violation);
        let a = world.joint_coordinate("joint/a").unwrap(); let b = world.joint_coordinate("joint/b").unwrap();
        assert!(a.abs() > 0.05, "the driver actually moved: {a}");
        assert!((b - (-1.5 * a).clamp(-1.2, 1.2)).abs() < 0.06, "b={b} a={a}");
    }

    #[test]
    fn revolute_driver_can_pull_a_prismatic_follower_with_a_mimic_ratio() {
        let ir = mechanism_ir(true, 0.2);
        let mut world = RapierArticulationWorld::from_ir(&ir, None, RapierSimulationConfig { fix_roots: true, ..RapierSimulationConfig::default() }).unwrap();
        let r = world.step_coupled(240, 3000.0, 300.0, drive).unwrap();
        assert!(r.finite && r.max_coupling_error < 0.02, "slider follows within {} m", r.max_coupling_error);
        assert!(r.max_limit_violation < 0.02);
    }

    #[test]
    fn unfixed_roots_fall_but_fixed_roots_hold_still() {
        let ir = mechanism_ir(false, 1.0);
        let mut free = RapierArticulationWorld::from_ir(&ir, None, RapierSimulationConfig::default()).unwrap();
        let r = free.step(60).unwrap();
        assert!(r.body_states.iter().any(|b| b.translation[1] < -0.5));
        let mut held = RapierArticulationWorld::from_ir(&ir, None, RapierSimulationConfig { fix_roots: true, ..RapierSimulationConfig::default() }).unwrap();
        let s = held.step_coupled(60, 600.0, 60.0, |_| vec![("joint/a".into(), 0.0)]).unwrap();
        assert!(s.max_body_speed < 0.5, "held mechanism stays quiet: {}", s.max_body_speed);
    }

    #[test]
    fn backend_rejects_invalid_configuration() {
        let ir = minimal_ir();
        let config = RapierSimulationConfig { timestep_seconds: 0.0, ..RapierSimulationConfig::default() };
        assert!(RapierArticulationWorld::from_ir(&ir, None, config).is_err());
    }
}
