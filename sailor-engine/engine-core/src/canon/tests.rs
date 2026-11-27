use super::coords::*;
use super::geometry_bundle::*;
use super::graph::*;
use super::ids::*;
use super::rig_program::*;
use super::*;
use std::collections::{BTreeMap, BTreeSet};

fn prov() -> Provenance { Provenance { generator: "test".into(), route: "fixture".into(), seed: 7, notes: vec![] } }
fn hinge(min: f32, max: f32) -> Dof { Dof { axis: [1.0, 0.0, 0.0], min, max, rest: 0.0 } }

fn morph(g: &SailorCharacterGraph, name: &str, part: &str, parent: Option<&str>, side: Side) -> MorphNode {
    MorphNode { id: g.id(Domain::Morphology, name), name: name.into(), parent: parent.map(|p| g.id(Domain::Morphology, p)), part: part.into(), side, mirror: None, tags: BTreeSet::new(), proportions: BTreeMap::new() }
}
fn joint(g: &SailorCharacterGraph, name: &str, parent: Option<&str>, kind: JointKind, dofs: Vec<Dof>, y: f32, drives: &str) -> Joint {
    Joint { id: g.id(Domain::Kinematic, name), name: name.into(), parent: parent.map(|p| g.id(Domain::Kinematic, p)), kind, rest: Transform::at([0.0, y, 0.0]), dofs, drives: vec![NodeRef { domain: Domain::Morphology, id: g.id(Domain::Morphology, drives) }] }
}

/// A winged quadruped: proves nothing assumes a biped template.
fn creature() -> SailorCharacterGraph {
    let mut g = SailorCharacterGraph::new("asset.griffin", "Griffin", prov());
    g.morphology = vec![morph(&g, "body", "torso", None, Side::Center), morph(&g, "wing.l", "wing", Some("body"), Side::Left), morph(&g, "wing.r", "wing", Some("body"), Side::Right), morph(&g, "tail", "tail", Some("body"), Side::Center)];
    let (l, r) = (g.id(Domain::Morphology, "wing.l"), g.id(Domain::Morphology, "wing.r"));
    g.morphology[1].mirror = Some(r); g.morphology[2].mirror = Some(l);
    g.kinematic = vec![
        joint(&g, "root", None, JointKind::Free, vec![hinge(-1e3, 1e3); 6], 1.0, "body"),
        joint(&g, "wing_l_0", Some("root"), JointKind::Ball, vec![hinge(-1.5, 1.5); 3], 0.2, "wing.l"),
        joint(&g, "wing_l_1", Some("wing_l_0"), JointKind::Hinge, vec![hinge(-2.0, 0.2)], 0.5, "wing.l"),
        joint(&g, "wing_l_2", Some("wing_l_1"), JointKind::Hinge, vec![hinge(-2.0, 0.2)], 0.5, "wing.l"),
        joint(&g, "tail", Some("root"), JointKind::Spline, vec![], -0.3, "tail"),
    ];
    let root = g.id(Domain::Kinematic, "root");
    g.deformation = vec![DeformNode { id: g.id(Domain::Deformation, "skin.body"), name: "skin".into(), kind: DeformKind::Skin { geometry_part: "body".into(), influences: vec![NodeRef { domain: Domain::Kinematic, id: root.clone() }], dual_quaternion: true, max_influences: 4 } }];
    g.control = vec![ControlNode { id: g.id(Domain::Control, "wing_l"), name: "wing_l".into(), rig_block: "wing_l".into(), targets: vec![NodeRef { domain: Domain::Kinematic, id: g.id(Domain::Kinematic, "wing_l_1") }] }];
    g.motion = vec![MotionNode { id: g.id(Domain::Motion, "takeoff"), name: "takeoff".into(), duration_s: 2.0, looping: false,
        phases: vec![MotionPhase { name: "anticipation".into(), start_s: 0.0, end_s: 0.4 }, MotionPhase { name: "takeoff".into(), start_s: 0.4, end_s: 1.0 }, MotionPhase { name: "flight".into(), start_s: 1.0, end_s: 2.0 }],
        drives: vec![NodeRef { domain: Domain::Control, id: g.id(Domain::Control, "wing_l") }], tags: BTreeSet::new() }];
    g
}

