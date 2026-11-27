use super::assemble::{forge, forge_spec};
use super::mesher::{edge_defects, polygonize, Grid};
use super::plan::{plan, ChainKind};
use super::routes::{render_silhouettes, Quality};
use super::sg001;
use super::spec::{compile, Archetype, RouteId, Surface};
use glam::Vec3;

fn q() -> Quality { Quality { cells: 64, cage_cells: 16 } }

#[test]
fn compiler_classifies_and_counts_from_free_text() {
    assert_eq!(compile("a cute cartoon girl").archetype, Archetype::StylizedHumanoid);
    assert_eq!(compile("realistic soldier").archetype, Archetype::RealisticHuman);
    assert_eq!(compile("a wolf").archetype, Archetype::Quadruped);
    assert_eq!(compile("red dragon").archetype, Archetype::WingedCreature);
    let m = compile("battle robot with four arms");
    assert_eq!((m.archetype, m.surface, m.arms, m.routes[1]), (Archetype::RobotMech, Surface::HardSurface, 4, RouteId::D));
    assert_eq!(compile("sea serpent").archetype, Archetype::Serpentine);
    let s = compile("a spider"); assert_eq!(s.legs, 8);
    assert_eq!(compile("a horse with six legs").legs, 6);
    assert!((compile("a 3m tall ogre").height_m - 3.0).abs() < 1e-5);
    assert_eq!(compile("a girl with wings").wings, 2);
    assert_eq!(compile("same prompt").seed, compile("same prompt").seed);
}

#[test]
fn plans_follow_counts_not_templates() {
    for (p, legs, arms, wings) in [("a horse with six legs", 6, 0, 0), ("centaur horse with two arms", 4, 2, 0), ("a cat with four wings", 4, 0, 4), ("robot with four arms", 2, 4, 0)] {
        let pl = plan(&compile(p));
        assert_eq!((pl.count(ChainKind::Leg), pl.count(ChainKind::Arm), pl.count(ChainKind::Wing)), (legs, arms, wings), "{p}");
    }
}

#[test]
fn marching_tetrahedra_sphere_is_watertight_and_accurate() {
    let f = |p: Vec3| p.length() - 1.0;
    let g = Grid::sample(Vec3::splat(-1.0), Vec3::splat(1.0), 32, &f);
    let m = polygonize(&g);
    assert_eq!(edge_defects(&m.indices), (0, 0));
    let vol = super::mesher::signed_volume(&m.positions, &m.indices);
    assert!((vol / (4.0 / 3.0 * std::f32::consts::PI) - 1.0).abs() < 0.03, "{vol}");
    assert!(m.positions.iter().all(|p| (Vec3::from(*p).length() - 1.0).abs() < 0.02));
}

#[test]
fn forged_character_is_canonical_watertight_and_grounded() {
    let f = forge("stylized girl", q()).unwrap();
    let r = sg001::score(&f, Archetype::StylizedHumanoid);
    for g in &r.gates { assert!(g.passed, "{} failed: {}", g.name, g.detail); }
    assert!(f.bundle.point_clouds.iter().any(|p| p.name == "hair_root" && p.positions.len() > 40));
    assert!(f.bundle.sockets.iter().any(|s| s.name.starts_with("grip.")));
}

#[test]
fn humanoid_forge_emits_head_local_anatomical_loop_topology() {
    let f = forge("stylized human", q()).unwrap();
    let face = f.bundle.face_topology.as_ref().expect("face topology subasset");
    assert_eq!(face.anchor_joint, f.plan.segments[f.plan.head.unwrap()].name);
    assert_eq!(face.feature_loops.len(), 3);
    assert_eq!(face.support_paths.len(), 4);
    assert!(face.feature_loops.iter().all(|feature| feature.len() >= 6));
    assert!(f.bundle.validate().is_empty(), "{:?}", f.bundle.validate());
}

#[test]
fn humanoid_forge_emits_canonical_head_local_groom_guides() {
    let f = forge("stylized human", q()).unwrap();
    let groom = f.bundle.groom_system.as_ref().expect("groom guide subasset");
    assert_eq!(groom.anchor_joint, f.plan.segments[f.plan.head.unwrap()].name);
    assert!(groom.guides.len() >= 100, "expected dense groom guide coverage, got {}", groom.guides.len());
    assert!(groom.guides.iter().all(|guide| guide.len() >= 4));
    assert!(f.bundle.validate().is_empty(), "{:?}", f.bundle.validate());
}

#[test]
fn forge_populates_first_class_appearance_and_simulation_domains() {
    let f = forge("stylized human", q()).unwrap();
    assert!(!f.graph.appearance.is_empty(), "actual mesh material assignments should populate appearance");
    assert!(f.graph.appearance.iter().all(|s| !s.geometry_part.is_empty() && !s.material.is_empty() && !s.shader.is_empty()));
    assert!(!f.graph.simulation.is_empty(), "hair dynamics binding should populate simulation");
    assert!(f.graph.simulation.iter().all(|s| s.solver == "groom_spring" && !s.anchors.is_empty()));
    assert!(f.graph.validate().is_empty(), "{:?}", f.graph.validate());
    assert_ne!(f.graph.appearance_hash().0, f.graph.simulation_hash().0);

    let manifest = crate::canon::production_graph::SailorProductionGraph::from_pipeline(
        &f.graph, &f.bundle, &f.rig, &[],
    );
    assert!(manifest.validate().is_empty(), "{:?}", manifest.validate());
    for path in [
        "appearance/semantic_surface_assignments",
        "simulation/solver_bindings",
        "anatomy/face_loop_topology",
        "appearance/groom_guides",
    ] {
        let node = manifest.artifacts.iter().find(|a| a.path == path)
            .unwrap_or_else(|| panic!("missing production artifact node: {path}"));
        assert_eq!(node.status, crate::canon::production_graph::ArtifactStatus::Prototype, "{path}");
        assert!(node.content_hash.is_some(), "{path} must have a content hash");
    }
}

#[test]
fn non_humanoid_forge_does_not_fabricate_human_face_topology() {
    let f = forge("a wolf", q()).unwrap();
    assert!(f.bundle.face_topology.is_none());
}

#[test]
fn forging_is_deterministic() {
    let (a, b) = (forge("a horse", q()).unwrap(), forge("a horse", q()).unwrap());
    assert_eq!(a.bundle.content_hash(), b.bundle.content_hash());
    assert_eq!(a.graph.content_hash(), b.graph.content_hash());
    assert_eq!(a.rig.content_hash(), b.rig.content_hash());
}

#[test]
fn route_b_reconstructs_from_turnaround_silhouettes() {
    let spec = compile("a horse");
    let views = render_silhouettes(&plan(&spec), 96);
    let f = forge_spec(spec, q(), views).unwrap();
    assert_eq!(f.route, RouteId::B);
    assert!(f.normalization.watertight);
    assert!(f.graph.validate().is_empty() && f.bundle.validate().is_empty());
    assert!(crate::canon::cross_validate(&f.graph, &f.bundle, &f.rig).is_empty());
}

#[test]
fn route_a_is_never_faked() {
    let r = forge("a wolf", q()).unwrap();
    assert!(r.route_log.iter().any(|l| l.contains("route A: skipped")));
    assert_ne!(r.route, RouteId::A);
}

#[test]
fn sg001_all_six_pilots_pass_every_gate() {
    let rep = sg001::run(q()).unwrap();
    assert_eq!(rep.pilots.len(), 6);
    for p in &rep.pilots { for g in &p.gates { assert!(g.passed, "{:?} {} failed: {}", p.expected, g.name, g.detail); } }
    assert!(rep.all_passed);
}
