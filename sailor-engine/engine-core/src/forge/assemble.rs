//! Forge pipeline: spec → plan → route → bundle → normalization → graph + rig,
//! all written into the Phase 1 canonical contracts and cross-validated.
use super::normalize::{self, NormalizationReport};
use super::plan::{self, BodyPlan, ChainKind};
use super::routes::{self, DirectGenerative, GeometryRoute, HardSurfaceAssembler, OrganicComposer, Quality, RouteOutput, Silhouette, TurnaroundReconstructor};
use super::spec::{self, Archetype, CharacterSpec, RouteId};
use crate::canon::coords::Transform;
use crate::canon::geometry_bundle::*;
use crate::canon::ids::NodeId;
use crate::canon::graph::*;
use crate::canon::rig_program::*;
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
pub struct Forged {
    pub spec: CharacterSpec,
    pub plan: BodyPlan,
    pub route: RouteId,
    pub graph: SailorCharacterGraph,
    pub bundle: SailorCharacterGeometryBundle,
    pub rig: SailorRigProgram,
    pub normalization: NormalizationReport,
    pub route_log: Vec<String>,
}

pub fn forge(prompt: &str, q: Quality) -> Result<Forged, String> { forge_spec(spec::compile(prompt), q, vec![]) }

pub fn forge_spec(spec: CharacterSpec, q: Quality, views: Vec<Silhouette>) -> Result<Forged, String> {
    let mut plan = plan::plan(&spec);
    let a = DirectGenerative { endpoint: std::env::var("SAILOR_TEXT_TO_3D_URL").ok() };
    let b = TurnaroundReconstructor { views };
    let (c, d) = (OrganicComposer, HardSurfaceAssembler);
    let mut spec = spec;
    if b.views.len() >= 2 { spec.routes.retain(|r| *r != RouteId::B); spec.routes.insert(0, RouteId::B); }
    let all: [&dyn GeometryRoute; 4] = [&a, &b, &c, &d];
    let (pick, mut log) = routes::route(&spec, &all);
    let r = all[pick.ok_or_else(|| format!("no generation route is available: {}", log.join("; ")))?];
    let out = r.generate(&spec, &plan, q)?;
    log.extend(out.notes.iter().cloned());

    let mut g = SailorCharacterGraph::new(&spec.asset_id, &spec.prompt, Provenance { generator: "sailor.forge".into(), route: format!("{:?}", out.route), seed: spec.seed, notes: vec![] });
    let mut bundle = to_bundle(&g, &spec, &plan, &out);
    // Integrate the anatomy-aware face-loop generator as a separately addressable,
    // head-local cage. It is attached to the canonical head joint rather than pretending
    // its local coordinates already coincide with the body-route mesh.
    if matches!(spec.archetype, Archetype::StylizedHumanoid | Archetype::RealisticHuman) {
        if let Some(head_index) = plan.head {
            let params = crate::character::CharacterParams::from_seed(spec.seed as u32);
            let head = crate::character::Head::new(params);
            let loop_spec = crate::character::loop_spec_resolution(&head, 0, 24, 36);
            let local_origin = loop_spec.centre;
            let built = crate::face_loops::build(&|q| head.sdf(q), &loop_spec)
                .map_err(|e| format!("anatomical face topology failed: {e}"))?;
            bundle.face_topology = Some(FaceTopology {
                anchor_joint: plan.segments[head_index].name.clone(),
                local_origin: local_origin.to_array(),
                positions: built.cage.positions.iter().map(|p| p.to_array()).collect(),
                faces: built.cage.faces,
                feature_loops: built.loops,
                support_paths: built.support_paths,
            });
            let guides = crate::character::groom_guides(&params);
            bundle.groom_system = Some(GroomSystem {
                anchor_joint: plan.segments[head_index].name.clone(),
                local_origin: local_origin.to_array(),
                hair_style: format!("{:?}", params.hair),
                hair_tone: params.hair_tone,
                settings: crate::character_groom::GroomSettings::selected(),
                guides: guides.iter().map(|guide| guide.iter().map(|p| p.to_array()).collect()).collect(),
            });
            log.push("anatomical face-loop cage and head-local groom guides attached as canonical subassets".into());
        }
    }
    let target = if spec.archetype == Archetype::Serpentine || plan.count(ChainKind::Leg) == 0 { None } else { Some(spec.height_m) };
    let norm = normalize::run(&mut bundle, target);
    if let Some(rec) = &norm.record { plan.transform(rec.offset, rec.uniform_scale); }
    build_graph(&mut g, &plan, &bundle);
    g.provenance.notes = spec.notes.iter().chain(log.iter()).cloned().collect();
    let rig = build_rig(&g, &plan);
    let h = g.content_hash();
    bundle.graph_hash = Some(h.clone());
    let mut rig = rig; rig.graph_hash = Some(h);
    let mut f = Forged { route: out.route, spec, plan, graph: g, bundle, rig, normalization: norm, route_log: log };
    add_sockets(&mut f);
    Ok(f)
}