fn rig_for(g: &SailorCharacterGraph) -> SailorRigProgram {
    let mut p = SailorRigProgram::new(&g.asset_id, g.kinematic.iter().map(|j| j.name.clone()).collect());
    p.graph_hash = Some(g.content_hash());
    p.blocks = vec![
        Block { name: "root".into(), kind: BlockKind::Root { joint: "root".into() }, channels: vec![] },
        Block { name: "wing_l".into(), kind: BlockKind::WingFold { chain: vec!["wing_l_0".into(), "wing_l_1".into(), "wing_l_2".into()] }, channels: vec![Channel { name: "fold".into(), range: ChannelRange::Unit, default: 0.0 }] },
        Block { name: "tail".into(), kind: BlockKind::TailWave { chain: vec!["tail".into(), "tail".into()] }, channels: vec![] },
    ];
    p.solvers = vec![
        Solver { name: "wing_fk".into(), kind: SolverKind::Fk, block: "wing_l".into(), inputs: vec!["wing_l.fold".into(), "solver:root_fk".into()], outputs: vec!["wing_l_1".into()], params: BTreeMap::new() },
        Solver { name: "root_fk".into(), kind: SolverKind::Fk, block: "root".into(), inputs: vec![], outputs: vec!["root".into()], params: BTreeMap::new() },
    ];
    p
}

fn bundle_for(g: &SailorCharacterGraph) -> SailorCharacterGeometryBundle {
    let mut b = SailorCharacterGeometryBundle::new(&g.asset_id);
    b.graph_hash = Some(g.content_hash());
    b.parts = vec![SemanticPart { label: "body".into(), morph_node: Some(g.morphology[0].id.0.clone()), tags: BTreeSet::new() }];
    // Closed tetrahedron, consistently wound, offset and oversized so normalization has work to do.
    let pos = vec![[10.0, 5.0, 3.0], [12.0, 5.0, 3.0], [11.0, 5.0, 5.0], [11.0, 9.0, 4.0]];
    let faces: Vec<Vec<u32>> = vec![vec![0, 2, 1], vec![0, 1, 3], vec![1, 2, 3], vec![2, 0, 3]];
    b.cage = Some(SubdivisionCage { positions: pos.clone(), faces: faces.clone(), creases: vec![], face_parts: vec![0; 4], levels: 2 });
    b.mesh = Some(ProductionMesh { normals: vec![[0.0, 1.0, 0.0]; 4], uvs: vec![], positions: pos, indices: faces.concat(), triangle_parts: vec![0; 4], triangle_materials: vec![0; 4], materials: vec!["skin".into()] });
    b.sockets = vec![Socket { name: "saddle".into(), kind: SocketKind::Mount, part: 0, joint: Some(g.kinematic[0].id.0.clone()), local: Transform::at([0.0, 1.0, 0.0]) }];
    b
}

#[test]
fn node_ids_are_deterministic_uuids() {
    let a = NodeId::derive("asset", "Kinematic/hip");
    assert_eq!(a, NodeId::derive("asset", "Kinematic/hip"));
    assert_ne!(a, NodeId::derive("asset", "Kinematic/knee"));
    assert_ne!(a, NodeId::derive("other", "Kinematic/hip"));
    assert!(a.is_well_formed());
    assert_eq!(&a.0[14..15], "5");
    assert!(!NodeId("not-a-uuid".into()).is_well_formed());
}

#[test]
fn content_hash_is_key_order_independent_and_sensitive() {
    let mut m1 = BTreeMap::new(); m1.insert("b", 1); m1.insert("a", 2);
    let v1 = serde_json::json!({"b": 1, "a": 2});
    let v2 = serde_json::json!({"a": 2, "b": 1});
    assert_eq!(content_hash(&v1), content_hash(&v2));
    assert_eq!(content_hash(&m1), content_hash(&v2));
    assert_ne!(content_hash(&v1), content_hash(&serde_json::json!({"a": 2, "b": 2})));
    assert!(content_hash(&v1).0.starts_with("sha256:"));
}

