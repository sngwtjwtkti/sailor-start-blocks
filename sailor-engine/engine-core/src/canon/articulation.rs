//! Canonical universal articulation representation (Sprint 003 / F3).
//!
//! The IR deliberately separates kinematic forests, mechanical constraints and
//! continuum deformers. A bone hierarchy is one tool in the representation,
//! not the representation itself. It is versioned independently from the
//! legacy runtime skin-binding arrays so existing assets remain loadable.
use super::coords::{CoordinateSystem, Transform};
use super::ids::ContentHash;
use super::{Issue, Report};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const ARTICULATION_IR_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyClass { Rigid, Skeletal, Soft, Hybrid }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JointType { Fixed, Revolute, Prismatic, Spherical, Planar, Free, Composite }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisUnit { Radians, Meters }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointAxis {
    /// Unit vector in the joint's local frame.
    pub axis: [f32; 3],
    pub unit: AxisUnit,
    pub min: Option<f32>,
    pub max: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointDrive {
    pub mode: DriveMode,
    pub stiffness: f32,
    pub damping: f32,
    pub max_force: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriveMode { Position, Velocity, Force, Passive }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArticulatedBody {
    pub id: String,
    pub semantic_label: String,
    pub structure_id: String,
    /// Geometry part labels associated with this functional body.
    #[serde(default)]
    pub geometry_ids: Vec<String>,
    pub physical_class: BodyClass,
    pub rest_frame: Transform,
    #[serde(default)]
    pub mass_kg: Option<f32>,
    #[serde(default)]
    pub center_of_mass: Option<[f32; 3]>,
    #[serde(default)]
    pub collision_shape_ids: Vec<String>,
    pub inference_confidence: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KinematicForest {
    pub id: String,
    pub root_body_ids: Vec<String>,
    pub joint_ids: Vec<String>,
    pub transform_convention: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointDefinition {
    pub id: String,
    pub name: String,
    pub parent_body_id: Option<String>,
    pub child_body_id: String,
    pub joint_type: JointType,
    /// Frames are local to the corresponding parent/child bodies.
    pub parent_frame: Transform,
    pub child_frame: Transform,
    pub axes: Vec<JointAxis>,
    pub drive: Option<JointDrive>,
    pub source_confidence: f32,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MechanicalConstraintGraph {
    #[serde(default)]
    pub constraints: Vec<MechanicalConstraint>,
    #[serde(default)]
    pub couplings: Vec<JointCoupling>,
}

impl Default for MechanicalConstraintGraph {
    fn default() -> Self { Self { constraints: Vec::new(), couplings: Vec::new() } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintType { Connect, Weld, Gear, Mimic, Tendon, Distance, Contact, ClosedLoop, Custom }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MechanicalConstraint {
    pub id: String,
    pub kind: ConstraintType,
    pub body_ids: Vec<String>,
    #[serde(default)]
    pub joint_ids: Vec<String>,
    #[serde(default)]
    pub attachment_frames: Vec<Transform>,
    #[serde(default)]
    pub scalar_parameters: BTreeMap<String, f32>,
    #[serde(default)]
    pub notes: String,
    pub hard: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointCoupling {
    pub id: String,
    pub source_joint_id: String,
    pub target_joint_id: String,
    /// target = source * ratio + offset. This is intentionally an affine,
    /// auditable relationship rather than an executable expression string.
    pub ratio: f32,
    pub offset: f32,
    pub source_axis: u8,
    pub target_axis: u8,
    pub relationship: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContinuumKind { Spline, Curve, Ribbon, Cage, Volume, SoftBody }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContinuumControlPoint {
    pub id: String,
    pub position: [f32; 3],
    pub tangent: [f32; 3],
    pub pinned: bool,
    pub weight: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContinuumConstraint {
    pub kind: String,
    pub indices: Vec<u32>,
    pub rest_value: f32,
    pub compliance: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TetrahedralVolumeMesh {
    /// Rest-pose volumetric particles in Sailor meters.
    pub vertices: Vec<[f32; 3]>,
    /// Positively oriented tetrahedral cells.
    pub tetrahedra: Vec<[u32; 4]>,
    /// Original production-mesh vertex indices represented by the skin.
    pub skin_vertex_indices: Vec<u32>,
    /// Skin positions in the same order as skin_vertex_indices.
    pub skin_vertices: Vec<[f32; 3]>,
    /// Triangles indexing skin_vertices, not tetrahedral vertices.
    pub skin_triangles: Vec<[u32; 3]>,
    pub source_geometry_hash: Option<ContentHash>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContinuumSystem {
    pub id: String,
    pub kind: ContinuumKind,
    pub structure_ids: Vec<String>,
    pub geometry_ids: Vec<String>,
    pub control_points: Vec<ContinuumControlPoint>,
    #[serde(default)]
    pub constraints: Vec<ContinuumConstraint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_mesh: Option<TetrahedralVolumeMesh>,
    pub stretch_limit: f32,
    pub twist_limit_radians: f32,
    pub simulation_profile: String,
    pub source_confidence: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityState { Supported, Proposed, Blocked, NeedsClarification }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionCapability {
    pub id: String,
    pub action: String,
    pub requested: bool,
    pub state: CapabilityState,
    pub participating_structures: Vec<String>,
    pub required_joint_ids: Vec<String>,
    pub required_constraint_ids: Vec<String>,
    pub confidence: f32,
    pub notes: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeformationMethod { RigidTransform, LinearBlendSkinning, DualQuaternionSkinning, HybridSkinning, Spline, Ribbon, Cage, Volume, XpbdSoftBody, PoseSpaceCorrective, BlendShape }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeformationSystem {
    pub id: String,
    pub name: String,
    pub method: DeformationMethod,
    pub geometry_parts: Vec<String>,
    pub structure_ids: Vec<String>,
    pub joint_ids: Vec<String>,
    pub continuum_system_ids: Vec<String>,
    pub max_influences: u8,
    pub realtime: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeometryBinding {
    pub id: String,
    pub geometry_part: String,
    pub structure_id: String,
    pub deformation_system_id: String,
    /// Empty means "all vertices assigned to this semantic part".
    #[serde(default)]
    pub vertex_indices: Vec<u32>,
    pub confidence: f32,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VertexJointInfluence {
    pub joint_id: String,
    pub weight: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VertexSkinningWeight {
    pub vertex_index: u32,
    pub influences: Vec<VertexJointInfluence>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkinningBinding {
    pub id: String,
    pub geometry_part: String,
    pub deformation_system_id: String,
    pub algorithm: String,
    pub max_influences: u8,
    pub max_normalization_error: f32,
    pub vertex_weights: Vec<VertexSkinningWeight>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HypothesisState { Selected, Alternative, Rejected, RequiresReview }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArticulationHypothesis {
    pub id: String,
    pub structure_id: String,
    pub interpretation: String,
    pub body_class: BodyClass,
    pub deformation_method: DeformationMethod,
    pub confidence: f32,
    pub state: HypothesisState,
    pub evidence: Vec<String>,
    pub assumptions: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StructuralRelationshipKind {
    MorphologyAttachment,
    AabbOverlapCandidate,
    ProximityCandidate,
    SpatiallySeparate,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructuralRelationshipCandidate {
    pub id: String,
    pub source_structure_id: String,
    pub target_structure_id: String,
    pub kind: StructuralRelationshipKind,
    pub aabb_gap_m: f32,
    /// Intersection volume divided by the smaller AABB volume; zero when degenerate.
    pub overlap_ratio: f32,
    /// Heuristic confidence only; must be calibrated against labelled geometry.
    pub confidence: f32,
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshJointHypothesis {
    pub id: String,
    pub geometry_part: String,
    pub normalized_axis_position: f32,
    pub position: [f32; 3],
    pub principal_axis: [f32; 3],
    pub local_radius_m: f32,
    pub confidence: f32,
    pub candidate_types: Vec<JointType>,
    pub evidence: Vec<String>,
    pub ambiguity: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshRegionObservation {
    pub geometry_part: String,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub connected_components: usize,
    pub centroid: [f32; 3],
    pub principal_axis: [f32; 3],
    pub extent_m: f32,
    pub cross_section_radii_m: Vec<f32>,
    pub joint_hypotheses: Vec<MeshJointHypothesis>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshArticulationInference {
    pub algorithm: String,
    pub source_geometry_hash: Option<ContentHash>,
    pub regions: Vec<MeshRegionObservation>,
    pub warnings: Vec<String>,
}

impl Default for MeshArticulationInference {
    fn default() -> Self {
        Self {
            algorithm: "sailor.mesh-structure-observation.v1".into(),
            source_geometry_hash: None,
            regions: Vec::new(),
            warnings: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InferenceReport {
    pub engine: String,
    pub engine_version: String,
    pub input_graph_hash: Option<ContentHash>,
    pub input_geometry_hash: Option<ContentHash>,
    pub requested_capabilities: Vec<String>,
    pub unresolved_ambiguities: Vec<String>,
    pub low_confidence_structures: Vec<String>,
    pub assumptions: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelProvider { SailorDeterministic, TokenRig, Anymate, UniRig, Puppeteer, Rigel3D, AniGen, RigMo, Act, External }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelExecutionState { NotInstalled, Ready, Executed, Failed, DisabledByRightsGate }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RightsState { Approved, Restricted, Unknown }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DatasetRights {
    pub state: RightsState,
    pub sources: Vec<String>,
    pub commercial_training_allowed: bool,
    pub inference_use_allowed: bool,
    pub redistribution_allowed: bool,
    pub review_notes: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelRunProvenance {
    pub provider: ModelProvider,
    pub model_version: String,
    pub execution: ModelExecutionState,
    pub code_license: String,
    pub checkpoint_license: String,
    pub checkpoint_digest: Option<String>,
    pub dataset_rights: DatasetRights,
    pub hardware: Option<String>,
    pub elapsed_ms: Option<u64>,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidationMetric {
    pub name: String,
    pub value: f64,
    pub threshold: f64,
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoseValidationResult {
    pub joint_id: String,
    pub axis: u8,
    pub sample_value: f32,
    pub unit: AxisUnit,
    pub dqs_fifth_percentile_before: f32,
    pub dqs_fifth_percentile_after: f32,
    pub inverted_triangles_before: usize,
    pub inverted_triangles_after: usize,
    pub corrective_applied: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConstraintValidationResult {
    pub constraint_id: String,
    pub kind: ConstraintType,
    pub structurally_valid: bool,
    /// False until a concrete posed body-state is supplied to the mechanical solver.
    pub solver_evaluated: bool,
    pub residual: Option<f32>,
    #[serde(default)]
    pub angular_residual: Option<f32>,
    pub hard: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContinuumValidationResult {
    pub system_id: String,
    pub geometry_vertices: usize,
    pub tested_pose_count: usize,
    pub max_displacement_m: f32,
    pub max_stretch_ratio: f32,
    #[serde(default)]
    pub max_distance_error_m: f32,
    #[serde(default)]
    pub max_bend_error_m: f32,
    pub finite: bool,
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DynamicBodyValidationState {
    pub body_id: String,
    pub translation: [f32; 3],
    pub rotation_xyzw: [f32; 4],
    pub linear_velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub is_sleeping: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DynamicPhysicsValidationReport {
    pub executed: bool,
    pub steps: usize,
    pub simulated_seconds: f32,
    pub expected_body_count: usize,
    pub observed_body_count: usize,
    pub contact_pair_count: usize,
    pub supported_joint_count: usize,
    pub expected_joint_count: usize,
    pub unsupported_joint_ids: Vec<String>,
    pub supported_constraint_count: usize,
    pub expected_constraint_count: usize,
    pub unsupported_constraint_ids: Vec<String>,
    pub soft_body_count: usize,
    pub expected_soft_body_count: usize,
    pub unsupported_continuum_ids: Vec<String>,
    pub finite: bool,
    pub states: Vec<DynamicBodyValidationState>,
    pub errors: Vec<String>,
}

impl Default for DynamicPhysicsValidationReport {
    fn default() -> Self {
        Self {
            executed: false, steps: 0, simulated_seconds: 0.0,
            expected_body_count: 0, observed_body_count: 0, contact_pair_count: 0,
            supported_joint_count: 0, expected_joint_count: 0, unsupported_joint_ids: Vec::new(),
            supported_constraint_count: 0, expected_constraint_count: 0, unsupported_constraint_ids: Vec::new(),
            soft_body_count: 0, expected_soft_body_count: 0, unsupported_continuum_ids: Vec::new(),
            finite: false, states: Vec::new(), errors: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArticulationValidationReport {
    pub passed: bool,
    pub metrics: Vec<ValidationMetric>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub tested_pose_count: usize,
    pub tested_constraint_count: usize,
    pub tested_geometry_binding_count: usize,
    pub tested_continuum_system_count: usize,
    #[serde(default)]
    pub pose_results: Vec<PoseValidationResult>,
    #[serde(default)]
    pub continuum_results: Vec<ContinuumValidationResult>,
    #[serde(default)]
    pub constraint_results: Vec<ConstraintValidationResult>,
    #[serde(default)]
    pub dynamic_physics: DynamicPhysicsValidationReport,
}

impl Default for ArticulationValidationReport {
    fn default() -> Self {
        Self { passed: false, metrics: Vec::new(), errors: Vec::new(), warnings: Vec::new(),
            tested_pose_count: 0, tested_constraint_count: 0, tested_geometry_binding_count: 0,
            tested_continuum_system_count: 0, pose_results: Vec::new(), continuum_results: Vec::new(),
            constraint_results: Vec::new(), dynamic_physics: DynamicPhysicsValidationReport::default() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SailorArticulationIR {
    pub schema_version: u32,
    pub id: String,
    pub asset_id: String,
    pub revision: u32,
    pub character_graph_revision: u32,
    pub coordinate_system: CoordinateSystem,
    pub graph_hash: Option<ContentHash>,
    pub geometry_hash: Option<ContentHash>,
    pub bodies: Vec<ArticulatedBody>,
    pub kinematic_forests: Vec<KinematicForest>,
    pub joints: Vec<JointDefinition>,
    pub constraint_graph: MechanicalConstraintGraph,
    pub continuum_systems: Vec<ContinuumSystem>,
    pub motion_capabilities: Vec<MotionCapability>,
    pub deformation_systems: Vec<DeformationSystem>,
    pub geometry_bindings: Vec<GeometryBinding>,
    #[serde(default)]
    pub skinning_bindings: Vec<SkinningBinding>,
    pub hypotheses: Vec<ArticulationHypothesis>,
    #[serde(default)]
    pub structural_relationships: Vec<StructuralRelationshipCandidate>,
    #[serde(default)]
    pub mesh_inference: MeshArticulationInference,
    pub inference: InferenceReport,
    pub model_runs: Vec<ModelRunProvenance>,
    pub validation: ArticulationValidationReport,
}

impl SailorArticulationIR {
    pub fn empty(asset_id: &str) -> Self {
        Self {
            schema_version: ARTICULATION_IR_SCHEMA_VERSION,
            id: format!("articulation/{asset_id}/1"),
            asset_id: asset_id.to_string(),
            revision: 1,
            character_graph_revision: 1,
            coordinate_system: CoordinateSystem::SAILOR,
            graph_hash: None,
            geometry_hash: None,
            bodies: Vec::new(),
            kinematic_forests: Vec::new(),
            joints: Vec::new(),
            constraint_graph: MechanicalConstraintGraph::default(),
            continuum_systems: Vec::new(),
            motion_capabilities: Vec::new(),
            deformation_systems: Vec::new(),
            geometry_bindings: Vec::new(),
            skinning_bindings: Vec::new(),
            hypotheses: Vec::new(),
            structural_relationships: Vec::new(),
            mesh_inference: MeshArticulationInference::default(),
            inference: InferenceReport {
                engine: "sailor.articulation-intelligence".into(),
                engine_version: env!("CARGO_PKG_VERSION").into(),
                input_graph_hash: None,
                input_geometry_hash: None,
                requested_capabilities: Vec::new(),
                unresolved_ambiguities: Vec::new(),
                low_confidence_structures: Vec::new(),
                assumptions: Vec::new(),
                warnings: Vec::new(),
            },
            model_runs: Vec::new(),
            validation: ArticulationValidationReport::default(),
        }
    }

    pub fn validate(&self) -> Report {
        let mut r = Vec::new();
        if self.schema_version != ARTICULATION_IR_SCHEMA_VERSION {
            r.push(Issue::new("/articulation_ir/schema_version", "unsupported articulation IR schema"));
        }
        if self.id.trim().is_empty() || self.asset_id.trim().is_empty() {
            r.push(Issue::new("/articulation_ir", "id and asset_id must be non-empty"));
        }
        if self.revision == 0 || self.character_graph_revision == 0 {
            r.push(Issue::new("/articulation_ir/revision", "revisions are one-based"));
        }
        r.extend(self.coordinate_system.validate("/articulation_ir/coordinate_system"));

        let mut body_ids = BTreeSet::new();
        let mut structures = BTreeSet::new();
        for (i, b) in self.bodies.iter().enumerate() {
            let p = format!("/articulation_ir/bodies/{i}");
            if b.id.is_empty() || !body_ids.insert(b.id.as_str()) {
                r.push(Issue::new(format!("{p}/id"), "body id must be unique and non-empty"));
            }
            if b.structure_id.is_empty() || !structures.insert(b.structure_id.as_str()) {
                r.push(Issue::new(format!("{p}/structure_id"), "structure ids must be unique and non-empty"));
            }
            if b.semantic_label.is_empty() { r.push(Issue::new(format!("{p}/semantic_label"), "semantic label is empty")); }
            if !(0.0..=1.0).contains(&b.inference_confidence) || !b.inference_confidence.is_finite() {
                r.push(Issue::new(format!("{p}/inference_confidence"), "confidence must be finite and in [0,1]"));
            }
            if b.mass_kg.map_or(false, |m| !m.is_finite() || m <= 0.0) {
                r.push(Issue::new(format!("{p}/mass_kg"), "mass must be finite and positive"));
            }
            if b.center_of_mass.map_or(false, |v| !v.iter().all(|x| x.is_finite())) {
                r.push(Issue::new(format!("{p}/center_of_mass"), "center of mass is non-finite"));
            }
            r.extend(b.rest_frame.validate(&format!("{p}/rest_frame")));
        }

        let mut joint_ids = BTreeSet::new();
        let mut child_owner = BTreeMap::<&str, &str>::new();
        let mut parent_edges = Vec::<(&str, &str)>::new();
        for (i, j) in self.joints.iter().enumerate() {
            let p = format!("/articulation_ir/joints/{i}");
            if j.id.is_empty() || !joint_ids.insert(j.id.as_str()) {
                r.push(Issue::new(format!("{p}/id"), "joint id must be unique and non-empty"));
            }
            if !body_ids.contains(j.child_body_id.as_str()) {
                r.push(Issue::new(format!("{p}/child_body_id"), "unknown child body"));
            }
            if let Some(parent) = &j.parent_body_id {
                if !body_ids.contains(parent.as_str()) {
                    r.push(Issue::new(format!("{p}/parent_body_id"), "unknown parent body"));
                }
                if parent == &j.child_body_id {
                    r.push(Issue::new(format!("{p}/parent_body_id"), "joint cannot connect a body to itself"));
                }
                parent_edges.push((parent.as_str(), j.child_body_id.as_str()));
            }
            if let Some(previous) = child_owner.insert(j.child_body_id.as_str(), j.id.as_str()) {
                r.push(Issue::new(format!("{p}/child_body_id"), format!("body already driven by joint '{previous}'")));
            }
            if !(0.0..=1.0).contains(&j.source_confidence) || !j.source_confidence.is_finite() {
                r.push(Issue::new(format!("{p}/source_confidence"), "confidence must be finite and in [0,1]"));
            }
            r.extend(j.parent_frame.validate(&format!("{p}/parent_frame")));
            r.extend(j.child_frame.validate(&format!("{p}/child_frame")));
            for (k, axis) in j.axes.iter().enumerate() {
                let n = axis.axis.iter().map(|v| v * v).sum::<f32>().sqrt();
                if !axis.axis.iter().all(|v| v.is_finite()) || (n - 1.0).abs() > 1e-3 {
                    r.push(Issue::new(format!("{p}/axes/{k}/axis"), "joint axis must be a finite unit vector"));
                }
                if axis.min.map_or(false, |v| !v.is_finite()) || axis.max.map_or(false, |v| !v.is_finite()) {
                    r.push(Issue::new(format!("{p}/axes/{k}"), "joint limits must be finite"));
                }
                if matches!((axis.min, axis.max), (Some(a), Some(b)) if a > b) {
                    r.push(Issue::new(format!("{p}/axes/{k}"), "joint minimum exceeds maximum"));
                }
                let expected_unit = match j.joint_type {
                    JointType::Revolute | JointType::Spherical => Some(AxisUnit::Radians),
                    JointType::Prismatic => Some(AxisUnit::Meters),
                    JointType::Free if k < 3 => Some(AxisUnit::Meters),
                    JointType::Free => Some(AxisUnit::Radians),
                    JointType::Planar if k < 2 => Some(AxisUnit::Meters),
                    JointType::Planar => Some(AxisUnit::Radians),
                    _ => None,
                };
                if expected_unit.map_or(false, |unit| axis.unit != unit) {
                    r.push(Issue::new(format!("{p}/axes/{k}/unit"), "axis unit is inconsistent with joint type"));
                }
            }
            let expected = match j.joint_type {
                JointType::Fixed => Some(0), JointType::Revolute | JointType::Prismatic => Some(1),
                JointType::Spherical | JointType::Planar => Some(3), JointType::Free => Some(6),
                JointType::Composite => None,
            };
            if expected.map_or(false, |n| j.axes.len() != n) {
                r.push(Issue::new(format!("{p}/axes"), format!("{} joint expects {} axes, found {}", format!("{:?}", j.joint_type), expected.unwrap(), j.axes.len())));
            }
            if let Some(d) = &j.drive {
                if !d.stiffness.is_finite() || d.stiffness < 0.0 || !d.damping.is_finite() || d.damping < 0.0
                    || d.max_force.map_or(false, |v| !v.is_finite() || v <= 0.0) {
                    r.push(Issue::new(format!("{p}/drive"), "invalid drive parameters"));
                }
            }
        }
        if child_owner.len() != body_ids.len() {
            r.push(Issue::new("/articulation_ir/joints", "every articulated body must be driven by exactly one joint, including each forest root"));
        }
        // Every kinematic component must be a forest. Closed loops live in the
        // separate constraint graph and therefore cannot create parent cycles.
        let mut children = BTreeMap::<&str, Vec<&str>>::new();
        for (p, c) in &parent_edges { children.entry(*p).or_default().push(*c); }
        let mut visiting = BTreeSet::new();
        let mut visited = BTreeSet::new();
        fn visit<'a>(n: &'a str, edges: &BTreeMap<&'a str, Vec<&'a str>>, visiting: &mut BTreeSet<&'a str>, visited: &mut BTreeSet<&'a str>) -> bool {
            if visited.contains(n) { return true; }
            if !visiting.insert(n) { return false; }
            if let Some(cs) = edges.get(n) { for c in cs { if !visit(c, edges, visiting, visited) { return false; } } }
            visiting.remove(n); visited.insert(n); true
        }
        for b in &self.bodies {
            if !visit(b.id.as_str(), &children, &mut visiting, &mut visited) {
                r.push(Issue::new("/articulation_ir/joints", "kinematic parent relationships contain a cycle"));
                break;
            }
        }

        let mut forest_ids = BTreeSet::new();
        let mut forest_joint_membership = BTreeSet::new();
        for (i, f) in self.kinematic_forests.iter().enumerate() {
            let p = format!("/articulation_ir/kinematic_forests/{i}");
            if f.id.is_empty() || !forest_ids.insert(f.id.as_str()) { r.push(Issue::new(format!("{p}/id"), "forest id must be unique and non-empty")); }
            if f.root_body_ids.is_empty() { r.push(Issue::new(format!("{p}/root_body_ids"), "forest must have at least one root")); }
            for id in &f.root_body_ids { if !body_ids.contains(id.as_str()) { r.push(Issue::new(format!("{p}/root_body_ids"), "unknown root body")); } }
            let mut local_joint_ids = BTreeSet::new();
            for id in &f.joint_ids {
                if !joint_ids.contains(id.as_str()) { r.push(Issue::new(format!("{p}/joint_ids"), "unknown joint")); }
                if !local_joint_ids.insert(id.as_str()) { r.push(Issue::new(format!("{p}/joint_ids"), "duplicate joint in forest")); }
                if !forest_joint_membership.insert(id.as_str()) { r.push(Issue::new(format!("{p}/joint_ids"), "joint appears in more than one kinematic forest")); }
            }
        }
        if forest_joint_membership.len() != joint_ids.len() {
            r.push(Issue::new("/articulation_ir/kinematic_forests", "kinematic forests must cover every joint exactly once"));
        }
        let expected_roots: BTreeSet<&str> = self.joints.iter()
            .filter(|joint| joint.parent_body_id.is_none())
            .map(|joint| joint.child_body_id.as_str()).collect();
        let declared_roots: BTreeSet<&str> = self.kinematic_forests.iter()
            .flat_map(|forest| forest.root_body_ids.iter().map(String::as_str)).collect();
        if expected_roots != declared_roots {
            r.push(Issue::new("/articulation_ir/kinematic_forests/root_body_ids",
                "declared forest roots differ from joint bodies that have no parent"));
        }
        let expected_roots: BTreeSet<&str> = self.joints.iter()
            .filter(|joint| joint.parent_body_id.is_none())
            .map(|joint| joint.child_body_id.as_str()).collect();
        let declared_roots: BTreeSet<&str> = self.kinematic_forests.iter()
            .flat_map(|forest| forest.root_body_ids.iter().map(String::as_str)).collect();
        if expected_roots != declared_roots {
            r.push(Issue::new("/articulation_ir/kinematic_forests/root_body_ids", "declared forest roots differ from joints without parent bodies"));
        }

        let mut constraint_ids = BTreeSet::new();
        for (i, c) in self.constraint_graph.constraints.iter().enumerate() {
            let p = format!("/articulation_ir/constraint_graph/constraints/{i}");
            if c.id.is_empty() || !constraint_ids.insert(c.id.as_str()) { r.push(Issue::new(format!("{p}/id"), "constraint id must be unique and non-empty")); }
            for id in &c.body_ids { if !body_ids.contains(id.as_str()) { r.push(Issue::new(format!("{p}/body_ids"), "unknown body")); } }
            for id in &c.joint_ids { if !joint_ids.contains(id.as_str()) { r.push(Issue::new(format!("{p}/joint_ids"), "unknown joint")); } }
            if !c.attachment_frames.is_empty() && c.attachment_frames.len() != c.body_ids.len() {
                r.push(Issue::new(format!("{p}/attachment_frames"), "attachment frame count must match body count"));
            }
            for (frame_index, frame) in c.attachment_frames.iter().enumerate() {
                r.extend(frame.validate(&format!("{p}/attachment_frames/{frame_index}")));
            }
            let min_bodies = match c.kind { ConstraintType::Connect | ConstraintType::Weld | ConstraintType::Distance | ConstraintType::Gear | ConstraintType::Mimic | ConstraintType::ClosedLoop => 2, _ => 1 };
            if c.body_ids.len() < min_bodies { r.push(Issue::new(format!("{p}/body_ids"), "constraint has too few bodies")); }
            if c.scalar_parameters.values().any(|v| !v.is_finite()) { r.push(Issue::new(format!("{p}/scalar_parameters"), "non-finite parameter")); }
        }
        for (i, c) in self.constraint_graph.constraints.iter().enumerate() {
            if c.kind == ConstraintType::ClosedLoop && c.attachment_frames.len() != 2 {
                r.push(Issue::new(format!("/articulation_ir/constraint_graph/constraints/{i}/attachment_frames"), "closed-loop constraints require two explicit attachment frames"));
            }
        }
        let mut coupling_ids = BTreeSet::new();
        for (i, c) in self.constraint_graph.couplings.iter().enumerate() {
            let p = format!("/articulation_ir/constraint_graph/couplings/{i}");
            if c.id.is_empty() || !coupling_ids.insert(c.id.as_str()) { r.push(Issue::new(format!("{p}/id"), "coupling id must be unique and non-empty")); }
            if !joint_ids.contains(c.source_joint_id.as_str()) || !joint_ids.contains(c.target_joint_id.as_str()) {
                r.push(Issue::new(format!("{p}"), "coupling refers to an unknown joint"));
            }
            if !c.ratio.is_finite() || !c.offset.is_finite() { r.push(Issue::new(format!("{p}"), "coupling coefficients must be finite")); }
            if c.source_axis as usize >= self.joints.iter().find(|j| j.id == c.source_joint_id).map_or(0, |j| j.axes.len())
                || c.target_axis as usize >= self.joints.iter().find(|j| j.id == c.target_joint_id).map_or(0, |j| j.axes.len()) {
                r.push(Issue::new(format!("{p}"), "coupling axis index is out of range"));
            }
        }

        let mut continuum_ids = BTreeSet::new();
        for (i, c) in self.continuum_systems.iter().enumerate() {
            let p = format!("/articulation_ir/continuum_systems/{i}");
            if c.id.is_empty() || !continuum_ids.insert(c.id.as_str()) { r.push(Issue::new(format!("{p}/id"), "continuum id must be unique and non-empty")); }
            if c.structure_ids.is_empty() { r.push(Issue::new(format!("{p}/structure_ids"), "continuum system needs a structure")); }
            for id in &c.structure_ids { if !structures.contains(id.as_str()) { r.push(Issue::new(format!("{p}/structure_ids"), "unknown structure")); } }
            if c.control_points.len() < 2 { r.push(Issue::new(format!("{p}/control_points"), "continuum curve needs at least two control points")); }
            let mut control_point_ids = BTreeSet::new();
            for (k, cp) in c.control_points.iter().enumerate() {
                if cp.id.is_empty() || !control_point_ids.insert(cp.id.as_str()) {
                    r.push(Issue::new(format!("{p}/control_points/{k}/id"), "control point id must be unique and non-empty"));
                }
                if cp.id.is_empty() || !cp.position.iter().all(|v| v.is_finite()) || !cp.tangent.iter().all(|v| v.is_finite())
                    || !cp.weight.is_finite() || cp.weight < 0.0 {
                    r.push(Issue::new(format!("{p}/control_points/{k}"), "invalid control point"));
                }
            }
            if !c.stretch_limit.is_finite() || c.stretch_limit < 1.0 || !c.twist_limit_radians.is_finite() || c.twist_limit_radians < 0.0
                || !(0.0..=1.0).contains(&c.source_confidence) {
                r.push(Issue::new(format!("{p}"), "invalid continuum limits or confidence"));
            }
            if c.constraints.iter().any(|x| {
                let expected = match x.kind.as_str() { "edge_length" => Some(2), "bend_chord" => Some(3), _ => None };
                !x.rest_value.is_finite() || x.rest_value < 0.0 || !x.compliance.is_finite() || x.compliance < 0.0
                    || expected.map_or(true, |count| x.indices.len() != count)
                    || x.indices.iter().any(|&index| index as usize >= c.control_points.len())
            }) {
                r.push(Issue::new(format!("{p}/constraints"), "invalid continuum constraint type, arity, numeric value or control-point index"));
            }
            if let Some(volume) = &c.volume_mesh {
                if volume.vertices.len() < 4 || volume.tetrahedra.is_empty() {
                    r.push(Issue::new(format!("{p}/volume_mesh"), "FEM requires at least four volume vertices and one tetrahedron"));
                }
                if volume.source_geometry_hash.as_ref() != self.geometry_hash.as_ref() {
                    r.push(Issue::new(format!("{p}/volume_mesh/source_geometry_hash"), "tetrahedral volume was not derived from the current geometry revision"));
                }
                if volume.vertices.iter().any(|vertex| !vertex.iter().all(|value| value.is_finite())) {
                    r.push(Issue::new(format!("{p}/volume_mesh/vertices"), "tetrahedral volume contains non-finite vertices"));
                }
                for (tet_index, tet) in volume.tetrahedra.iter().enumerate() {
                    if tet.iter().any(|&index| index as usize >= volume.vertices.len()) {
                        r.push(Issue::new(format!("{p}/volume_mesh/tetrahedra/{tet_index}"), "tetrahedron vertex index is out of range"));
                        continue;
                    }
                    let a = glam::Vec3::from(volume.vertices[tet[0] as usize]);
                    let b = glam::Vec3::from(volume.vertices[tet[1] as usize]);
                    let c0 = glam::Vec3::from(volume.vertices[tet[2] as usize]);
                    let d = glam::Vec3::from(volume.vertices[tet[3] as usize]);
                    let signed_volume = (b - a).dot((c0 - a).cross(d - a)) / 6.0;
                    if !signed_volume.is_finite() || signed_volume <= 1e-10 {
                        r.push(Issue::new(format!("{p}/volume_mesh/tetrahedra/{tet_index}"), "tetrahedra must have strictly positive non-degenerate signed volume"));
                    }
                }
                if volume.skin_vertex_indices.len() != volume.skin_vertices.len() {
                    r.push(Issue::new(format!("{p}/volume_mesh/skin_vertices"), "skin vertex positions and original mesh indices differ in length"));
                }
                if volume.skin_vertex_indices.iter().copied().collect::<BTreeSet<_>>().len() != volume.skin_vertex_indices.len() {
                    r.push(Issue::new(format!("{p}/volume_mesh/skin_vertex_indices"), "skin mesh vertex mapping contains duplicates"));
                }
                if volume.skin_vertices.iter().any(|vertex| !vertex.iter().all(|value| value.is_finite()))
                    || volume.skin_triangles.iter().flatten().any(|&index| index as usize >= volume.skin_vertices.len()) {
                    r.push(Issue::new(format!("{p}/volume_mesh/skin"), "skin mesh contains invalid coordinates or indices"));
                }
            }
            for id in &c.geometry_ids {
                if id.trim().is_empty() { r.push(Issue::new(format!("{p}/geometry_ids"), "geometry id is empty")); }
            }
        }

        let mut deformation_ids = BTreeSet::new();
        for (i, d) in self.deformation_systems.iter().enumerate() {
            let p = format!("/articulation_ir/deformation_systems/{i}");
            if d.id.is_empty() || !deformation_ids.insert(d.id.as_str()) { r.push(Issue::new(format!("{p}/id"), "deformation system id must be unique and non-empty")); }
            for id in &d.structure_ids { if !structures.contains(id.as_str()) { r.push(Issue::new(format!("{p}/structure_ids"), "unknown structure")); } }
            for id in &d.joint_ids { if !joint_ids.contains(id.as_str()) { r.push(Issue::new(format!("{p}/joint_ids"), "unknown joint")); } }
            for id in &d.continuum_system_ids { if !continuum_ids.contains(id.as_str()) { r.push(Issue::new(format!("{p}/continuum_system_ids"), "unknown continuum system")); } }
            if d.max_influences == 0 || d.max_influences > 8 {
                r.push(Issue::new(format!("{p}/max_influences"), "max influences must be within 1..=8"));
            }
        }
        let mut skinning_ids = BTreeSet::new();
        for (i, binding) in self.skinning_bindings.iter().enumerate() {
            let p = format!("/articulation_ir/skinning_bindings/{i}");
            if binding.id.is_empty() || !skinning_ids.insert(binding.id.as_str()) {
                r.push(Issue::new(format!("{p}/id"), "skinning binding id must be unique and non-empty"));
            }
            if binding.geometry_part.trim().is_empty() || binding.algorithm.trim().is_empty() {
                r.push(Issue::new(format!("{p}"), "geometry part and skinning algorithm are required"));
            }
            if !deformation_ids.contains(binding.deformation_system_id.as_str()) {
                r.push(Issue::new(format!("{p}/deformation_system_id"), "unknown deformation system"));
            }
            if binding.max_influences == 0 || binding.max_influences > 8
                || !binding.max_normalization_error.is_finite() || binding.max_normalization_error < 0.0 {
                r.push(Issue::new(format!("{p}"), "invalid influence ceiling or normalization error"));
            }
            let mut vertex_ids = BTreeSet::new();
            let mut measured_error = 0.0f32;
            for (j, vertex) in binding.vertex_weights.iter().enumerate() {
                let vp = format!("{p}/vertex_weights/{j}");
                if !vertex_ids.insert(vertex.vertex_index) {
                    r.push(Issue::new(format!("{vp}/vertex_index"), "duplicate vertex in skinning binding"));
                }
                if vertex.influences.is_empty() || vertex.influences.len() > binding.max_influences as usize {
                    r.push(Issue::new(format!("{vp}/influences"), "vertex influence count is empty or exceeds the declared maximum"));
                }
                let mut influence_ids = BTreeSet::new();
                let mut sum = 0.0f32;
                for (k, influence) in vertex.influences.iter().enumerate() {
                    if !joint_ids.contains(influence.joint_id.as_str()) {
                        r.push(Issue::new(format!("{vp}/influences/{k}/joint_id"), "unknown joint influence"));
                    }
                    if !influence_ids.insert(influence.joint_id.as_str()) {
                        r.push(Issue::new(format!("{vp}/influences/{k}/joint_id"), "duplicate joint influence"));
                    }
                    if !influence.weight.is_finite() || influence.weight < 0.0 {
                        r.push(Issue::new(format!("{vp}/influences/{k}/weight"), "weight must be finite and non-negative"));
                    } else {
                        sum += influence.weight;
                    }
                }
                measured_error = measured_error.max((sum - 1.0).abs());
            }
            if (measured_error - binding.max_normalization_error).abs() > 1e-5 {
                r.push(Issue::new(format!("{p}/max_normalization_error"), "declared normalization error differs from measured vertex weights"));
            }
            if measured_error > 1e-4 {
                r.push(Issue::new(format!("{p}/vertex_weights"), format!("skin weights violate partition of unity (max error {measured_error:.3e})")));
            }
        }

        let mut binding_ids = BTreeSet::new();
        for (i, b) in self.geometry_bindings.iter().enumerate() {
            let p = format!("/articulation_ir/geometry_bindings/{i}");
            if b.id.is_empty() || !binding_ids.insert(b.id.as_str()) { r.push(Issue::new(format!("{p}/id"), "binding id must be unique and non-empty")); }
            if !structures.contains(b.structure_id.as_str()) { r.push(Issue::new(format!("{p}/structure_id"), "unknown structure")); }
            if !deformation_ids.contains(b.deformation_system_id.as_str()) { r.push(Issue::new(format!("{p}/deformation_system_id"), "unknown deformation system")); }
            if !(0.0..=1.0).contains(&b.confidence) || !b.confidence.is_finite() { r.push(Issue::new(format!("{p}/confidence"), "confidence must be finite and in [0,1]")); }
            let mut seen_vertices = BTreeSet::new();
            if b.vertex_indices.iter().any(|v| !seen_vertices.insert(*v)) {
                r.push(Issue::new(format!("{p}/vertex_indices"), "vertex indices must be unique within a geometry binding"));
            }
        }

        let mut capability_ids = BTreeSet::new();
        for (i, c) in self.motion_capabilities.iter().enumerate() {
            let p = format!("/articulation_ir/motion_capabilities/{i}");
            if c.id.is_empty() || !capability_ids.insert(c.id.as_str()) { r.push(Issue::new(format!("{p}/id"), "capability id must be unique and non-empty")); }
            for id in &c.participating_structures { if !structures.contains(id.as_str()) { r.push(Issue::new(format!("{p}/participating_structures"), "unknown structure")); } }
            for id in &c.required_joint_ids { if !joint_ids.contains(id.as_str()) { r.push(Issue::new(format!("{p}/required_joint_ids"), "unknown joint")); } }
            if c.confidence < 0.0 || c.confidence > 1.0 || !c.confidence.is_finite() { r.push(Issue::new(format!("{p}/confidence"), "confidence must be finite and in [0,1]")); }
            for id in &c.required_constraint_ids {
                if !self.constraint_graph.constraints.iter().any(|x| &x.id == id) { r.push(Issue::new(format!("{p}/required_constraint_ids"), "unknown constraint")); }
            }
            if c.state == CapabilityState::Supported
                && (c.participating_structures.is_empty() || (c.required_joint_ids.is_empty() && c.required_constraint_ids.is_empty())) {
                r.push(Issue::new(format!("{p}"), "a supported capability needs participating structures and at least one required joint or constraint"));
            }
        }
        if self.mesh_inference.algorithm.trim().is_empty() {
            r.push(Issue::new("/articulation_ir/mesh_inference/algorithm", "mesh inference algorithm identifier is required"));
        }
        let mut mesh_region_ids = BTreeSet::new();
        let mut mesh_hypothesis_ids = BTreeSet::new();
        for (i, region) in self.mesh_inference.regions.iter().enumerate() {
            let p = format!("/articulation_ir/mesh_inference/regions/{i}");
            if region.geometry_part.trim().is_empty() || !mesh_region_ids.insert(region.geometry_part.as_str()) {
                r.push(Issue::new(format!("{p}/geometry_part"), "mesh region geometry part must be unique and non-empty"));
            }
            if region.vertex_count == 0 || region.triangle_count == 0 || region.connected_components == 0 {
                r.push(Issue::new(format!("{p}"), "mesh region must contain vertices, triangles and a connected component"));
            }
            let axis_length = region.principal_axis.iter().map(|v| v * v).sum::<f32>().sqrt();
            if !region.centroid.iter().all(|v| v.is_finite()) || !region.principal_axis.iter().all(|v| v.is_finite())
                || !region.extent_m.is_finite() || region.extent_m <= 0.0 || (axis_length - 1.0).abs() > 1e-3
                || region.cross_section_radii_m.iter().any(|v| !v.is_finite() || *v < 0.0) {
                r.push(Issue::new(format!("{p}"), "mesh observation contains invalid geometry measurements"));
            }
            for (j, hypothesis) in region.joint_hypotheses.iter().enumerate() {
                let hp = format!("{p}/joint_hypotheses/{j}");
                if hypothesis.id.is_empty() || !mesh_hypothesis_ids.insert(hypothesis.id.as_str()) {
                    r.push(Issue::new(format!("{hp}/id"), "mesh joint hypothesis id must be unique and non-empty"));
                }
                let joint_axis_length = hypothesis.principal_axis.iter().map(|v| v * v).sum::<f32>().sqrt();
                if hypothesis.geometry_part != region.geometry_part
                    || !hypothesis.position.iter().all(|v| v.is_finite())
                    || !hypothesis.normalized_axis_position.is_finite()
                    || !(0.0..=1.0).contains(&hypothesis.normalized_axis_position)
                    || !hypothesis.local_radius_m.is_finite() || hypothesis.local_radius_m < 0.0
                    || !hypothesis.confidence.is_finite() || !(0.0..=1.0).contains(&hypothesis.confidence)
                    || (joint_axis_length - 1.0).abs() > 1e-3
                    || hypothesis.candidate_types.is_empty() {
                    r.push(Issue::new(format!("{hp}"), "mesh joint hypothesis contains invalid geometry or confidence"));
                }
            }
        }
        let mut relationship_ids = BTreeSet::new();
        for (i, relation) in self.structural_relationships.iter().enumerate() {
            let p = format!("/articulation_ir/structural_relationships/{i}");
            if relation.id.is_empty() || !relationship_ids.insert(relation.id.as_str()) {
                r.push(Issue::new(format!("{p}/id"), "relationship id must be unique and non-empty"));
            }
            if !structures.contains(relation.source_structure_id.as_str())
                || !structures.contains(relation.target_structure_id.as_str())
                || relation.source_structure_id == relation.target_structure_id {
                r.push(Issue::new(format!("{p}"), "relationship must reference two distinct known structures"));
            }
            if !relation.aabb_gap_m.is_finite() || relation.aabb_gap_m < 0.0
                || !relation.overlap_ratio.is_finite() || !(0.0..=1.0).contains(&relation.overlap_ratio)
                || !relation.confidence.is_finite() || !(0.0..=1.0).contains(&relation.confidence) {
                r.push(Issue::new(format!("{p}"), "relationship metrics must be finite and within valid ranges"));
            }
        }
        let mut hypothesis_ids = BTreeSet::new();
        for (i, h) in self.hypotheses.iter().enumerate() {
            let p = format!("/articulation_ir/hypotheses/{i}");
            if h.id.is_empty() || !hypothesis_ids.insert(h.id.as_str()) { r.push(Issue::new(format!("{p}/id"), "hypothesis id must be unique and non-empty")); }
            if !structures.contains(h.structure_id.as_str()) { r.push(Issue::new(format!("{p}/structure_id"), "unknown structure")); }
            if !h.confidence.is_finite() || !(0.0..=1.0).contains(&h.confidence) { r.push(Issue::new(format!("{p}/confidence"), "confidence must be finite and in [0,1]")); }
        }
        if self.inference.engine.trim().is_empty() || self.inference.engine_version.trim().is_empty() {
            r.push(Issue::new("/articulation_ir/inference", "engine and version are required"));
        }
        for (i, run) in self.model_runs.iter().enumerate() {
            if run.model_version.trim().is_empty() {
                r.push(Issue::new(format!("/articulation_ir/model_runs/{i}"), "model version is required"));
            }
            if run.execution == ModelExecutionState::Executed
                && run.provider != ModelProvider::SailorDeterministic
                && (run.dataset_rights.state != RightsState::Approved || !run.dataset_rights.inference_use_allowed
                    || run.checkpoint_digest.as_deref().unwrap_or("").trim().is_empty()) {
                r.push(Issue::new(format!("/articulation_ir/model_runs/{i}"), "learned model execution lacks an approved inference-rights record or pinned checkpoint digest"));
            }
        }
        if self.validation.tested_pose_count != self.validation.pose_results.len() {
            r.push(Issue::new("/articulation_ir/validation/pose_results", "pose result count differs from tested_pose_count"));
        }
        if self.validation.tested_constraint_count != self.validation.constraint_results.len() {
            r.push(Issue::new("/articulation_ir/validation/constraint_results", "constraint result count differs from tested_constraint_count"));
        }
        if self.validation.tested_continuum_system_count != self.validation.continuum_results.len() {
            r.push(Issue::new("/articulation_ir/validation/continuum_results", "continuum result count differs from tested_continuum_system_count"));
        }
        let dynamic = &self.validation.dynamic_physics;
        if dynamic.executed {
            if !dynamic.simulated_seconds.is_finite() || dynamic.simulated_seconds < 0.0
                || dynamic.observed_body_count != dynamic.states.len()
                || dynamic.observed_body_count > dynamic.expected_body_count
                || dynamic.supported_joint_count + dynamic.unsupported_joint_ids.len() != dynamic.expected_joint_count
                || dynamic.supported_constraint_count + dynamic.unsupported_constraint_ids.len() != dynamic.expected_constraint_count
                || dynamic.soft_body_count + dynamic.unsupported_continuum_ids.len() != dynamic.expected_soft_body_count {
                r.push(Issue::new("/articulation_ir/validation/dynamic_physics", "dynamic physics report counts are inconsistent"));
            }
            for (i, state) in dynamic.states.iter().enumerate() {
                if !body_ids.contains(state.body_id.as_str())
                    || !state.translation.iter().all(|v| v.is_finite())
                    || !state.rotation_xyzw.iter().all(|v| v.is_finite())
                    || !state.linear_velocity.iter().all(|v| v.is_finite())
                    || !state.angular_velocity.iter().all(|v| v.is_finite()) {
                    r.push(Issue::new(format!("/articulation_ir/validation/dynamic_physics/states/{i}"), "dynamic body state has invalid references or non-finite values"));
                }
            }
            if dynamic.finite && !dynamic.errors.is_empty() {
                r.push(Issue::new("/articulation_ir/validation/dynamic_physics/finite", "dynamic report cannot be finite while errors remain"));
            }
        }
        for (i, result) in self.validation.continuum_results.iter().enumerate() {
            if !continuum_ids.contains(result.system_id.as_str()) || !result.max_displacement_m.is_finite()
                || result.max_displacement_m < 0.0 || !result.max_stretch_ratio.is_finite() || result.max_stretch_ratio < 0.0
                || !result.max_distance_error_m.is_finite() || result.max_distance_error_m < 0.0
                || !result.max_bend_error_m.is_finite() || result.max_bend_error_m < 0.0
                || (result.passed && (!result.finite || result.tested_pose_count == 0)) {
                r.push(Issue::new(format!("/articulation_ir/validation/continuum_results/{i}"), "invalid continuum result or unknown system"));
            }
        }
        for (i, metric) in self.validation.metrics.iter().enumerate() {
            if metric.name.trim().is_empty() || !metric.value.is_finite() || !metric.threshold.is_finite() {
                r.push(Issue::new(format!("/articulation_ir/validation/metrics/{i}"), "metric name, value and threshold must be present and finite"));
            }
        }
        for (i, pose) in self.validation.pose_results.iter().enumerate() {
            let axis = self.joints.iter().find(|joint| joint.id == pose.joint_id)
                .and_then(|joint| joint.axes.get(pose.axis as usize));
            if !joint_ids.contains(pose.joint_id.as_str()) || axis.is_none() || axis.map_or(false, |a| a.unit != pose.unit)
                || !pose.sample_value.is_finite() || !pose.dqs_fifth_percentile_before.is_finite()
                || !pose.dqs_fifth_percentile_after.is_finite() {
                r.push(Issue::new(format!("/articulation_ir/validation/pose_results/{i}"), "invalid pose result, unknown joint/axis, or mismatched unit"));
            }
        }
        for (i, result) in self.validation.constraint_results.iter().enumerate() {
            let source = self.constraint_graph.constraints.iter().find(|constraint| constraint.id == result.constraint_id);
            if !constraint_ids.contains(result.constraint_id.as_str()) || source.map_or(true, |c| c.kind != result.kind || c.hard != result.hard) {
                r.push(Issue::new(format!("/articulation_ir/validation/constraint_results/{i}"), "unknown constraint result or mismatched constraint metadata"));
            }
            if result.solver_evaluated != result.residual.is_some()
                || result.residual.map_or(false, |v| !v.is_finite() || v < 0.0)
                || result.angular_residual.map_or(false, |v| !v.is_finite() || v < 0.0)
                || (result.kind == ConstraintType::Weld && result.solver_evaluated && result.angular_residual.is_none()) {
                r.push(Issue::new(format!("/articulation_ir/validation/constraint_results/{i}"), "constraint solve evidence is inconsistent"));
            }
        }
        if self.validation.passed && (!self.validation.errors.is_empty()
            || self.validation.metrics.iter().any(|metric| !metric.passed)) {
            r.push(Issue::new("/articulation_ir/validation/passed", "validation cannot pass while errors or failed metrics remain"));
        }
        r
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> { serde_json::to_string_pretty(self) }
    pub fn from_json(s: &str) -> Result<Self, String> {
        let ir: Self = serde_json::from_str(s).map_err(|e| e.to_string())?;
        let issues = ir.validate();
        if issues.is_empty() { Ok(ir) } else { Err(issues.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("; ")) }
    }
}