fn sfx_tags(s: &plan::Segment) -> BTreeSet<String> {
    let mut t = BTreeSet::new(); t.insert(s.part.clone()); t.insert(format!("{:?}", s.side).to_lowercase()); t
}

fn to_bundle(g: &SailorCharacterGraph, spec: &CharacterSpec, plan: &BodyPlan, out: &RouteOutput) -> SailorCharacterGeometryBundle {
    let mut b = SailorCharacterGeometryBundle::new(&spec.asset_id);
    b.parts = plan.segments.iter().map(|s| SemanticPart { label: s.name.clone(), morph_node: Some(g.id(Domain::Morphology, &s.name).0), tags: sfx_tags(s) }).collect();
    let base = b.parts.len() as u32;
    for e in &out.extras { b.parts.push(SemanticPart { label: e.part.clone(), morph_node: plan.head.map(|h| g.id(Domain::Morphology, &plan.segments[h].name).0), tags: e.tags.iter().cloned().collect() }); }
    let m = &out.mesh;
    let ymax = m.positions.iter().map(|p| p[1]).fold(1e-6f32, f32::max);
    let uvs = m.positions.iter().map(|p| [(p[0].atan2(p[2]) / std::f32::consts::TAU + 0.5), (p[1] / ymax).clamp(0.0, 1.0)]).collect();
    b.mesh = Some(ProductionMesh { positions: m.positions.clone(), normals: out.normals.clone(), uvs, indices: m.indices.clone(), triangle_parts: out.triangle_segments.clone(), triangle_materials: out.triangle_materials.clone(), materials: out.materials.clone() });
    b.cage = Some(SubdivisionCage { positions: out.cage.positions.clone(), faces: out.cage.indices.chunks(3).map(|t| t.to_vec()).collect(), creases: vec![], face_parts: out.cage_segments.clone(), levels: 2 });
    let gr = &out.grid;
    b.implicit = Some(ImplicitField { origin: gr.origin.into(), voxel_size: gr.h, dims: gr.dims, values: gr.values.clone() });
    b.voxels = Some(VoxelGrid { origin: gr.origin.into(), voxel_size: gr.h, dims: gr.dims, occupied: gr.occupied() });
    b.point_clouds.push(PointCloud { name: "joint_landmarks".into(), positions: plan.segments.iter().map(|s| s.a).collect(), normals: vec![], labels: (0..plan.segments.len() as u32).collect() });
    for (k, e) in out.extras.iter().enumerate() {
        b.point_clouds.push(PointCloud { name: e.part.clone(), positions: e.positions.clone(), normals: e.normals.clone(), labels: vec![base + k as u32; e.positions.len()] });
    }
    b
}

fn ball(lim: f32) -> Vec<Dof> { [Vec3::X, Vec3::Y, Vec3::Z].iter().map(|a| Dof { axis: (*a).into(), min: -lim, max: lim, rest: 0.0 }).collect() }
fn hinge(min: f32, max: f32) -> Vec<Dof> { vec![Dof { axis: [1.0, 0.0, 0.0], min, max, rest: 0.0 }] }