#[test]
fn creature_graph_validates_and_round_trips() {
    let g = creature();
    assert_eq!(g.validate(), vec![]);
    let back = SailorCharacterGraph::from_json(&g.to_json()).unwrap();
    assert_eq!(back, g);
    assert_eq!(back.content_hash(), g.content_hash());
    assert_eq!(g.joint_order().unwrap()[0], 0);
}

#[test]
fn graph_additive_domains_load_legacy_documents_and_validate_typed_anchors() {
    let g = creature();
    let mut legacy: serde_json::Value = serde_json::from_str(&g.to_json()).unwrap();
    legacy.as_object_mut().unwrap().remove("appearance");
    legacy.as_object_mut().unwrap().remove("simulation");
    let loaded = SailorCharacterGraph::from_json(&legacy.to_string()).unwrap();
    assert!(loaded.appearance.is_empty() && loaded.simulation.is_empty());

    let mut extended = g.clone();
    extended.appearance.push(SurfaceNode {
        id: NodeId::derive(&g.asset_id, "Appearance/torso/skin"),
        name: "torso.skin".into(),
        geometry_part: "torso".into(),
        material: "skin".into(),
        shader: "sailor_pbr_v1".into(),
        parameters: BTreeMap::new(),
    });
    extended.simulation.push(SimulationNode {
        id: NodeId::derive(&g.asset_id, "Simulation/body/test_pbd"),
        name: "body::test_pbd".into(),
        geometry_part: "body".into(),
        solver: "test_pbd".into(),
        anchors: vec![NodeRef { domain: Domain::Kinematic, id: g.kinematic[0].id.clone() }],
        parameters: BTreeMap::new(),
    });
    assert!(extended.validate().is_empty(), "{:?}", extended.validate());
    let mut bad = extended.clone();
    bad.simulation[0].anchors[0].id = NodeId::derive("wrong", "joint");
    assert!(bad.validate().iter().any(|i| i.message == "dangling reference"));
    assert_ne!(extended.appearance_hash(), extended.simulation_hash());
}

#[test]
fn graph_rejects_cycles_dangling_and_cross_domain_refs() {
    let mut g = creature();
    g.kinematic[0].parent = Some(g.id(Domain::Kinematic, "wing_l_2"));
    assert!(g.validate().iter().any(|i| i.message.contains("cycle")));
    assert!(g.joint_order().is_none());

    let mut g = creature();
    g.kinematic[1].drives[0].domain = Domain::Motion;
    assert!(g.validate().iter().any(|i| i.message.contains("not allowed")));

    let mut g = creature();
    g.control[0].targets[0].id = NodeId::derive("x", "y");
    assert!(g.validate().iter().any(|i| i.message == "dangling reference"));

    let mut g = creature();
    let dup = g.morphology[0].id.clone(); g.morphology[3].id = dup;
    assert!(g.validate().iter().any(|i| i.message == "duplicate node id"));
}

#[test]
fn graph_checks_dofs_mirrors_and_motion_phases() {
    let mut g = creature();
    g.kinematic[2].dofs = vec![];
    assert!(g.validate().iter().any(|i| i.message.contains("Hinge joint needs 1")));
    let mut g = creature();
    g.kinematic[2].dofs[0] = Dof { axis: [1.0, 0.0, 0.0], min: 1.0, max: 0.0, rest: 0.5 };
    assert!(g.validate().iter().any(|i| i.message == "dof min exceeds max"));
    let mut g = creature();
    g.morphology[2].mirror = None;
    assert!(g.validate().iter().any(|i| i.message == "mirror is not reciprocal"));
    let mut g = creature();
    g.motion[0].phases[2].end_s = 3.0;
    assert!(g.validate().iter().any(|i| i.message.contains("phases")));
}

#[test]
fn domain_hashes_isolate_changes() {
    let g = creature();
    let mut h = g.clone();
    h.motion[0].duration_s = 2.5;
    h.motion[0].phases[2].end_s = 2.5;
    assert_eq!(g.domain_hash(Domain::Kinematic), h.domain_hash(Domain::Kinematic));
    assert_ne!(g.domain_hash(Domain::Motion), h.domain_hash(Domain::Motion));
    assert_ne!(g.content_hash(), h.content_hash());
}

