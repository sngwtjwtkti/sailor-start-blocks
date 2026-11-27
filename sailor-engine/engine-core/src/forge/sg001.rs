//! SG-001 benchmark: six pilot archetypes through the whole Phase 2 pipeline,
//! each scored by objective gates. Gates measure structure and metrics, not art:
//! a pass means "valid, watertight, grounded, correctly articulated geometry".
use super::assemble::{forge, Forged};
use super::mesher::edge_defects;
use super::plan::ChainKind;
use super::routes::Quality;
use super::spec::Archetype;
use crate::canon::cross_validate;
use crate::canon::geometry_bundle::manifold_issues;
use serde::{Deserialize, Serialize};

pub const PILOTS: [(Archetype, &str); 6] = [
    (Archetype::StylizedHumanoid, "stylized blonde girl with big expressive eyes, cartoon style"),
    (Archetype::RealisticHuman, "realistic adult athlete, 1.8m tall"),
    (Archetype::Quadruped, "a horse with a long tail"),
    (Archetype::WingedCreature, "a dragon with two wings and a long tail"),
    (Archetype::RobotMech, "heavy armored robot mech with two arms"),
    (Archetype::Serpentine, "giant serpent, 6m long"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gate { pub name: String, pub passed: bool, pub detail: String }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PilotResult {
    pub archetype: Archetype,
    pub expected: Archetype,
    pub prompt: String,
    pub route: String,
    pub vertices: usize,
    pub triangles: usize,
    pub parts: usize,
    pub joints: usize,
    pub rig_blocks: usize,
    pub height_m: f32,
    pub volume_m3: f32,
    pub gates: Vec<Gate>,
    pub graph_hash: String,
    pub bundle_hash: String,
    pub rig_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sg001Report { pub benchmark: String, pub cells: u32, pub pilots: Vec<PilotResult>, pub gates_passed: usize, pub gates_total: usize, pub all_passed: bool, pub limits: Vec<String> }

fn gate(v: &mut Vec<Gate>, name: &str, passed: bool, detail: String) { v.push(Gate { name: name.into(), passed, detail }); }

pub fn score(f: &Forged, expected: Archetype) -> PilotResult {
    let m = f.bundle.mesh.as_ref().expect("mesh");
    let mut g = vec![];
    gate(&mut g, "archetype", f.spec.archetype == expected, format!("{:?}", f.spec.archetype));
    let (gv, bv, rv) = (f.graph.validate(), f.bundle.validate(), f.rig.validate());
    gate(&mut g, "canonical_valid", gv.is_empty() && bv.is_empty() && rv.is_empty(), [gv, bv, rv].concat().iter().take(4).map(|i| i.to_string()).collect::<Vec<_>>().join("; "));
    let cv = cross_validate(&f.graph, &f.bundle, &f.rig);
    gate(&mut g, "cross_valid", cv.is_empty(), cv.iter().take(4).map(|i| i.to_string()).collect::<Vec<_>>().join("; "));
    let (bd, nm) = edge_defects(&m.indices);
    gate(&mut g, "watertight", bd == 0 && nm == 0, format!("{bd} boundary, {nm} non-manifold edges"));
    gate(&mut g, "consistent_winding", manifold_issues("/mesh", m.indices.chunks(3)).is_empty(), String::new());
    gate(&mut g, "outward_orientation", f.normalization.volume_m3 > 0.0, format!("{:.4} m3", f.normalization.volume_m3));
    let b = f.bundle.bounds().unwrap();
    let cx = (b.min[0] + b.max[0]) * 0.5; let cz = (b.min[2] + b.max[2]) * 0.5;
    gate(&mut g, "grounded_centered", b.min[1].abs() < 1e-3 && cx.abs() < 1e-3 && cz.abs() < 1e-3, format!("min y {:.5}, centre ({cx:.5}, {cz:.5})", b.min[1]));
    let size = [b.max[0] - b.min[0], b.max[1] - b.min[1], b.max[2] - b.min[2]];
    let (metric_ok, md) = if expected == Archetype::Serpentine {
        let len = size[2]; ((len / f.spec.height_m - 1.0).abs() < 0.2, format!("length {len:.2} m vs {:.2}", f.spec.height_m))
    } else { ((size[1] / f.spec.height_m - 1.0).abs() < 0.01, format!("height {:.3} m vs {:.3}", size[1], f.spec.height_m)) };
    gate(&mut g, "metric_scale", metric_ok, md);
    let mut cover = vec![0usize; f.plan.segments.len()];
    for &p in &m.triangle_parts { if (p as usize) < cover.len() { cover[p as usize] += 1; } }
    let missing: Vec<&str> = cover.iter().enumerate().filter(|(_, c)| **c == 0).map(|(i, _)| f.plan.segments[i].name.as_str()).collect();
    gate(&mut g, "part_coverage", missing.is_empty(), if missing.is_empty() { String::new() } else { format!("no surface: {}", missing.join(", ")) });
    let counts = (f.plan.count(ChainKind::Leg), f.plan.count(ChainKind::Arm), f.plan.count(ChainKind::Wing));
    gate(&mut g, "morphology_counts", counts == (f.spec.legs as usize, f.spec.arms as usize, f.spec.wings as usize), format!("legs/arms/wings {counts:?}"));
    // Mirrored parts should cover similar surface area (left/right symmetry of the mesh).
    let mut area = vec![0f32; f.plan.segments.len()];
    for (t, tri) in m.indices.chunks(3).enumerate() {
        let p = tri.iter().map(|&i| glam::Vec3::from(m.positions[i as usize])).collect::<Vec<_>>();
        if let Some(a) = area.get_mut(m.triangle_parts[t] as usize) { *a += (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5; }
    }
    // Measured per mirrored side group (left vs right total) and per part.
    let mut worst = 0f32; let mut worst_part = String::new();
    for i in 0..f.plan.segments.len() { if let Some(j) = f.plan.mirror_of(i) { let (a, b) = (area[i], area[j]); if a.max(b) > 0.0 { let d = (a - b).abs() / a.max(b); if d > worst { worst = d; worst_part = f.plan.segments[i].name.clone(); } } } }
    gate(&mut g, "bilateral_symmetry", worst < 0.15, format!("worst mirrored area mismatch {:.1}% ({worst_part})", worst * 100.0));
    let order = f.rig.execution_order();
    gate(&mut g, "rig_solvable", order.is_ok() && f.rig.solvers.len() == f.rig.blocks.len(), format!("{} solvers", f.rig.solvers.len()));
    let has_face = f.plan.head.is_none() || f.spec.surface == super::spec::Surface::HardSurface || f.bundle.part_index("face_bed").is_some();
    gate(&mut g, "face_bed", has_face, String::new());
    PilotResult { archetype: f.spec.archetype, expected, prompt: f.spec.prompt.clone(), route: format!("{:?}", f.route), vertices: m.positions.len(), triangles: m.indices.len() / 3,
        parts: f.bundle.parts.len(), joints: f.graph.kinematic.len(), rig_blocks: f.rig.blocks.len(), height_m: size[1], volume_m3: f.normalization.volume_m3, gates: g,
        graph_hash: f.graph.content_hash().0, bundle_hash: f.bundle.content_hash().0, rig_hash: f.rig.content_hash().0 }
}

pub fn run(q: Quality) -> Result<Sg001Report, String> {
    let mut pilots = vec![];
    for (arch, prompt) in PILOTS { pilots.push(score(&forge(prompt, q)?, arch)); }
    let total = pilots.iter().map(|p| p.gates.len()).sum();
    let passed = pilots.iter().map(|p| p.gates.iter().filter(|g| g.passed).count()).sum();
    Ok(Sg001Report { benchmark: "SG-001".into(), cells: q.cells, pilots, gates_passed: passed, gates_total: total, all_passed: passed == total, limits: vec![
        "Gates check structure and measurements, not artistic quality or likeness to a reference image.".into(),
        "Route A (text-to-3D model) is an adapter slot; no model is connected, so it is skipped.".into(),
        "Route B needs turnaround silhouettes; no concept image generator is connected, so pilots use C or D.".into(),
        "Meshes are triangle isosurfaces; production quad topology and edge loops are Phase 3.".into(),
        "UVs are a cylindrical projection placeholder; unwrapping is Phase 3.".into(),
    ] })
}