/// Approximate adult shoulder-complex envelope in Sailor's +Y-up, -Z-forward frame.
/// X: extension (-60°) to forward elevation (+170°); Y: axial rotation (±90°);
/// Z: adduction (-40°) to abduction (+170°). The lateral axis is mirrored per side.
fn shoulder_dofs(side: Side) -> Vec<Dof> {
    let abduction_axis = if side == Side::Right { -Vec3::Z } else { Vec3::Z };
    vec![
        Dof { axis: Vec3::X.into(), min: -1.0472, max: 2.9671, rest: 0.0 },
        Dof { axis: Vec3::Y.into(), min: -1.5708, max: 1.5708, rest: 0.0 },
        Dof { axis: abduction_axis.into(), min: -0.6981, max: 2.9671, rest: 0.0 },
    ]
}

fn dofs(s: &plan::Segment) -> Vec<Dof> {
    match s.joint {
        JointKind::Free => { let mut v = ball(1e3); v.extend(ball(1e3)); v }
        JointKind::Ball if s.part == "arm" && s.name.contains("_0.") => shoulder_dofs(s.side),
        JointKind::Ball => ball(match s.part.as_str() { "arm" => 2.6, "leg" => 1.6, "neck" => 1.0, "head" => 0.9, "wing" => 1.5, "hand" => 1.2, _ => 0.6 }),
        JointKind::Hinge => match s.part.as_str() { "leg" => hinge(-0.05, 2.5), "arm" => hinge(0.0, 2.6), "wing" => hinge(-2.2, 0.4), _ => hinge(-0.8, 0.8) },
        JointKind::Universal => vec![Dof { axis: [1.0, 0.0, 0.0], min: -1.0, max: 1.0, rest: 0.0 }, Dof { axis: [0.0, 0.0, 1.0], min: -1.0, max: 1.0, rest: 0.0 }],
        JointKind::Slider => hinge(-0.2, 0.2),
        JointKind::Fixed | JointKind::Spline => vec![],
    }
}

fn kref(g: &SailorCharacterGraph, name: &str) -> NodeRef { NodeRef { domain: Domain::Kinematic, id: g.id(Domain::Kinematic, name) } }