#[test]
fn loader_rejects_wrong_version_and_invalid_data() {
    let g = creature();
    let mut v: serde_json::Value = serde_json::from_str(&g.to_json()).unwrap();
    v["schema_version"] = 99.into();
    assert!(matches!(SailorCharacterGraph::from_json(&v.to_string()), Err(LoadError::Version { found: 99, .. })));
    let mut bad = g.clone(); bad.kinematic[1].rest.scale = [-1.0, 1.0, 1.0];
    assert!(matches!(SailorCharacterGraph::from_json(&bad.to_json()), Err(LoadError::Invalid(_))));
    assert!(matches!(SailorCharacterGraph::from_json("{"), Err(LoadError::Json(_))));
}

#[test]
fn coordinate_convention_and_transform_hygiene() {
    assert_eq!(CoordinateSystem::SAILOR.validate("/c"), vec![]);
    let left = CoordinateSystem { handedness: Handedness::Left, ..CoordinateSystem::SAILOR };
    assert_eq!(left.validate("/c").len(), 1);
    let zup = CoordinateSystem { up: Axis::PosZ, ..CoordinateSystem::SAILOR };
    assert_eq!(zup.validate("/c").len(), 1);
    assert_eq!(Transform::default().validate("/t"), vec![]);
    let t = Transform { rotation: [0.0, 0.0, 0.0, 2.0], ..Default::default() };
    assert!(t.validate("/t").iter().any(|i| i.message.contains("unit")));
    let t = Transform { translation: [f32::NAN, 0.0, 0.0], ..Default::default() };
    assert_eq!(t.validate("/t").len(), 1);
}

#[test]
fn normalization_grounds_centres_and_scales() {
    let mut pts = vec![[10.0, 5.0, 3.0], [12.0, 9.0, 5.0]];
    let rec = normalize_points(&mut pts, Some(1.8)).unwrap();
    assert!((rec.uniform_scale - 0.45).abs() < 1e-6);
    let b = Aabb::of(&pts).unwrap();
    assert!(b.min[1].abs() < 1e-6 && (b.max[1] - 1.8).abs() < 1e-5);
    assert!((b.min[0] + b.max[0]).abs() < 1e-6 && (b.min[2] + b.max[2]).abs() < 1e-6);
    assert_eq!(check_normalized(&pts, "/p", 1e-4), vec![]);
}

#[test]
fn bundle_validates_normalizes_and_round_trips() {
    let g = creature();
    let mut b = bundle_for(&g);
    let topology = SimulationTopology {
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        seams: vec![[0, 1]],
        pinned: vec![true, false, false, false],
    };
    let topology_hash = content_hash(&(&topology.triangles, &topology.seams, &topology.pinned));
    b.simulation_caches.push(SimulationCache {
        geometry_part: "body".into(),
        solver: "test_pbd".into(),
        topology_hash,
        topology: Some(topology),
        sample_rate_hz: 30.0,
        vertex_count: 4,
        frames: vec![vec![[10.0, 5.0, 3.0]; 4], vec![[10.0, 5.1, 3.0]; 4]],
        velocities: vec![vec![[1.0, 0.0, 0.0]; 4], vec![[1.0, 0.0, 0.0]; 4]],
    });
    assert_eq!(b.validate(), vec![]);
    let rec = b.normalize(Some(2.0)).unwrap();
    assert!((rec.result_bounds.size()[1] - 2.0).abs() < 1e-5);
    assert!((b.sockets[0].local.translation[1] - 0.5).abs() < 1e-6);
    assert!((b.simulation_caches[0].velocities[0][0][0] - 0.5).abs() < 1e-6);
    assert_eq!(b.validate(), vec![]);
    let back = SailorCharacterGeometryBundle::from_json(&b.to_json()).unwrap();
    assert_eq!(back.content_hash(), b.content_hash());
}

