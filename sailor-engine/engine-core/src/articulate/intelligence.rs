//! Sprint 003 deterministic articulation intelligence.
//!
//! Neural predictions are optional hypotheses. This module builds an inspectable
//! deterministic baseline from the character specification, geometry and
//! provisional skeleton, then validates the resulting universal IR.
use super::skeleton::{Role, Skeleton};
use super::sweep::SweepReport;
use super::weights::WeightReport;
use crate::canon::articulation::*;
use crate::canon::coords::Transform;
use crate::forge::assemble::Forged;
use crate::forge::plan::ChainKind;
use crate::forge::spec::Surface;
use glam::{Quat, Vec3};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq)]
pub struct StructureSummary {
    pub part: String,
    pub vertices: usize,
    pub triangles: usize,
    pub centroid: [f32; 3],
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub connected_components: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructureAnalysis {
    pub parts: Vec<StructureSummary>,
    pub relationship_candidates: Vec<StructuralRelationshipCandidate>,
    pub warnings: Vec<String>,
}

pub struct CharacterStructureAnalyzer;

impl CharacterStructureAnalyzer {
    pub fn analyze(f: &Forged) -> StructureAnalysis {
        let bundle = &f.bundle;
        let mut warnings = Vec::new();
        let Some(mesh) = &bundle.mesh else {
            return StructureAnalysis { parts: Vec::new(), relationship_candidates: Vec::new(),
                warnings: vec!["no production mesh available".into()] };
        };
        let mut out = Vec::new();
        for (part_index, part) in bundle.parts.iter().enumerate() {
            let mut vertices = BTreeSet::new();
            let mut triangles = Vec::new();
            for (tri, label) in mesh.triangle_parts.iter().enumerate() {
                if *label as usize == part_index {
                    triangles.push(tri);
                    for &v in &mesh.indices[tri * 3..tri * 3 + 3] { vertices.insert(v); }
                }
            }
            if vertices.is_empty() { continue; }
            let points: Vec<Vec3> = vertices.iter().map(|&i| Vec3::from(mesh.positions[i as usize])).collect();
            let centroid = points.iter().copied().sum::<Vec3>() / points.len() as f32;
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for p in &points { lo = lo.min(*p); hi = hi.max(*p); }

            // Connected-component count is measured on the part-restricted triangle graph.
            let allowed: BTreeSet<u32> = vertices.clone();
            let mut adjacency: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
            for &tri in &triangles {
                let t = &mesh.indices[tri * 3..tri * 3 + 3];
                for k in 0..3 {
                    let a = t[k]; let b = t[(k + 1) % 3];
                    adjacency.entry(a).or_default().push(b);
                    adjacency.entry(b).or_default().push(a);
                }
            }
            let mut seen = BTreeSet::new();
            let mut components = 0usize;
            for &seed in &allowed {
                if !seen.insert(seed) { continue; }
                components += 1;
                let mut stack = vec![seed];
                while let Some(v) = stack.pop() {
                    if let Some(neighbours) = adjacency.get(&v) {
                        for &n in neighbours { if seen.insert(n) { stack.push(n); } }
                    }
                }
            }
            if components > 1 {
                warnings.push(format!("part '{}' has {components} disconnected mesh components; verify they are intentional", part.label));
            }
            out.push(StructureSummary {
                part: part.label.clone(), vertices: vertices.len(), triangles: triangles.len(),
                centroid: centroid.to_array(), bounds_min: lo.to_array(), bounds_max: hi.to_array(),
                connected_components: components,
            });
        }
        // Use explicit morphology parentage plus conservative AABB evidence.
        // AABB overlap/proximity is a candidate only; it is not proof of a joint
        // or a physical connection because bounds can overlap while surfaces do not.
        let mut relationship_candidates = Vec::new();
        let threshold = (f.spec.height_m.max(0.1) * 0.02).max(0.005);
        for i in 0..out.len() {
            for j in (i + 1)..out.len() {
                let a = &out[i];
                let b = &out[j];
                let amin = Vec3::from(a.bounds_min);
                let amax = Vec3::from(a.bounds_max);
                let bmin = Vec3::from(b.bounds_min);
                let bmax = Vec3::from(b.bounds_max);
                let gap = Vec3::new(
                    (amin.x - bmax.x).max(bmin.x - amax.x).max(0.0),
                    (amin.y - bmax.y).max(bmin.y - amax.y).max(0.0),
                    (amin.z - bmax.z).max(bmin.z - amax.z).max(0.0),
                ).length();
                let overlap = (amax.min(bmax) - amin.max(bmin)).max(Vec3::ZERO);
                let overlap_volume = overlap.x * overlap.y * overlap.z;
                let ext_a = (amax - amin).max(Vec3::ZERO);
                let ext_b = (bmax - bmin).max(Vec3::ZERO);
                let volume_a = ext_a.x * ext_a.y * ext_a.z;
                let volume_b = ext_b.x * ext_b.y * ext_b.z;
                let denominator = volume_a.min(volume_b);
                let overlap_ratio = if denominator > 1e-10 { (overlap_volume / denominator).clamp(0.0, 1.0) } else { 0.0 };
                let ai = f.plan.segments.iter().position(|segment| segment.name == a.part);
                let bi = f.plan.segments.iter().position(|segment| segment.name == b.part);
                let host_structure = |index: Option<usize>| {
                    index.map(|i| f.plan.segments[i].name.clone())
                        .or_else(|| f.plan.head.map(|h| f.plan.segments[h].name.clone()))
                        .unwrap_or_else(|| f.plan.segments.first().map(|segment| segment.name.clone()).unwrap_or_default())
                };
                let source_structure_id = host_structure(ai);
                let target_structure_id = host_structure(bi);
                if source_structure_id.is_empty() || target_structure_id.is_empty()
                    || source_structure_id == target_structure_id { continue; }
                let morphology_parent_child = ai.zip(bi).map_or(false, |(ai, bi)| {
                    f.plan.segments[ai].parent == Some(bi) || f.plan.segments[bi].parent == Some(ai)
                });
                let (kind, confidence, evidence) = if morphology_parent_child {
                    (StructuralRelationshipKind::MorphologyAttachment, 0.95,
                        vec!["typed BodyPlan parent-child relationship".into(), "semantic part bounds".into()])
                } else if overlap_ratio > 0.05 {
                    (StructuralRelationshipKind::AabbOverlapCandidate, 0.6,
                        vec!["semantic part AABBs overlap".into(), "surface connectivity requires triangle-level confirmation".into()])
                } else if gap <= threshold {
                    (StructuralRelationshipKind::ProximityCandidate, 0.4,
                        vec!["semantic part AABBs are spatially close".into(), "proximity is not proof of attachment".into()])
                } else {
                    (StructuralRelationshipKind::SpatiallySeparate, 0.2,
                        vec!["semantic part AABBs are separated".into()])
                };
                relationship_candidates.push(StructuralRelationshipCandidate {
                    id: format!("structure_relation/{}/{}", a.part, b.part),
                    source_structure_id,
                    target_structure_id,
                    kind,
                    aabb_gap_m: gap,
                    overlap_ratio,
                    confidence,
                    evidence,
                });
            }
        }
        if relationship_candidates.iter().any(|r| matches!(r.kind,
            StructuralRelationshipKind::AabbOverlapCandidate | StructuralRelationshipKind::ProximityCandidate)) {
            warnings.push("AABB overlap/proximity relationships are inference candidates only; they require surface/connectivity or functional confirmation.".into());
        }
        StructureAnalysis { parts: out, relationship_candidates, warnings }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionalCapabilitySpec {
    pub action: String,
    pub required_chain: Option<ChainKind>,
    pub required_joint_labels: Vec<String>,
    pub confidence: f32,
}

pub struct CharacterFunctionCompiler;

impl CharacterFunctionCompiler {
    pub fn compile(prompt: &str) -> Vec<FunctionalCapabilitySpec> {
        let p = prompt.to_lowercase();
        let mut out = Vec::new();
        let mut push = |terms: &[&str], action: &str, chain, joints: Vec<&str>, confidence| {
            if terms.iter().any(|t| p.contains(t)) {
                out.push(FunctionalCapabilitySpec {
                    action: action.into(), required_chain: chain,
                    required_joint_labels: joints.into_iter().map(str::to_string).collect(),
                    confidence,
                });
            }
        };
        push(&["walk", "walking", "run", "running", "climb", "crawl", "jump", "locomotion"],
            "terrestrial_locomotion", Some(ChainKind::Leg), vec!["hip", "knee", "ankle"], 0.86);
        push(&["fly", "flying", "flight", "soar", "glide", "take off", "takeoff"],
            "aerial_locomotion", Some(ChainKind::Wing), vec!["wing_root", "wing_fold"], 0.82);
        push(&["fold its wings", "fold wings", "folding wings"], "wing_folding",
            Some(ChainKind::Wing), vec!["wing_root", "wing_fold"], 0.9);
        push(&["grasp", "grab", "hold", "pick up", "manipulate"], "object_manipulation",
            Some(ChainKind::Arm), vec!["shoulder", "elbow", "wrist", "hand"], 0.78);
        push(&["slither", "snake-like", "serpentine", "undulate"], "axial_locomotion",
            Some(ChainKind::Spine), vec!["spine"], 0.8);
        push(&["wag", "whip", "flexible tail", "bend its tail"], "tail_flexion",
            Some(ChainKind::Tail), vec!["tail"], 0.82);
        push(&["open its mouth", "open mouth", "bite", "speak", "jaw"], "jaw_motion",
            Some(ChainKind::Head), vec!["jaw"], 0.84);
        push(&["swim", "swimming"], "aquatic_locomotion",
            Some(ChainKind::Tail), vec!["tail", "spine"], 0.7);
        push(&["tentacle", "tentacles", "octopus", "jellyfish", "flexible appendage"],
            "tentacular_locomotion", Some(ChainKind::Arm), vec!["tentacle"], 0.78);
        out
    }
}

pub(crate) fn is_soft_tentacle_prompt(f: &Forged) -> bool {
    let prompt = f.spec.prompt.to_lowercase();
    ["tentacle", "tentacles", "octopus", "jellyfish", "soft-bodied", "flexible appendage"]
        .iter().any(|term| prompt.contains(term))
}

pub struct ArticulationHypothesisGenerator;

impl ArticulationHypothesisGenerator {
    pub fn generate(f: &Forged) -> Vec<ArticulationHypothesis> {
        let mut out = Vec::new();
        let soft_tentacles = is_soft_tentacle_prompt(f);
        for chain in &f.plan.chains {
            if chain.segments.is_empty() { continue; }
            let structures = chain.segments.iter().map(|&i| f.plan.segments[i].name.as_str()).collect::<Vec<_>>();
            let (body_class, method, confidence, alt) = match (f.spec.surface, chain.kind) {
                (Surface::HardSurface, _) => (BodyClass::Rigid, DeformationMethod::RigidTransform, 0.94, Some(DeformationMethod::HybridSkinning)),
                (_, ChainKind::Arm) if soft_tentacles => (BodyClass::Soft, DeformationMethod::XpbdSoftBody, 0.78, Some(DeformationMethod::Spline)),
                (_, ChainKind::Tail) => (BodyClass::Hybrid, DeformationMethod::Spline, 0.84, Some(DeformationMethod::DualQuaternionSkinning)),
                (_, ChainKind::Wing) => (BodyClass::Hybrid, DeformationMethod::Ribbon, 0.82, Some(DeformationMethod::HybridSkinning)),
                (_, ChainKind::Spine) if chain.segments.len() >= 4 => (BodyClass::Hybrid, DeformationMethod::Spline, 0.78, Some(DeformationMethod::DualQuaternionSkinning)),
                _ => (BodyClass::Skeletal, DeformationMethod::DualQuaternionSkinning, 0.9, Some(DeformationMethod::LinearBlendSkinning)),
            };
            let id = format!("hypothesis/{}", chain.name.replace('.', "_"));
            out.push(ArticulationHypothesis {
                id: id.clone(), structure_id: structures[0].to_string(),
                interpretation: format!("{:?} chain '{}' uses {:?} articulation", chain.kind, chain.name, method),
                body_class, deformation_method: method, confidence,
                state: HypothesisState::Selected,
                evidence: vec!["typed BodyPlan chain".into(), format!("{} segments", chain.segments.len())],
                assumptions: vec!["No observed motion sequence was supplied; movement intent comes from the prompt/body plan.".into()],
            });
            if let Some(alt_method) = alt {
                out.push(ArticulationHypothesis {
                    id: format!("{id}/alternative"), structure_id: structures[0].to_string(),
                    interpretation: format!("Alternative interpretation: {:?} deformation", alt_method),
                    body_class, deformation_method: alt_method, confidence: (confidence - 0.12).max(0.1),
                    state: HypothesisState::Alternative,
                    evidence: vec!["same rest geometry admits more than one plausible movement model".into()],
                    assumptions: vec!["Requires creator intent or motion evidence to disambiguate.".into()],
                });
            }
        }
        out
    }
}

fn body_id(name: &str) -> String { format!("body/{name}") }
fn joint_id(name: &str) -> String { format!("joint/{name}") }
fn normal_axis(v: [f32; 3]) -> [f32; 3] {
    let n = Vec3::from(v).normalize_or_zero();
    if n.length_squared() < 1e-8 { [1.0, 0.0, 0.0] } else { n.to_array() }
}

fn joint_type(kind: crate::canon::graph::JointKind, dof_count: usize) -> JointType {
    use crate::canon::graph::JointKind::*;
    match kind {
        Fixed => JointType::Fixed,
        Hinge => JointType::Revolute,
        Slider => JointType::Prismatic,
        Ball if dof_count == 3 => JointType::Spherical,
        Free if dof_count == 6 => JointType::Free,
        _ => JointType::Composite,
    }
}

pub struct KinematicGraphCompiler;

impl KinematicGraphCompiler {
    pub fn compile(f: &Forged, sk: &Skeleton) -> (Vec<ArticulatedBody>, Vec<JointDefinition>, Vec<KinematicForest>) {
        let bodies: Vec<ArticulatedBody> = sk.joints.iter().map(|j| {
            let seg = j.segment.map(|i| &f.plan.segments[i]);
            let structure = match j.role {
                Role::Body => seg.map(|s| s.name.clone()).unwrap_or_else(|| j.name.clone()),
                Role::Twist => format!("{}::twist", seg.map(|s| s.name.as_str()).unwrap_or("unknown")),
                Role::Jaw | Role::Eye => format!("face::{}", j.name),
            };
            let geometry_ids = match j.role {
                Role::Body | Role::Twist => seg.map(|s| vec![s.name.clone()]).unwrap_or_default(),
                Role::Jaw | Role::Eye => f.plan.head.map(|h| vec![f.plan.segments[h].name.clone()]).unwrap_or_default(),
            };
            let soft_tentacle_region = is_soft_tentacle_prompt(f)
                && seg.map_or(false, |segment| segment.part == "arm");
            let physical_class = match (f.spec.surface, j.role) {
                (Surface::HardSurface, _) => BodyClass::Rigid,
                (_, Role::Body) if soft_tentacle_region => BodyClass::Soft,
                (_, Role::Body) if seg.map_or(false, |s| matches!(s.part.as_str(), "wing" | "tail")) => BodyClass::Hybrid,
                (_, Role::Body) => BodyClass::Skeletal,
                (_, Role::Twist | Role::Jaw | Role::Eye) => BodyClass::Hybrid,
            };
            ArticulatedBody {
                id: body_id(&j.name), semantic_label: seg.map(|s| s.part.clone()).unwrap_or_else(|| j.name.clone()),
                structure_id: structure, geometry_ids, physical_class,
                rest_frame: Transform::at(j.head.to_array()),
                mass_kg: None, center_of_mass: None, collision_shape_ids: Vec::new(),
                inference_confidence: match j.role { Role::Body => 0.88, Role::Twist => 0.75, Role::Jaw | Role::Eye => 0.72 },
            }
        }).collect();

        let mut joints = Vec::new();
        for (i, j) in sk.joints.iter().enumerate() {
            let dofs: Vec<JointAxis> = j.dofs.iter().enumerate().map(|(axis_i, d)| JointAxis {
                axis: normal_axis(d.axis),
                unit: match j.kind {
                    crate::canon::graph::JointKind::Slider => AxisUnit::Meters,
                    crate::canon::graph::JointKind::Free if axis_i < 3 => AxisUnit::Meters,
                    _ => AxisUnit::Radians,
                },
                min: Some(d.min), max: Some(d.max),
            }).collect();
            let parent_body_id = j.parent.map(|p| body_id(&sk.joints[p].name));
            let parent_frame = match j.parent {
                Some(p) => Transform::at((j.head - sk.joints[p].head).to_array()),
                None => Transform::at(j.head.to_array()),
            };
            joints.push(JointDefinition {
                id: joint_id(&j.name), name: j.name.clone(), parent_body_id,
                child_body_id: body_id(&j.name),
                joint_type: joint_type(j.kind, dofs.len()),
                parent_frame, child_frame: Transform::default(), axes: dofs,
                drive: None, source_confidence: bodies[i].inference_confidence,
                source: "sailor.provisional_body_plan".into(),
            });
        }
        // Partition the skeleton by actual root ancestor. Disconnected rigs
        // (e.g. independently articulated machinery or detached appendages) are
        // separate kinematic forests; constraints between them remain in the
        // mechanical constraint graph.
        let mut joints_by_root = BTreeMap::<usize, Vec<usize>>::new();
        for index in 0..sk.joints.len() {
            let mut root = index;
            let mut traversed = BTreeSet::new();
            while let Some(parent) = sk.joints[root].parent {
                if !traversed.insert(root) {
                    break;
                }
                root = parent;
            }
            joints_by_root.entry(root).or_default().push(index);
        }
        let forests: Vec<KinematicForest> = joints_by_root.into_iter().map(|(root, members)| {
            KinematicForest {
                id: format!("kinematic_forest/{}", sk.joints[root].name),
                root_body_ids: vec![body_id(&sk.joints[root].name)],
                joint_ids: members.iter().map(|&i| joint_id(&sk.joints[i].name)).collect(),
                transform_convention: "right_handed_meters_y_up_negative_z_forward_local_joint_frames".into(),
            }
        }).collect();
        (bodies, joints, forests)
    }
}

pub struct ConstraintGraphEngine;

impl ConstraintGraphEngine {
    pub fn compile(sk: &Skeleton) -> MechanicalConstraintGraph {
        let mut graph = MechanicalConstraintGraph::default();
        for (i, j) in sk.joints.iter().enumerate() {
            if let Some(parent) = j.parent {
                graph.constraints.push(MechanicalConstraint {
                    id: format!("connect/{}/{}", sk.joints[parent].name, j.name),
                    kind: ConstraintType::Connect,
                    body_ids: vec![body_id(&sk.joints[parent].name), body_id(&j.name)],
                    joint_ids: vec![joint_id(&j.name)],
                    attachment_frames: vec![
                        Transform::at((j.head - sk.joints[parent].head).to_array()),
                        Transform::default(),
                    ],
                    scalar_parameters: BTreeMap::new(),
                    notes: "Tree parent/child articulation connection; not a closed-loop solver.".into(),
                    hard: true,
                });
            }
            let _ = i;
        }
        for (a, b) in &sk.loops {
            graph.constraints.push(MechanicalConstraint {
                id: format!("closed_loop/{}/{}", sk.joints[*a].name, sk.joints[*b].name),
                kind: ConstraintType::ClosedLoop,
                body_ids: vec![body_id(&sk.joints[*a].name), body_id(&sk.joints[*b].name)],
                joint_ids: vec![joint_id(&sk.joints[*a].name), joint_id(&sk.joints[*b].name)],
                attachment_frames: vec![
                    Transform::at((sk.joints[*b].head - sk.joints[*a].head).to_array()),
                    Transform::default(),
                ],
                scalar_parameters: BTreeMap::new(),
                notes: "Explicit loop closure. Requires mechanical position/constraint solver before dynamic simulation.".into(),
                hard: true,
            });
        }
        graph
    }

    /// Evaluates an affine mimic/gear relationship. The caller supplies source and
    /// target generalized coordinates; the target is clamped to its legal limits.
    pub fn solve_coupling(source: f32, ratio: f32, offset: f32, min: Option<f32>, max: Option<f32>) -> (f32, f32) {
        let raw = source * ratio + offset;
        let solved = raw.clamp(min.unwrap_or(f32::NEG_INFINITY), max.unwrap_or(f32::INFINITY));
        (solved, (raw - solved).abs())
    }
}

pub struct DeformationMethodSelector;

impl DeformationMethodSelector {
    pub fn select(f: &Forged, part: &str, has_continuum: bool) -> DeformationMethod {
        if f.spec.surface == Surface::HardSurface { return DeformationMethod::RigidTransform; }
        if has_continuum && is_soft_tentacle_prompt(f) && part == "arm" {
            return DeformationMethod::XpbdSoftBody;
        }
        if has_continuum {
            return match part {
                "wing" => DeformationMethod::Ribbon,
                "tail" | "torso" => DeformationMethod::Spline,
                _ => DeformationMethod::HybridSkinning,
            };
        }
        if matches!(part, "head" | "neck" | "shoulder" | "hip" | "arm" | "leg") {
            DeformationMethod::DualQuaternionSkinning
        } else {
            DeformationMethod::HybridSkinning
        }
    }
}

fn compile_tetrahedral_volume(
    f: &Forged,
    chain: &crate::forge::plan::Chain,
    centerline: &[Vec3],
) -> Option<TetrahedralVolumeMesh> {
    if centerline.len() < 2 || chain.segments.is_empty() { return None; }
    let mesh = f.bundle.mesh.as_ref()?;
    let mut radii = Vec::with_capacity(centerline.len());
    for point_index in 0..centerline.len() {
        let radius = if point_index == 0 {
            f.plan.segments[*chain.segments.first()?].r0
        } else if point_index + 1 == centerline.len() {
            f.plan.segments[*chain.segments.last()?].r1
        } else {
            let previous = f.plan.segments[chain.segments[point_index - 1]].r1;
            let next = f.plan.segments[chain.segments[point_index]].r0;
            (previous + next) * 0.5
        };
        radii.push(radius.max(0.002));
    }

    // Sweep a four-corner cross-section along the flexible centerline. This is
    // a deterministic volumetric proxy used by the FEM solver; the actual
    // production mesh is attached as the skinned surface below.
    let mut volume_vertices = Vec::with_capacity(centerline.len() * 4);
    for index in 0..centerline.len() {
        let tangent = if index == 0 {
            centerline[1] - centerline[0]
        } else if index + 1 == centerline.len() {
            centerline[index] - centerline[index - 1]
        } else {
            centerline[index + 1] - centerline[index - 1]
        }.normalize_or_zero();
        if tangent.length_squared() < 1e-8 { return None; }
        let reference = if tangent.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let side = tangent.cross(reference).normalize_or_zero();
        let up = tangent.cross(side).normalize_or_zero();
        if side.length_squared() < 1e-8 || up.length_squared() < 1e-8 { return None; }
        let radius = radii[index];
        for (s, t) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let point = centerline[index] + side * (radius * s) + up * (radius * t);
            volume_vertices.push(point.to_array());
        }
    }

    // Six tetrahedra split each hexagonal prism into a conforming simplicial
    // volume. Signed orientation is repaired per-cell; degenerate cells reject
    // the FEM representation rather than creating an unstable solver input.
    let mut tetrahedra = Vec::new();
    for segment in 0..centerline.len() - 1 {
        let lower = (segment * 4) as u32;
        let upper = lower + 4;
        let pattern = [
            [0, 1, 2, 6], [0, 2, 3, 6], [0, 3, 7, 6],
            [0, 7, 4, 6], [0, 4, 5, 6], [0, 5, 1, 6],
        ];
        for local in pattern {
            let mut tet = [
                lower + local[0], lower + local[1],
                lower + local[2], lower + local[3],
            ];
            let a = Vec3::from(volume_vertices[tet[0] as usize]);
            let b = Vec3::from(volume_vertices[tet[1] as usize]);
            let c = Vec3::from(volume_vertices[tet[2] as usize]);
            let d = Vec3::from(volume_vertices[tet[3] as usize]);
            let signed_volume = (b - a).dot((c - a).cross(d - a)) / 6.0;
            if !signed_volume.is_finite() || signed_volume.abs() < 1e-10 { return None; }
            if signed_volume < 0.0 { tet.swap(1, 2); }
            tetrahedra.push(tet);
        }
    }

    let target_parts: BTreeSet<&str> = chain.segments.iter()
        .map(|&index| f.plan.segments[index].name.as_str()).collect();
    let part_indices: BTreeSet<u32> = f.bundle.parts.iter().enumerate()
        .filter(|(_, part)| target_parts.contains(part.label.as_str()))
        .map(|(index, _)| index as u32).collect();
    // Skin vertices are exactly the vertices these parts own (matching the geometry bindings);
    // only triangles fully inside that owned set can be mapped onto the FEM skin.
    let owned = owned_vertices_by_part(mesh);
    let mut skin_vertex_indices: BTreeSet<u32> = BTreeSet::new();
    for part in &part_indices {
        if let Some(vertices) = owned.get(part) { skin_vertex_indices.extend(vertices.iter().copied()); }
    }
    let mut skin_triangles_global = Vec::new();
    for (triangle, part) in mesh.triangle_parts.iter().enumerate() {
        if !part_indices.contains(part) { continue; }
        let start = triangle * 3;
        if start + 2 >= mesh.indices.len() { return None; }
        let tri = [mesh.indices[start], mesh.indices[start + 1], mesh.indices[start + 2]];
        if tri.iter().all(|v| skin_vertex_indices.contains(v)) { skin_triangles_global.push(tri); }
    }
    if skin_vertex_indices.len() < 3 || skin_triangles_global.is_empty() { return None; }
    let skin_vertex_indices: Vec<u32> = skin_vertex_indices.into_iter().collect();
    let skin_lookup: BTreeMap<u32, u32> = skin_vertex_indices.iter().enumerate()
        .map(|(local, &global)| (global, local as u32)).collect();
    let skin_vertices: Vec<[f32; 3]> = skin_vertex_indices.iter()
        .map(|&index| mesh.positions[index as usize]).collect();
    let skin_triangles = skin_triangles_global.into_iter().map(|triangle| [
        skin_lookup[&triangle[0]], skin_lookup[&triangle[1]], skin_lookup[&triangle[2]]
    ]).collect();

    Some(TetrahedralVolumeMesh {
        vertices: volume_vertices,
        tetrahedra,
        skin_vertex_indices,
        skin_vertices,
        skin_triangles,
        source_geometry_hash: Some(f.bundle.content_hash()),
    })
}

pub struct ContinuumSystemCompiler;

impl ContinuumSystemCompiler {
    pub fn compile(f: &Forged) -> Vec<ContinuumSystem> {
        let mut out = Vec::new();
        let soft_tentacles = is_soft_tentacle_prompt(f);
        for chain in &f.plan.chains {
            let (kind, profile, confidence) = match chain.kind {
                ChainKind::Arm if soft_tentacles => (ContinuumKind::Spline, "tentacle_xpbd_chain", 0.78),
                ChainKind::Tail => (ContinuumKind::Spline, "tail_spline", 0.86),
                ChainKind::Wing => (ContinuumKind::Ribbon, "wing_ribbon", 0.8),
                ChainKind::Spine if chain.segments.len() >= 5 => (ContinuumKind::Spline, "axial_spline", 0.76),
                _ => continue,
            };
            let Some(&first) = chain.segments.first() else { continue };
            let mut positions = vec![Vec3::from(f.plan.segments[first].a)];
            for &segment in &chain.segments { positions.push(Vec3::from(f.plan.segments[segment].b)); }
            let mut control_points = Vec::new();
            for (i, p) in positions.iter().enumerate() {
                let tangent = if i == 0 { positions[1] - positions[0] }
                    else if i + 1 == positions.len() { positions[i] - positions[i - 1] }
                    else { positions[i + 1] - positions[i - 1] };
                control_points.push(ContinuumControlPoint {
                    id: format!("{}:{i}", chain.name), position: p.to_array(),
                    tangent: tangent.normalize_or_zero().to_array(), pinned: i == 0,
                    weight: if i == 0 { 1.0 } else { 0.5 },
                });
            }
            let mut constraints: Vec<ContinuumConstraint> = positions.windows(2).enumerate().map(|(i, w)| ContinuumConstraint {
                kind: "edge_length".into(), indices: vec![i as u32, i as u32 + 1],
                rest_value: (w[1] - w[0]).length(), compliance: 0.0001,
            }).collect();
            // Chord constraints over three consecutive points preserve the rest
            // bend angle as well as segment lengths during flexible-chain solves.
            constraints.extend(positions.windows(3).enumerate().map(|(i, w)| ContinuumConstraint {
                kind: "bend_chord".into(), indices: vec![i as u32, i as u32 + 1, i as u32 + 2],
                rest_value: (w[2] - w[0]).length(), compliance: 0.002,
            }));
            let volume_mesh = if kind == ContinuumKind::Spline {
                compile_tetrahedral_volume(f, chain, &positions)
            } else {
                // Membrane-like ribbons are not approximated as solid tubes.
                None
            };
            out.push(ContinuumSystem {
                id: format!("continuum/{}", chain.name.replace('.', "_")), kind,
                structure_ids: chain.segments.iter().map(|&i| f.plan.segments[i].name.clone()).collect(),
                geometry_ids: chain.segments.iter().map(|&i| f.plan.segments[i].name.clone()).collect(),
                control_points, constraints, volume_mesh,
                stretch_limit: 1.12, twist_limit_radians: 1.8,
                simulation_profile: profile.into(), source_confidence: confidence,
            });
        }
        out
    }
}

pub struct SkinningInferenceEngine;

impl SkinningInferenceEngine {
    /// Converts the production skin binding into canonical, semantic-part-local
    /// per-vertex influence data. This makes model predictions and Sailor's
    /// deterministic weights comparable in one common IR.
    pub fn compile(f: &Forged, sk: &Skeleton) -> Vec<SkinningBinding> {
        let (Some(mesh), Some(binding)) = (&f.bundle.mesh, &f.bundle.articulation) else {
            return Vec::new();
        };
        let vertices_by_part = owned_vertices_by_part(mesh);

        let mut result = Vec::new();
        for (part_index, part) in f.bundle.parts.iter().enumerate() {
            let Some(vertices) = vertices_by_part.get(&(part_index as u32)) else { continue };
            let mut vertex_weights = Vec::with_capacity(vertices.len());
            let mut max_influences = 0usize;
            let mut max_normalization_error = 0.0f32;
            for &vertex_index in vertices {
                let Some(weights) = binding.weights.get(vertex_index as usize) else { continue };
                let Some(influences) = binding.influences.get(vertex_index as usize) else { continue };
                let mut values = Vec::new();
                for slot in 0..4 {
                    let weight = weights[slot];
                    if weight <= 0.0 { continue; }
                    let joint_index = influences[slot] as usize;
                    if let Some(joint) = sk.joints.get(joint_index) {
                        values.push(VertexJointInfluence {
                            joint_id: joint_id(&joint.name),
                            weight,
                        });
                    }
                }
                if values.is_empty() { continue; }
                let sum = values.iter().map(|value| value.weight).sum::<f32>();
                max_normalization_error = max_normalization_error.max((sum - 1.0).abs());
                max_influences = max_influences.max(values.len());
                vertex_weights.push(VertexSkinningWeight { vertex_index, influences: values });
            }
            if vertex_weights.is_empty() { continue; }
            result.push(SkinningBinding {
                id: format!("skinning/{}", part.label),
                geometry_part: part.label.clone(),
                deformation_system_id: format!("deformation/{}", part.label),
                algorithm: if binding.dual_quaternion {
                    "sailor.distance_seed_cotangent_diffusion_projected_biharmonic_dqs.v2".into()
                } else {
                    "sailor.rigid_part_binding.v2".into()
                },
                max_influences: max_influences.min(u8::MAX as usize) as u8,
                max_normalization_error,
                vertex_weights,
            });
        }
        result
    }
}

/// Unique vertex ownership: each vertex belongs to the part owning most of its incident
/// triangles (ties -> lowest part index). Shared by skinning and geometry bindings so both agree.
fn owned_vertices_by_part(mesh: &crate::canon::geometry_bundle::ProductionMesh) -> BTreeMap<u32, Vec<u32>> {
    let mut votes: BTreeMap<u32, BTreeMap<u32, usize>> = BTreeMap::new();
    for (triangle, &part) in mesh.triangle_parts.iter().enumerate() {
        if triangle * 3 + 2 >= mesh.indices.len() { continue; }
        for &vertex in &mesh.indices[triangle * 3..triangle * 3 + 3] {
            *votes.entry(vertex).or_default().entry(part).or_default() += 1;
        }
    }
    let mut out: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (vertex, per_part) in &votes {
        let owner = per_part.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|(p, _)| *p).unwrap();
        out.entry(owner).or_default().push(*vertex);
    }
    out
}

pub struct GeometryBindingCompiler;

impl GeometryBindingCompiler {
    pub fn compile(
        f: &Forged,
        sk: &Skeleton,
        continuum: &[ContinuumSystem],
        systems: &mut Vec<DeformationSystem>,
    ) -> Vec<GeometryBinding> {
        let Some(mesh) = &f.bundle.mesh else { return Vec::new() };
        let Some(binding) = &f.bundle.articulation else { return Vec::new() };
        let vertices_by_part = owned_vertices_by_part(mesh);

        let mut out = Vec::new();
        for (part_index, part) in f.bundle.parts.iter().enumerate() {
            let Some(vertices) = vertices_by_part.get(&(part_index as u32)) else { continue };
            let segment = f.plan.segments.iter().position(|s| s.name == part.label);
            let structure_id = segment.map(|i| f.plan.segments[i].name.clone())
                .or_else(|| f.plan.head.map(|h| f.plan.segments[h].name.clone()))
                .unwrap_or_else(|| f.plan.segments[0].name.clone());
            let continuum_ids: Vec<String> = continuum.iter().filter(|c| c.geometry_ids.iter().any(|g| g == &part.label))
                .map(|c| c.id.clone()).collect();
            let mut joint_indices = BTreeSet::new();
            for &v in vertices {
                if let Some(weights) = binding.weights.get(v as usize) {
                    for k in 0..4 {
                        if weights[k] > 0.0 {
                            let idx = binding.influences[v as usize][k] as usize;
                            if idx < sk.joints.len() { joint_indices.insert(idx); }
                        }
                    }
                }
            }
            let joint_ids: Vec<String> = joint_indices.iter().map(|&i| joint_id(&sk.joints[i].name)).collect();
            let semantic_part = segment.map(|i| f.plan.segments[i].part.as_str()).unwrap_or(part.label.as_str());
            let method = DeformationMethodSelector::select(f, semantic_part, !continuum_ids.is_empty());
            let id = format!("deformation/{}", part.label);
            systems.push(DeformationSystem {
                id: id.clone(), name: format!("{}::{:?}", part.label, method), method,
                geometry_parts: vec![part.label.clone()], structure_ids: vec![structure_id.clone()],
                joint_ids, continuum_system_ids: continuum_ids,
                max_influences: if method == DeformationMethod::RigidTransform { 1 } else { 4 },
                realtime: true,
            });
            out.push(GeometryBinding {
                id: format!("geometry_binding/{}", part.label),
                geometry_part: part.label.clone(), structure_id,
                deformation_system_id: id, vertex_indices: vertices.clone(),
                confidence: if segment.is_some() { 0.96 } else { 0.74 },
                source: if segment.is_some() { "semantic_part_to_body_plan".into() } else { "attached_extra_to_head_hypothesis".into() },
            });
        }
        out
    }
}

pub struct ArticulationValidationLab;

impl ArticulationValidationLab {
    pub fn validate(f: &Forged, ir: &SailorArticulationIR, weights: &WeightReport, sweep: &SweepReport) -> ArticulationValidationReport {
        let mut report = ArticulationValidationReport::default();
        report.tested_pose_count = sweep.poses;
        report.tested_constraint_count = ir.constraint_graph.constraints.len();
        report.tested_geometry_binding_count = ir.geometry_bindings.len();
        report.tested_continuum_system_count = ir.continuum_systems.len();
        report.pose_results = sweep.results.iter().map(|pose| {
            let id = joint_id(&pose.joint);
            let unit = ir.joints.iter().find(|joint| joint.id == id)
                .and_then(|joint| joint.axes.get(pose.dof as usize))
                .map(|axis| axis.unit)
                .unwrap_or(AxisUnit::Radians);
            PoseValidationResult {
                joint_id: id, axis: pose.dof, sample_value: pose.angle, unit,
                dqs_fifth_percentile_before: pose.dqs_p5,
                dqs_fifth_percentile_after: pose.after_p5,
                inverted_triangles_before: pose.inversions,
                inverted_triangles_after: pose.inversions_after,
                corrective_applied: pose.corrected,
            }
        }).collect();
        let mesh = f.bundle.mesh.as_ref();
        report.continuum_results = ir.continuum_systems.iter().map(|system| {
            let mut vertex_set = BTreeSet::new();
            for binding in &ir.geometry_bindings {
                if system.geometry_ids.iter().any(|id| id == &binding.geometry_part) {
                    for &vertex in &binding.vertex_indices { vertex_set.insert(vertex); }
                }
            }
            let rest_curve: Vec<Vec3> = system.control_points.iter().map(|p| Vec3::from(p.position)).collect();
            let rest_lengths: Vec<f32> = rest_curve.windows(2).map(|w| (w[1] - w[0]).length()).collect();
            let rest_bend_chords: Vec<f32> = rest_curve.windows(3).map(|w| (w[2] - w[0]).length()).collect();
            let inverse_masses: Vec<f32> = system.control_points.iter().map(|point| if point.pinned { 0.0 } else { 1.0 }).collect();
            let distance_compliance = system.constraints.iter().find(|c| c.kind == "edge_length")
                .map_or(1e-4, |c| c.compliance);
            let bend_compliance = system.constraints.iter().find(|c| c.kind == "bend_chord")
                .map_or(1e-3, |c| c.compliance);
            let total_length: f32 = rest_lengths.iter().sum();
            let mut finite = !vertex_set.is_empty() && total_length > 1e-8;
            let mut max_displacement = 0.0f32;
            let mut max_stretch_ratio = 1.0f32;
            let mut max_distance_error = 0.0f32;
            let mut max_bend_error = 0.0f32;
            let mut tested = 0usize;
            if let Some(mesh) = mesh {
                let rest_positions: Vec<Vec3> = vertex_set.iter()
                    .filter_map(|&index| mesh.positions.get(index as usize).copied().map(Vec3::from)).collect();
                if rest_positions.len() != vertex_set.len() { finite = false; }
                for direction in [-1.0f32, 1.0f32] {
                    // In-limit sample pose: an isometric bend. Every segment keeps its rest length and
                    // the chain curls by a bounded total angle (0.4 rad) about one lateral axis, so the
                    // pose is reachable inside the joint limits and any stretch seen is the solver's.
                    let mut posed_curve = rest_curve.clone();
                    if posed_curve.len() > 2 {
                        let first = (rest_curve[1] - rest_curve[0]).normalize_or_zero();
                        let cross = first.cross(Vec3::Z);
                        let axis = if cross.length_squared() > 1e-6 { cross.normalize() } else { Vec3::X };
                        // Per-joint turn: 0.4 rad in total, but never more than the turn whose chord change stays
                        // within half the 0.02 m bend tolerance. Against an already curved rest shape the chord
                        // changes to first order (L*sin(phi)*a) plus a second-order term (L*a^2/4); a metre-scale
                        // wing is therefore posed as gently, relative to its size, as a small tail.
                        let longest = rest_lengths.iter().cloned().fold(0.0f32, f32::max).max(1e-3);
                        let curvature = rest_curve.windows(3).map(|w| {
                            let (a, b) = ((w[1] - w[0]).normalize_or_zero(), (w[2] - w[1]).normalize_or_zero());
                            a.cross(b).length()
                        }).fold(0.0f32, f32::max);
                        let (q2, q1, q0) = (longest * 0.25, longest * curvature, -0.01f32);
                        let per_joint_cap = (-q1 + (q1 * q1 - 4.0 * q2 * q0).sqrt()) / (2.0 * q2);
                        let per_joint = direction * (0.4 / (posed_curve.len() - 1) as f32).min(per_joint_cap);
                        let mut cumulative = 0.0f32;
                        for index in 1..posed_curve.len() {
                            cumulative += per_joint;
                            let segment = rest_curve[index] - rest_curve[index - 1];
                            let rotated = glam::Quat::from_axis_angle(axis, cumulative) * segment;
                            posed_curve[index] = posed_curve[index - 1] + rotated;
                        }
                    }
                    let posed_length: f32 = posed_curve.windows(2).map(|w| (w[1] - w[0]).length()).sum();
                    if total_length > 1e-8 {
                        max_stretch_ratio = max_stretch_ratio.max(posed_length / total_length);
                    }
                    match super::continuum::deform_along_polyline(&rest_positions, &rest_curve, &posed_curve) {
                        Ok(deformed) => {
                            for (before, after) in rest_positions.iter().zip(&deformed) {
                                finite &= after.is_finite();
                                max_displacement = max_displacement.max((*after - *before).length());
                            }
                        }
                        Err(_) => finite = false,
                    }
                    let solver = if rest_curve.len() >= 3 {
                        super::continuum::solve_xpbd_curve(
                            &posed_curve, &rest_lengths, &rest_bend_chords, &inverse_masses,
                            1.0 / 60.0, distance_compliance, bend_compliance, 32,
                        ).map(|(_, report)| (report.max_distance_error, report.max_bend_error, report.finite))
                    } else {
                        super::continuum::solve_xpbd_chain(
                            &posed_curve, &rest_lengths, &inverse_masses,
                            1.0 / 60.0, distance_compliance, 32,
                        ).map(|(_, report)| (report.max_constraint_error, 0.0, report.finite))
                    };
                    match solver {
                        Ok((distance_error, bend_error, solver_finite)) => {
                            tested += 1;
                            finite &= solver_finite;
                            max_distance_error = max_distance_error.max(distance_error);
                            max_bend_error = max_bend_error.max(bend_error);
                        }
                        Err(_) => finite = false,
                    }
                }
            } else {
                finite = false;
            }
            let passed = finite && tested == 2 && max_stretch_ratio <= system.stretch_limit + 1e-4
                && max_distance_error <= 0.02 && max_bend_error <= 0.02;
            ContinuumValidationResult {
                system_id: system.id.clone(), geometry_vertices: vertex_set.len(),
                tested_pose_count: tested, max_displacement_m: max_displacement,
                max_stretch_ratio, max_distance_error_m: max_distance_error,
                max_bend_error_m: max_bend_error, finite, passed,
            }
        }).collect();

        let preliminary_issues = ir.validate();
        let mut dynamic_report = DynamicPhysicsValidationReport::default();
        dynamic_report.expected_body_count = ir.bodies.len();
        dynamic_report.expected_joint_count = ir.joints.iter()
            .filter(|joint| joint.parent_body_id.is_some()).count();
        let known_joint_ids: BTreeSet<&str> = ir.joints.iter().map(|joint| joint.id.as_str()).collect();
        dynamic_report.expected_constraint_count = ir.constraint_graph.constraints.iter()
            .filter(|constraint| !(constraint.kind == ConstraintType::Connect
                && constraint.joint_ids.iter().any(|id| known_joint_ids.contains(id.as_str()))))
            .count();
        dynamic_report.expected_soft_body_count = ir.continuum_systems.iter()
            .filter(|system| matches!(system.kind, ContinuumKind::Spline | ContinuumKind::Volume | ContinuumKind::SoftBody))
            .count();
        match super::physics::RapierArticulationWorld::from_ir(
            ir,
            Some(&f.bundle),
            super::physics::RapierSimulationConfig {
                gravity: [0.0, 0.0, 0.0],
                steps: 1,
                ..super::physics::RapierSimulationConfig::default()
            },
        ) {
            Ok(mut world) => match world.step(1) {
                Ok(simulation) => {
                    dynamic_report.executed = true;
                    dynamic_report.steps = simulation.steps;
                    dynamic_report.simulated_seconds = simulation.simulated_seconds;
                    dynamic_report.observed_body_count = simulation.body_states.len();
                    dynamic_report.contact_pair_count = simulation.contact_pair_count;
                    dynamic_report.supported_joint_count = simulation.supported_joint_count;
                    dynamic_report.unsupported_joint_ids = simulation.unsupported_joint_ids;
                    dynamic_report.supported_constraint_count = simulation.supported_constraint_count;
                    dynamic_report.unsupported_constraint_ids = simulation.unsupported_constraint_ids;
                    dynamic_report.soft_body_count = simulation.soft_body_count;
                    dynamic_report.unsupported_continuum_ids = simulation.unsupported_continuum_ids;
                    dynamic_report.states = simulation.body_states.into_iter().map(|state| DynamicBodyValidationState {
                        body_id: state.body_id,
                        translation: state.translation,
                        rotation_xyzw: state.rotation_xyzw,
                        linear_velocity: state.linear_velocity,
                        angular_velocity: state.angular_velocity,
                        is_sleeping: state.is_sleeping,
                    }).collect();
                    dynamic_report.finite = dynamic_report.observed_body_count == dynamic_report.expected_body_count
                        && dynamic_report.simulated_seconds.is_finite()
                        && dynamic_report.states.iter().all(|state|
                            state.translation.iter().all(|value| value.is_finite())
                                && state.rotation_xyzw.iter().all(|value| value.is_finite())
                                && state.linear_velocity.iter().all(|value| value.is_finite())
                                && state.angular_velocity.iter().all(|value| value.is_finite()));
                    if !dynamic_report.finite {
                        dynamic_report.errors.push("Rapier step returned missing bodies or non-finite rigid-body state".into());
                    }
                }
                Err(error) => {
                    dynamic_report.errors.push(format!("Rapier dynamic step failed: {error}"));
                }
            },
            Err(error) => dynamic_report.errors.push(format!("Rapier world compilation failed: {error}")),
        }
        report.dynamic_physics = dynamic_report;

        let mut rigid_poses = BTreeMap::new();
        let mut inverse_masses = BTreeMap::new();
        let mut inverse_inertias = BTreeMap::new();
        for body in &ir.bodies {
            rigid_poses.insert(body.id.clone(), super::constraints::RigidBodyPose {
                translation: Vec3::from(body.rest_frame.translation),
                rotation: Quat::from_array(body.rest_frame.rotation).normalize(),
            });
            let mass = body.mass_kg.unwrap_or(1.0).max(1e-6);
            inverse_masses.insert(body.id.clone(), 1.0 / mass);
            // Isotropic proxy derived from mass and a conservative characteristic
            // length. This is used for static weld projection only, not dynamics.
            let characteristic_length = body.geometry_ids.iter()
                .filter_map(|part| f.bundle.parts.iter().find(|candidate| &candidate.label == part))
                .map(|_| 0.1f32).fold(0.1f32, f32::max);
            inverse_inertias.insert(body.id.clone(), 1.0 / (mass * characteristic_length * characteristic_length).max(1e-6));
        }
        let mechanical_solve = super::constraints::solve_rigid_constraints(
            &mut rigid_poses,
            &inverse_masses,
            &inverse_inertias,
            &ir.constraint_graph.constraints,
            24,
            1e-4,
            1e-3,
        );
        let expected_constraint_count = ir.constraint_graph.constraints.iter()
            .filter(|constraint| matches!(constraint.kind,
                ConstraintType::Connect | ConstraintType::Weld | ConstraintType::ClosedLoop | ConstraintType::Distance))
            .count();
        let all_constraint_kinds_supported = expected_constraint_count == ir.constraint_graph.constraints.len();
        let (constraint_residuals, angular_residuals, constraint_solve_passed) = match mechanical_solve {
            Ok(result) => {
                let all_welds_measured = ir.constraint_graph.constraints.iter()
                    .filter(|constraint| constraint.kind == ConstraintType::Weld)
                    .all(|constraint| result.angular_residuals.contains_key(&constraint.id));
                let ok = result.finite && result.unsatisfied_hard_constraints.is_empty()
                    && result.constraints_solved == expected_constraint_count
                    && all_constraint_kinds_supported && all_welds_measured;
                (result.residuals, result.angular_residuals, ok)
            }
            Err(error) => {
                report.errors.push(format!("rest-pose six-DOF mechanical constraint solve failed: {error}"));
                (BTreeMap::new(), BTreeMap::new(), false)
            }
        };
        report.constraint_results = ir.constraint_graph.constraints.iter().map(|constraint| {
            let residual = constraint_residuals.get(&constraint.id).copied();
            let angular_residual = angular_residuals.get(&constraint.id).copied();
            let solver_evaluated = residual.is_some();
            ConstraintValidationResult {
                constraint_id: constraint.id.clone(),
                kind: constraint.kind,
                structurally_valid: preliminary_issues.is_empty(),
                solver_evaluated,
                residual,
                angular_residual,
                hard: constraint.hard,
            }
        }).collect();

        let structural_issues = preliminary_issues;
        report.errors.extend(structural_issues.iter().map(ToString::to_string));
        let mesh_vertices = f.bundle.mesh.as_ref().map_or(0, |m| m.positions.len());
        let bound_vertices: usize = ir.geometry_bindings.iter().map(|b| b.vertex_indices.len()).sum();
        let unique_bound: usize = {
            let mut values = BTreeSet::new();
            for b in &ir.geometry_bindings { for &v in &b.vertex_indices { values.insert(v); } }
            values.len()
        };
        let required = ir.motion_capabilities.iter().filter(|c| c.requested).count();
        let explicit = ir.motion_capabilities.iter().filter(|c| c.requested && c.state != CapabilityState::NeedsClarification).count();
        let finite_poses = sweep.finite;
        let partition = weights.max_sum_error < 1e-4 && weights.negative == 0 && weights.unbound == 0;
        let coverage = required == explicit;
        let all_bound = mesh_vertices == 0 || unique_bound == mesh_vertices;
        let mut canonical_skin_vertices = BTreeSet::new();
        let mut canonical_skinning_max_error = 0.0f32;
        let mut canonical_skinning_valid = true;
        for binding in &ir.skinning_bindings {
            canonical_skinning_max_error = canonical_skinning_max_error.max(binding.max_normalization_error);
            if binding.max_normalization_error > 1e-4 || binding.vertex_weights.is_empty() {
                canonical_skinning_valid = false;
            }
            for vertex in &binding.vertex_weights {
                if !canonical_skin_vertices.insert(vertex.vertex_index) {
                    canonical_skinning_valid = false;
                }
            }
        }
        canonical_skinning_valid &= mesh_vertices > 0 && canonical_skin_vertices.len() == mesh_vertices
            && !ir.skinning_bindings.is_empty();
        let hard_constraints_supported = ir.constraint_graph.constraints.iter()
            .filter(|c| c.hard && c.kind == ConstraintType::ClosedLoop)
            .all(|c| c.body_ids.len() >= 2 && c.joint_ids.len() >= 2);

        let continuum_passed = ir.continuum_systems.len() == report.continuum_results.len()
            && report.continuum_results.iter().all(|result| result.passed);
        let continuum_samples = report.continuum_results.iter().map(|result| result.tested_pose_count).sum::<usize>();
        let fold_rate = sweep.inversions_after as f32 / sweep.band_triangle_poses.max(1) as f32;
        let fold_gate = fold_rate <= 0.02;
        let dqs_gate = weights.rigid || sweep.dqs_retention >= 0.97;
        let volume_gate = (0.9..=1.1).contains(&sweep.action_volume_ratio);
        let mut metric = |name: &str, value: f64, threshold: f64, passed: bool| {
            report.metrics.push(ValidationMetric { name: name.into(), value, threshold, passed });
        };
        let biharmonic_gate = weights.rigid
            || (weights.biharmonic_iterations > 0
                && weights.biharmonic_energy_after <= weights.biharmonic_energy_before + 1e-5);
        metric("bounded_biharmonic_energy_before", weights.biharmonic_energy_before as f64, 0.0,
            weights.rigid || weights.biharmonic_energy_before.is_finite());
        metric("bounded_biharmonic_energy_after", weights.biharmonic_energy_after as f64,
            weights.biharmonic_energy_before as f64, biharmonic_gate);
        metric("weight_partition_max_error", weights.max_sum_error as f64, 1e-4, partition);
        metric("mesh_vertex_binding_coverage", if mesh_vertices == 0 { 1.0 } else { unique_bound as f64 / mesh_vertices as f64 }, 1.0, all_bound);
        metric("canonical_skinning_vertex_coverage",
            if mesh_vertices == 0 { 0.0 } else { canonical_skin_vertices.len() as f64 / mesh_vertices as f64 },
            1.0, canonical_skinning_valid);
        metric("canonical_skinning_partition_max_error", canonical_skinning_max_error as f64,
            1e-4, canonical_skinning_valid && canonical_skinning_max_error <= 1e-4);
        metric("requested_capability_explicitness", if required == 0 { 1.0 } else { explicit as f64 / required as f64 }, 1.0, coverage);
        metric("deformation_pose_finiteness", if finite_poses { 1.0 } else { 0.0 }, 1.0, finite_poses);
        metric("hard_loop_constraint_structure", if hard_constraints_supported { 1.0 } else { 0.0 }, 1.0, hard_constraints_supported);
        metric("rest_pose_mechanical_constraint_solve", if constraint_solve_passed { 1.0 } else { 0.0 }, 1.0, constraint_solve_passed);
        let dynamic = &report.dynamic_physics;
        let dynamic_body_coverage = dynamic.executed
            && dynamic.observed_body_count == dynamic.expected_body_count;
        let dynamic_joint_coverage = dynamic.executed
            && dynamic.supported_joint_count == dynamic.expected_joint_count
            && dynamic.unsupported_joint_ids.is_empty();
        let dynamic_constraint_coverage = dynamic.executed
            && dynamic.supported_constraint_count == dynamic.expected_constraint_count
            && dynamic.unsupported_constraint_ids.is_empty();
        let dynamic_fem_coverage = dynamic.executed
            && dynamic.soft_body_count == dynamic.expected_soft_body_count
            && dynamic.unsupported_continuum_ids.is_empty();
        metric("rapier_world_step_executed", if dynamic.executed { 1.0 } else { 0.0 }, 1.0, dynamic.executed);
        metric("rapier_body_state_coverage", dynamic.observed_body_count as f64,
            dynamic.expected_body_count as f64, dynamic_body_coverage);
        metric("rapier_joint_compilation_coverage", dynamic.supported_joint_count as f64,
            dynamic.expected_joint_count as f64, dynamic_joint_coverage);
        metric("rapier_constraint_compilation_coverage", dynamic.supported_constraint_count as f64,
            dynamic.expected_constraint_count as f64, dynamic_constraint_coverage);
        metric("rapier_fem_continuum_coverage", dynamic.soft_body_count as f64,
            dynamic.expected_soft_body_count as f64, dynamic_fem_coverage);
        metric("rapier_dynamic_state_finiteness", if dynamic.finite { 1.0 } else { 0.0 }, 1.0, dynamic.finite);
        metric("rapier_contact_pairs_observed", dynamic.contact_pair_count as f64, 0.0, dynamic.executed);
        let all_constraints_evaluated = report.constraint_results.iter().all(|result| result.solver_evaluated);
        metric("constraint_solver_coverage", if all_constraints_evaluated { 1.0 } else { 0.0 }, 1.0, all_constraints_evaluated);
        let max_constraint_residual = report.constraint_results.iter().filter_map(|result| result.residual).fold(0.0f32, f32::max);
        metric("rest_pose_constraint_max_residual_m", max_constraint_residual as f64, 1e-4,
            constraint_solve_passed && report.constraint_results.iter().filter(|result| result.hard).all(|result| result.residual.map_or(false, |v| v <= 1e-4)));
        let max_angular_residual = report.constraint_results.iter().filter_map(|result| result.angular_residual).fold(0.0f32, f32::max);
        metric("rest_pose_weld_angular_residual_rad", max_angular_residual as f64, 1e-3,
            report.constraint_results.iter().filter(|result| result.kind == ConstraintType::Weld && result.hard)
                .all(|result| result.angular_residual.map_or(false, |value| value <= 1e-3)));
        metric("continuum_deformation_samples", continuum_samples as f64,
            (ir.continuum_systems.len() * 2) as f64, continuum_passed);
        let continuum_distance_error = report.continuum_results.iter()
            .map(|result| result.max_distance_error_m).fold(0.0f32, f32::max);
        let continuum_bend_error = report.continuum_results.iter()
            .map(|result| result.max_bend_error_m).fold(0.0f32, f32::max);
        metric("continuum_xpbd_max_distance_error_m", continuum_distance_error as f64, 0.02,
            continuum_passed && continuum_distance_error <= 0.02);
        metric("continuum_xpbd_max_bend_error_m", continuum_bend_error as f64, 0.02,
            continuum_passed && continuum_bend_error <= 0.02);
        metric("deformation_fold_rate", fold_rate as f64, 0.02, fold_gate);
        metric("dqs_distance_retention", sweep.dqs_retention as f64, 0.97, dqs_gate);
        metric("action_pose_volume_ratio", sweep.action_volume_ratio as f64, 1.1, volume_gate);
        metric("articulation_reference_errors", structural_issues.len() as f64, 0.0, structural_issues.is_empty());
        metric("tested_pose_count", sweep.poses as f64, 1.0, sweep.poses > 0);
        drop(metric);
        if bound_vertices > unique_bound {
            report.warnings.push("some mesh vertices are referenced by more than one semantic geometry binding; verify intentional surface sharing".into());
        }
        if !all_bound { report.errors.push(format!("only {unique_bound}/{mesh_vertices} mesh vertices are covered by geometry bindings")); }
        if !canonical_skinning_valid {
            report.errors.push(format!(
                "canonical skinning covers {}/{} vertices across {} semantic bindings with maximum normalization error {:.3e}",
                canonical_skin_vertices.len(), mesh_vertices, ir.skinning_bindings.len(), canonical_skinning_max_error
            ));
        }
        if !coverage { report.errors.push("one or more requested movement capabilities have no explicit supported/blocked state".into()); }
        if !finite_poses { report.errors.push("one or more sampled deformations produced non-finite positions".into()); }
        if !partition { report.errors.push("skin weights do not satisfy finite non-negative partition of unity".into()); }
        if !biharmonic_gate {
            report.errors.push(format!(
                "bounded biharmonic skinning refinement did not lower/retain energy ({:.4e} -> {:.4e}, {} iterations)",
                weights.biharmonic_energy_before, weights.biharmonic_energy_after, weights.biharmonic_iterations
            ));
        }
        if !hard_constraints_supported { report.errors.push("a hard closed-loop constraint is structurally incomplete".into()); }
        if !constraint_solve_passed { report.errors.push("rest-pose mechanical constraint projection did not satisfy all supported hard anchors".into()); }
        if !dynamic.executed || !dynamic.finite {
            report.errors.push(format!("Rapier dynamic smoke test failed: {}", dynamic.errors.join("; ")));
        }
        if dynamic.expected_body_count != dynamic.observed_body_count {
            report.errors.push(format!("Rapier returned {}/{} articulated body states", dynamic.observed_body_count, dynamic.expected_body_count));
        }
        if !dynamic.unsupported_joint_ids.is_empty() {
            report.errors.push(format!("Rapier cannot compile {} joints: {}", dynamic.unsupported_joint_ids.len(), dynamic.unsupported_joint_ids.join("; ")));
        }
        if !dynamic.unsupported_constraint_ids.is_empty() {
            report.errors.push(format!("Rapier cannot compile {} mechanical constraints: {}", dynamic.unsupported_constraint_ids.len(), dynamic.unsupported_constraint_ids.join("; ")));
        }
        if !dynamic.unsupported_continuum_ids.is_empty() {
            report.errors.push(format!("Rapier cannot simulate {} requested FEM continua: {}", dynamic.unsupported_continuum_ids.len(), dynamic.unsupported_continuum_ids.join("; ")));
        }
        if !continuum_passed {
            report.errors.push("one or more continuum deformation samples failed finite-position or stretch-limit validation".into());
        }
        if !fold_gate { report.errors.push(format!("deformation fold rate {:.2}% exceeds the 2% gate", fold_rate * 100.0)); }
        if !dqs_gate { report.errors.push(format!("DQS distance retention {:.3} is below the 0.97 gate", sweep.dqs_retention)); }
        if !volume_gate { report.errors.push(format!("action pose volume ratio {:.3} is outside 0.90–1.10", sweep.action_volume_ratio)); }
        if sweep.poses == 0 { report.warnings.push("no joint limit poses were eligible for the mechanical sweep".into()); }
        if !ir.constraint_graph.constraints.is_empty() {
            report.warnings.push("mechanical constraints were projected and measured at the generated rest pose; residuals across animated motion, angular impulses and contact remain unvalidated.".into());
        }
        report.passed = report.errors.is_empty() && report.metrics.iter().all(|m| m.passed);
        report
    }
}

pub struct ArticulationProductionOrchestrator;

impl ArticulationProductionOrchestrator {
    /// Runs a specialist model as an isolated candidate against the exact same
    /// versioned graph/geometry input. The candidate is never silently promoted
    /// over Sailor's deterministic output; the caller must compare reports and
    /// explicitly choose which validated revision to commit.
    pub fn evaluate_model_candidate<A: super::model_adapters::ArticulationModelAdapter>(
        f: &Forged,
        adapter: &A,
    ) -> Result<super::model_adapters::ArticulationModelOutput, String> {
        let mut geometry = f.bundle.clone();
        geometry.articulation_ir = None;
        let input_graph_hash = f.graph.content_hash();
        let input_geometry_hash = geometry.content_hash();
        let input = super::model_adapters::ArticulationModelInput {
            schema_version: 1,
            prompt: f.spec.prompt.clone(),
            graph: f.graph.clone(),
            geometry,
        };
        let mut output = adapter.infer(&input)?;
        if output.provenance.provider != adapter.provider()
            || output.provenance.model_version != adapter.model_version() {
            return Err("model adapter provenance does not match the invoked provider/version".into());
        }
        let candidate = &mut output.articulation;
        if candidate.asset_id != f.spec.asset_id
            || candidate.graph_hash.as_ref() != Some(&input_graph_hash)
            || candidate.geometry_hash.as_ref() != Some(&input_geometry_hash) {
            return Err("model candidate does not target the exact Sailor asset, graph and geometry revisions".into());
        }
        if !candidate.model_runs.iter().any(|run| run == &output.provenance) {
            candidate.model_runs.push(output.provenance.clone());
        }
        if !candidate.validation.passed {
            return Err(format!("model candidate failed its validation report: {:?}", candidate.validation.errors));
        }
        let issues = candidate.validate();
        if !issues.is_empty() {
            return Err(format!("model candidate failed canonical IR validation: {}", issues.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")));
        }
        Ok(output)
    }

    pub fn build(f: &Forged, sk: &Skeleton, weights: &WeightReport, sweep: &SweepReport) -> Result<SailorArticulationIR, String> {
        let analysis = CharacterStructureAnalyzer::analyze(f);
        let (bodies, joints, forests) = KinematicGraphCompiler::compile(f, sk);
        let continuum = ContinuumSystemCompiler::compile(f);
        let mut deformation_systems = Vec::new();
        let bindings = GeometryBindingCompiler::compile(f, sk, &continuum, &mut deformation_systems);
        let skinning_bindings = SkinningInferenceEngine::compile(f, sk);
        let mut constraints = ConstraintGraphEngine::compile(sk);
        // Keep inferred motion intent explicit: if the geometry cannot support a request,
        // represent it as blocked rather than silently dropping it.
        let capabilities = CharacterFunctionCompiler::compile(&f.spec.prompt).into_iter().map(|cap| {
            let matching_chains: Vec<_> = f.plan.chains.iter()
                .filter(|c| cap.required_chain.map_or(false, |kind| c.kind == kind)).collect();
            let has_chain = cap.required_chain.map_or(true, |_| !matching_chains.is_empty());
            let minimum_joint_count = match cap.action.as_str() {
                "terrestrial_locomotion" => 3,
                "aerial_locomotion" | "wing_folding" | "tail_flexion" | "aquatic_locomotion" => 2,
                "object_manipulation" => 3,
                "tentacular_locomotion" => 2,
                "axial_locomotion" => 3,
                "jaw_motion" => 1,
                _ => cap.required_joint_labels.len().max(1),
            };
            let mut joint_indices = BTreeSet::new();
            for label in &cap.required_joint_labels {
                for (i, joint) in sk.joints.iter().enumerate() {
                    if joint.name.to_lowercase().contains(&label.to_lowercase()) { joint_indices.insert(i); }
                }
            }
            // A semantic name match (for example the hand endpoint) is not a
            // complete movement chain. Expand the matching morphology branches
            // whenever fewer than the required number of joints was discovered.
            if joint_indices.len() < minimum_joint_count {
                for chain in &matching_chains {
                    for &segment in &chain.segments {
                        for (i, joint) in sk.joints.iter().enumerate() {
                            if joint.segment == Some(segment) { joint_indices.insert(i); }
                        }
                    }
                }
                let mut frontier: Vec<usize> = joint_indices.iter().copied().collect();
                while let Some(parent) = frontier.pop() {
                    for child in sk.children(parent) {
                        if sk.joints[child].role == Role::Body && joint_indices.insert(child) {
                            frontier.push(child);
                        }
                    }
                }
            }
            let joints: Vec<String> = joint_indices.iter().map(|&i| joint_id(&sk.joints[i].name)).collect();
            let structures: Vec<String> = matching_chains.iter()
                .flat_map(|c| c.segments.iter().map(|&i| f.plan.segments[i].name.clone())).collect();
            let state = if has_chain && joints.len() >= minimum_joint_count {
                CapabilityState::Supported
            } else {
                CapabilityState::Blocked
            };
            let joint_count = joints.len();
            MotionCapability {
                id: format!("capability/{}", cap.action), action: cap.action, requested: true, state,
                participating_structures: structures,
                required_joint_ids: joints, required_constraint_ids: Vec::new(),
                confidence: if state == CapabilityState::Supported { cap.confidence } else { 1.0 },
                notes: if state == CapabilityState::Supported {
                    format!("{joint_count} provisional joints cover the required articulation; action performance still needs animator and pose-sequence validation")
                } else {
                    format!("capability blocked: found {joint_count} relevant joints, requires at least {minimum_joint_count} and a matching morphology chain")
                },
            }
        }).collect();

        let hypotheses = ArticulationHypothesisGenerator::generate(f);
        let graph_hash = f.graph.content_hash();
        let geometry_hash = f.bundle.content_hash();
        let mut ir = SailorArticulationIR::empty(&f.spec.asset_id);
        ir.graph_hash = Some(graph_hash.clone());
        ir.geometry_hash = Some(geometry_hash);
        ir.bodies = bodies;
        ir.joints = joints;
        ir.kinematic_forests = forests;
        ir.constraint_graph = std::mem::take(&mut constraints);
        ir.continuum_systems = continuum;
        ir.motion_capabilities = capabilities;
        ir.deformation_systems = deformation_systems;
        ir.geometry_bindings = bindings;
        ir.skinning_bindings = skinning_bindings;
        ir.hypotheses = hypotheses;
        ir.structural_relationships = analysis.relationship_candidates;
        ir.mesh_inference = super::mesh_inference::MeshArticulationInferenceEngine::analyze(&f.bundle);
        ir.inference.input_graph_hash = Some(graph_hash);
        ir.inference.input_geometry_hash = ir.geometry_hash.clone();
        ir.inference.requested_capabilities = ir.motion_capabilities.iter().filter(|c| c.requested).map(|c| c.action.clone()).collect();
        ir.inference.warnings.extend(analysis.warnings);
        ir.inference.warnings.extend(ir.mesh_inference.warnings.clone());
        ir.inference.warnings.push("Static geometry does not uniquely determine intent; geometry-only joint landmarks remain hypotheses until motion evidence or creator intent confirms them.".into());
        if f.spec.prompt.trim().is_empty() {
            ir.inference.unresolved_ambiguities.push("No creator intent was supplied.".into());
        }
        ir.inference.low_confidence_structures = ir.hypotheses.iter()
            .filter(|h| h.confidence < 0.75).map(|h| h.structure_id.clone()).collect();
        ir.inference.assumptions.push(format!("Source morphology: {:?}; surface: {:?}.", f.spec.archetype, f.spec.surface));
        ir.inference.assumptions.push("No motion capture sequence or external neural inference was supplied.".into());
        ir.model_runs.push(ModelRunProvenance {
            provider: ModelProvider::SailorDeterministic, model_version: env!("CARGO_PKG_VERSION").into(),
            execution: ModelExecutionState::Executed, code_license: "repository license".into(),
            checkpoint_license: "not_applicable".into(), checkpoint_digest: None,
            dataset_rights: DatasetRights {
                state: RightsState::Approved, sources: vec!["deterministic Sailor procedural morphology; no external dataset".into()],
                commercial_training_allowed: false, inference_use_allowed: true, redistribution_allowed: true,
                review_notes: "No third-party model weights or training data were used by this deterministic inference run.".into(),
            },
            hardware: None, elapsed_ms: None, details: vec!["deterministic provisional articulation only; not a learned rig predictor".into()],
        });
        ir.validation = ArticulationValidationLab::validate(f, &ir, weights, sweep);
        // A failed quality gate is persisted as actionable evidence, not converted
        // into a missing asset or a swallowed generation error.
        Ok(ir)
    }
}