fn build_graph(g: &mut SailorCharacterGraph, plan: &BodyPlan, bundle: &SailorCharacterGeometryBundle) {
    let segs = &plan.segments;
    g.morphology = segs.iter().enumerate().map(|(i, s)| {
        let mut prop = BTreeMap::new();
        prop.insert("length_m".to_string(), (Vec3::from(s.b) - Vec3::from(s.a)).length());
        prop.insert("radius_m".to_string(), s.r0.max(s.r1));
        MorphNode { id: g.id(Domain::Morphology, &s.name), name: s.name.clone(), parent: s.parent.map(|p| g.id(Domain::Morphology, &segs[p].name)), part: s.part.clone(), side: s.side,
            mirror: plan.mirror_of(i).map(|m| g.id(Domain::Morphology, &segs[m].name)), tags: sfx_tags(s), proportions: prop }
    }).collect();
    g.kinematic = segs.iter().map(|s| {
        let a = Vec3::from(s.a);
        let local = match s.parent { Some(p) => a - Vec3::from(segs[p].a), None => a };
        Joint { id: g.id(Domain::Kinematic, &s.name), name: s.name.clone(), parent: s.parent.map(|p| g.id(Domain::Kinematic, &segs[p].name)), kind: s.joint, rest: Transform::at(local.into()), dofs: dofs(s),
            drives: vec![NodeRef { domain: Domain::Morphology, id: g.id(Domain::Morphology, &s.name) }] }
    }).collect();
    let mut def = vec![];
    for s in segs {
        let mut inf = vec![kref(g, &s.name)];
        if let Some(p) = s.parent { inf.push(kref(g, &segs[p].name)); }
        def.push(DeformNode { id: g.id(Domain::Deformation, &format!("skin/{}", s.name)), name: format!("skin.{}", s.name), kind: DeformKind::Skin { geometry_part: s.name.clone(), influences: inf, dual_quaternion: true, max_influences: 4 } });
    }
    if bundle.part_index("hair_root").is_some() { if let Some(h) = plan.head {
        def.push(DeformNode { id: g.id(Domain::Deformation, "dynamics/hair"), name: "hair_dynamics".into(), kind: DeformKind::Dynamics { geometry_part: "hair_root".into(), solver: "groom_spring".into(), anchors: vec![kref(g, &segs[h].name)] } });
    } }
    g.deformation = def;

    // Build the appearance domain from actual triangle-to-part/material assignments.
    if let Some(mesh) = &bundle.mesh {
        let assignments: BTreeSet<(u32, u32)> = mesh.triangle_parts.iter()
            .copied().zip(mesh.triangle_materials.iter().copied()).collect();
        g.appearance = assignments.into_iter().filter_map(|(part, material)| {
            let geometry_part = bundle.parts.get(part as usize)?.label.clone();
            let material_name = mesh.materials.get(material as usize)?.clone();
            let name = format!("{geometry_part}.{material_name}");
            Some(SurfaceNode {
                id: NodeId::derive(&g.asset_id, &format!("Appearance/{geometry_part}/{material_name}")),
                name,
                geometry_part,
                material: material_name,
                shader: "sailor_pbr_v1".into(),
                parameters: BTreeMap::new(),
            })
        }).collect();
    }

    // Promote real secondary-dynamics bindings into their own typed authoring domain.
    g.simulation = g.deformation.iter().enumerate().filter_map(|(i, node)| {
        if let DeformKind::Dynamics { geometry_part, solver, anchors } = &node.kind {
            Some(SimulationNode {
                id: NodeId::derive(&g.asset_id, &format!("Simulation/{geometry_part}/{i}")),
                name: format!("{}::{solver}", node.name),
                geometry_part: geometry_part.clone(),
                solver: solver.clone(),
                anchors: anchors.clone(),
                parameters: BTreeMap::new(),
            })
        } else { None }
    }).collect();

    let blocks = blocks_for(plan);
    g.control = blocks.iter().map(|(b, target)| ControlNode { id: g.id(Domain::Control, &b.name), name: b.name.clone(), rig_block: b.name.clone(), targets: vec![kref(g, target)] }).collect();
    let root_ctl = NodeRef { domain: Domain::Control, id: g.id(Domain::Control, "root") };
    let mut clip = |name: &str, dur: f32, looping: bool, phases: &[(&str, f32, f32)], tags: &[&str]| MotionNode { id: g.id(Domain::Motion, name), name: name.into(), duration_s: dur, looping,
        phases: phases.iter().map(|(n, a, b)| MotionPhase { name: (*n).into(), start_s: *a, end_s: *b }).collect(), drives: vec![root_ctl.clone()], tags: tags.iter().map(|t| t.to_string()).collect() };
    let mut motion = vec![clip("idle", 2.0, true, &[("inhale", 0.0, 1.0), ("exhale", 1.0, 2.0)], &["intent"])];
    if plan.count(ChainKind::Leg) > 0 { motion.push(clip("walk", 1.0, true, &[("contact", 0.0, 0.25), ("passing", 0.25, 0.5), ("contact_opposite", 0.5, 0.75), ("passing_opposite", 0.75, 1.0)], &["intent", "locomotion"])); }
    if plan.count(ChainKind::Wing) > 0 { motion.push(clip("takeoff", 2.0, false, &[("anticipation", 0.0, 0.4), ("takeoff", 0.4, 1.0), ("flight", 1.0, 2.0)], &["intent", "flight"])); }
    if plan.count(ChainKind::Leg) == 0 && plan.count(ChainKind::Wing) == 0 { motion.push(clip("slither", 1.5, true, &[("wave", 0.0, 1.5)], &["intent", "locomotion"])); }
    g.motion = motion;
}