#[test]
fn simulation_cache_verifies_reconstructable_topology_payload() {
    let topology = SimulationTopology {
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        seams: vec![[0, 1]],
        pinned: vec![true, false, false, false],
    };
    let hash = content_hash(&(&topology.triangles, &topology.seams, &topology.pinned));
    let cache = SimulationCache {
        geometry_part: "shirt".into(), solver: "sailor_cloth_pbd_v1".into(),
        topology_hash: hash, topology: Some(topology.clone()), sample_rate_hz: 30.0,
        vertex_count: 4, frames: vec![vec![[0.0; 3]; 4]], velocities: vec![vec![[0.0; 3]; 4]],
    };
    assert!(cache.validate().is_ok());
    assert!(cache.has_reconstructable_topology());
    let mut drifted = cache.clone();
    drifted.topology.as_mut().unwrap().triangles[0][0] = 3;
    assert!(drifted.validate().unwrap_err().contains("content hash"));
    let mut out_of_range = cache;
    out_of_range.topology.as_mut().unwrap().triangles[0][0] = 4;
    assert!(out_of_range.validate().unwrap_err().contains("out-of-range"));
}

#[test]
fn bundle_rejects_broken_geometry() {
    let g = creature();
    let mut b = bundle_for(&g); b.mesh.as_mut().unwrap().indices[0] = 99;
    assert!(b.validate().iter().any(|i| i.message == "index out of range"));
    let mut b = bundle_for(&g); b.cage.as_mut().unwrap().faces[0] = vec![0, 1, 2];
    assert!(b.validate().iter().any(|i| i.message == "inconsistent face winding"));
    let mut b = bundle_for(&g); b.cage.as_mut().unwrap().faces.push(vec![0, 1, 2]); b.cage.as_mut().unwrap().face_parts.push(0);
    assert!(b.validate().iter().any(|i| i.message.contains("non-manifold")));
    let mut b = bundle_for(&g); b.mesh.as_mut().unwrap().triangle_parts[0] = 5;
    assert!(b.validate().iter().any(|i| i.path == "/mesh/triangle_parts"));
    let mut b = bundle_for(&g); b.sockets.push(b.sockets[0].clone());
    assert!(b.validate().iter().any(|i| i.message.contains("socket names")));
    let mut b = bundle_for(&g); b.voxels = Some(VoxelGrid { origin: [0.0; 3], voxel_size: 0.1, dims: [2, 2, 2], occupied: vec![3, 8] });
    assert!(b.validate().iter().any(|i| i.message == "voxel index out of grid"));
    let b = SailorCharacterGeometryBundle::new("empty");
    assert!(b.validate().iter().any(|i| i.message == "bundle holds no geometry"));
}

#[test]
fn rig_program_orders_solvers_deterministically() {
    let g = creature();
    let p = rig_for(&g);
    assert_eq!(p.validate(), vec![]);
    assert_eq!(p.execution_order().unwrap(), vec![1, 0]);
    let back = SailorRigProgram::from_json(&p.to_json()).unwrap();
    assert_eq!(back.content_hash(), p.content_hash());
}

#[test]
fn rig_program_rejects_cycles_unknown_names_and_bad_channels() {
    let g = creature();
    let mut p = rig_for(&g); p.solvers[1].inputs.push("solver:wing_fk".into());
    assert!(p.execution_order().is_err());
    assert!(p.validate().iter().any(|i| i.message.contains("cycle")));
    let mut p = rig_for(&g); p.solvers[0].outputs.push("ghost".into());
    assert!(p.validate().iter().any(|i| i.message.contains("unknown output")));
    let mut p = rig_for(&g); p.blocks[1].channels[0].default = 2.0;
    assert!(p.validate().iter().any(|i| i.message.contains("default outside")));
    let mut p = rig_for(&g); p.blocks.push(Block { name: "steal".into(), kind: BlockKind::Root { joint: "wing_l_1".into() }, channels: vec![] });
    assert!(p.validate().iter().any(|i| i.message.contains("already owned")));
    let mut p = rig_for(&g); p.blocks.push(Block { name: "arm".into(), kind: BlockKind::LimbIkFk { chain: vec!["a".into()], pole: "".into() }, channels: vec![] });
    let r = p.validate();
    assert!(r.iter().any(|i| i.message.contains("too short")) && r.iter().any(|i| i.message.contains("pole")));
}

#[test]
fn graph_bundle_and_rig_cross_validate() {
    let g = creature();
    let (b, p) = (bundle_for(&g), rig_for(&g));
    assert_eq!(cross_validate(&g, &b, &p), vec![]);
    let mut g2 = g.clone(); g2.name = "Renamed".into();
    let r = cross_validate(&g2, &b, &p);
    assert!(r.iter().any(|i| i.path == "/bundle/graph_hash") && r.iter().any(|i| i.path == "/rig/graph_hash"));
    let mut b2 = b.clone(); b2.parts[0].label = "torso".into();
    assert!(cross_validate(&g, &b2, &p).iter().any(|i| i.message.contains("not in bundle")));
    let mut p2 = p.clone(); p2.blocks.retain(|b| b.name != "wing_l"); 
    assert!(cross_validate(&g, &b, &p2).iter().any(|i| i.message.contains("rig block")));

    let mut gc = g.clone();
    gc.simulation.push(SimulationNode {
        id: NodeId::derive(&g.asset_id, "Simulation/body/test_pbd"),
        name: "body::test_pbd".into(), geometry_part: "body".into(), solver: "test_pbd".into(),
        anchors: vec![NodeRef { domain: Domain::Kinematic, id: g.kinematic[0].id.clone() }],
        parameters: BTreeMap::new(),
    });
    let mut bc = b.clone();
    let topology = SimulationTopology {
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        seams: vec![],
        pinned: vec![false; 4],
    };
    let topology_hash = content_hash(&(&topology.triangles, &topology.seams, &topology.pinned));
    bc.simulation_caches.push(SimulationCache {
        geometry_part: "body".into(), solver: "test_pbd".into(), topology_hash,
        topology: Some(topology),
        sample_rate_hz: 30.0, vertex_count: 4,
        frames: vec![vec![[0.0; 3]; 4]], velocities: vec![vec![[0.0; 3]; 4]],
    });
    let mut pc = p.clone();
    bc.graph_hash = Some(gc.content_hash()); pc.graph_hash = Some(gc.content_hash());
    assert!(cross_validate(&gc, &bc, &pc).is_empty(), "{:?}", cross_validate(&gc, &bc, &pc));
    bc.simulation_caches[0].solver = "wrong_solver".into();
    assert!(cross_validate(&gc, &bc, &pc).iter().any(|i| i.message.contains("matching canonical simulation")));

    let mut gg = g.clone();
    let mut bg = b.clone(); let mut pg = p.clone();
    bg.groom_system = Some(GroomSystem {
        anchor_joint: "not_a_joint".into(), local_origin: [0.0; 3], hair_style: "Test".into(),
        hair_tone: 0.5, settings: crate::character_groom::GroomSettings::default(),
        guides: vec![vec![[0.0; 3]; 4]],
    });
    bg.graph_hash = Some(gg.content_hash()); pg.graph_hash = Some(gg.content_hash());
    assert!(cross_validate(&gg, &bg, &pg).iter().any(|i| i.path == "/bundle/groom_system/anchor_joint"));

    let mut ga = g.clone();
    ga.appearance.push(SurfaceNode {
        id: NodeId::derive(&g.asset_id, "Appearance/ghost/skin"),
        name: "ghost.skin".into(), geometry_part: "ghost".into(), material: "skin".into(),
        shader: "sailor_pbr_v1".into(), parameters: BTreeMap::new(),
    });
    let mut ba = b.clone(); let mut pa = p.clone();
    ba.graph_hash = Some(ga.content_hash()); pa.graph_hash = Some(ga.content_hash());
    assert!(cross_validate(&ga, &ba, &pa).iter().any(|i| i.path == "/graph/appearance/0/geometry_part"));

    let mut gs = g.clone();
    gs.simulation.push(SimulationNode {
        id: NodeId::derive(&g.asset_id, "Simulation/ghost"),
        name: "ghost::cloth".into(), geometry_part: "ghost".into(), solver: "cloth".into(),
        anchors: vec![NodeRef { domain: Domain::Kinematic, id: g.kinematic[0].id.clone() }],
        parameters: BTreeMap::new(),
    });
    let mut bs = b.clone(); let mut ps = p.clone();
    bs.graph_hash = Some(gs.content_hash()); ps.graph_hash = Some(gs.content_hash());
    assert!(cross_validate(&gs, &bs, &ps).iter().any(|i| i.path == "/graph/simulation/0/geometry_part"));
}