/// Rig blocks, each with the joint its animator control targets first.
fn blocks_for(plan: &BodyPlan) -> Vec<(Block, String)> {
    let n = |i: &usize| plan.segments[*i].name.clone();
    let ch = |name: &str, range: ChannelRange| Channel { name: name.into(), range, default: 0.0 };
    let mut out = vec![(Block { name: "root".into(), kind: BlockKind::Root { joint: plan.segments[0].name.clone() }, channels: vec![] }, plan.segments[0].name.clone())];
    for c in &plan.chains {
        let mut js: Vec<String> = c.segments.iter().map(n).collect();
        if js.first() == Some(&plan.segments[0].name) { js.remove(0); }
        // Limb chains include their end effector (hand/foot) segment.
        if matches!(c.kind, ChainKind::Leg | ChainKind::Arm) {
            let last = *c.segments.last().unwrap();
            if let Some(e) = plan.segments.iter().position(|s| s.parent == Some(last) && matches!(s.part.as_str(), "hand" | "foot")) { js.push(n(&e)); }
        }
        if js.is_empty() { continue; }
        let name = c.name.replace('.', "_");
        let target = js[0].clone();
        let (kind, channels) = match c.kind {
            ChainKind::Leg | ChainKind::Arm if js.len() >= 3 => (BlockKind::LimbIkFk { chain: js, pole: format!("{name}.pole") }, vec![ch("ikfk", ChannelRange::Unit)]),
            ChainKind::Wing if js.len() >= 2 => (BlockKind::WingFold { chain: js }, vec![ch("fold", ChannelRange::Unit)]),
            ChainKind::Tail if js.len() >= 2 => (BlockKind::TailWave { chain: js }, vec![ch("wave", ChannelRange::Signed)]),
            ChainKind::Spine if js.len() >= 2 => (BlockKind::SplineSpine { chain: js }, vec![ch("bend", ChannelRange::Signed)]),
            _ => (BlockKind::Mechanical { joints: js }, vec![]),
        };
        out.push((Block { name, kind, channels }, target));
    }
    if let Some(h) = plan.head {
        let mut joints = vec![plan.segments[h].name.clone()];
        if let Some(p) = plan.segments[h].parent { joints.insert(0, plan.segments[p].name.clone()); }
        out.push((Block { name: "look".into(), kind: BlockKind::LookAt { joints }, channels: vec![ch("yaw", ChannelRange::Signed), ch("pitch", ChannelRange::Signed)] }, plan.segments[h].name.clone()));
    }
    out
}

fn build_rig(g: &SailorCharacterGraph, plan: &BodyPlan) -> SailorRigProgram {
    let mut rig = SailorRigProgram::new(&g.asset_id, plan.segments.iter().map(|s| s.name.clone()).collect());
    let blocks = blocks_for(plan);
    // Which solver writes each joint, so children depend on their parent's solver.
    let mut writer: BTreeMap<String, String> = BTreeMap::new();
    for (b, _) in &blocks {
        let (kind, outputs): (SolverKind, Vec<String>) = match &b.kind {
            BlockKind::Root { joint } => (SolverKind::Fk, vec![joint.clone()]),
            BlockKind::LimbIkFk { chain, .. } => (SolverKind::TwoBoneIk, chain.clone()),
            BlockKind::SplineSpine { chain } => (SolverKind::SplineIk, chain.clone()),
            BlockKind::TailWave { chain } => (SolverKind::Spring, chain.clone()),
            BlockKind::WingFold { chain } => (SolverKind::Fk, chain.clone()),
            BlockKind::LookAt { joints } => (SolverKind::LookAt, vec![joints.last().unwrap().clone()]),
            BlockKind::Mechanical { joints } => (SolverKind::Fk, joints.clone()),
            _ => continue,
        };
        let sname = format!("{}_solve", b.name);
        let mut inputs: Vec<String> = b.channels.iter().map(|c| format!("{}.{}", b.name, c.name)).collect();
        let first = b.kind.joints().first().map(|s| s.to_string());
        if let Some(f) = first {
            if let Some(p) = plan.segments.iter().find(|s| s.name == f).and_then(|s| s.parent) {
                let pn = &plan.segments[p].name;
                if let Some(w) = writer.get(pn) { if *w != sname { inputs.push(format!("solver:{w}")); } }
            }
        }
        if matches!(b.kind, BlockKind::LookAt { .. }) { if let Some(w) = b.kind.joints().first().and_then(|j| writer.get(*j)) { inputs.push(format!("solver:{w}")); } }
        for o in &outputs { writer.insert(o.clone(), sname.clone()); }
        rig.solvers.push(Solver { name: sname, kind, block: b.name.clone(), inputs, outputs, params: BTreeMap::new() });
    }
    rig.blocks = blocks.into_iter().map(|(b, _)| b).collect();
    rig
}

pub fn add_sockets(f: &mut Forged) {
    let segs = &f.plan.segments;
    let mut s = vec![];
    let hard = f.spec.surface == spec::Surface::HardSurface;
    for (i, seg) in segs.iter().enumerate() {
        let joint = Some(f.graph.id(Domain::Kinematic, &seg.name).0);
        let (name, kind) = match seg.part.as_str() {
            "hand" => (format!("grip.{}", seg.name), if hard { SocketKind::Weapon } else { SocketKind::Prop }),
            "head" => ("head_top".to_string(), SocketKind::Accessory),
            _ if i == 0 => ("back".to_string(), SocketKind::Mount),
            _ => continue,
        };
        s.push(Socket { name, kind, part: i as u32, joint, local: Transform::at((Vec3::from(seg.b) - Vec3::from(seg.a)).into()) });
    }
    f.bundle.sockets = s;
}


#[cfg(test)]
mod anatomical_limit_tests {
    use super::*;

    #[test]
    fn humanoid_shoulders_have_mirrored_asymmetric_anatomical_ranges() {
        let spec = spec::compile("human character");
        let body = plan::plan(&spec);
        let left = body.segments.iter().find(|s| s.name == "arm_0.l").expect("left shoulder segment");
        let right = body.segments.iter().find(|s| s.name == "arm_0.r").expect("right shoulder segment");
        let left_dofs = dofs(left);
        let right_dofs = dofs(right);
        assert_eq!(left_dofs.len(), 3);
        assert_eq!(right_dofs.len(), 3);

        // Both shoulders share flexion/extension and axial-rotation limits.
        assert!((left_dofs[0].min + 1.0472).abs() < 1e-4);
        assert!((left_dofs[0].max - 2.9671).abs() < 1e-4);
        assert!((left_dofs[1].min + 1.5708).abs() < 1e-4);
        assert!((left_dofs[1].max - 1.5708).abs() < 1e-4);

        // Mirroring reverses the abduction axis but preserves the same physical envelope.
        assert_eq!(left_dofs[2].axis, [0.0, 0.0, 1.0]);
        assert_eq!(right_dofs[2].axis, [0.0, 0.0, -1.0]);
        assert!((left_dofs[2].min + 0.6981).abs() < 1e-4);
        assert!((left_dofs[2].max - 2.9671).abs() < 1e-4);
        assert!((right_dofs[2].min + 0.6981).abs() < 1e-4);
        assert!((right_dofs[2].max - 2.9671).abs() < 1e-4);
    }

    #[test]
    fn non_shoulder_arm_segments_keep_their_own_joint_contract() {
        let spec = spec::compile("human character");
        let body = plan::plan(&spec);
        let elbow = body.segments.iter().find(|s| s.name == "arm_1.l").expect("elbow segment");
        let elbow_dofs = dofs(elbow);
        assert_eq!(elbow_dofs.len(), 1);
        assert_eq!(elbow_dofs[0].min, 0.0);
        assert_eq!(elbow_dofs[0].max, 2.6);
    }
}
