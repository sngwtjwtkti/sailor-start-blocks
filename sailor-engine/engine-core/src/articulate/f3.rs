//! F3 closing benchmark (`--f3 <out.json>`). One command that runs everything software can verify for
//! "Universal Articulation & Deformation Intelligence": the six SG-003 pilots, the twenty AT-001
//! stress morphologies, canonical IR integrity, and the IR → dynamics bridge. It also records the
//! items that are deliberately *not* software-verifiable, so a green report cannot be mistaken for
//! sign-off.
use super::dynamics_bridge::{bridge, DynamicsBridgeReport};
use super::{articulate, ArticulationQuality};
use crate::canon::cross_validate;
use crate::forge::assemble::forge;
use crate::forge::routes::Quality;
use crate::forge::sg001::{Gate, PILOTS};
use serde::{Deserialize, Serialize};

pub const STRESS_CASES: [(&str, &str); 20] = [
    ("close limbs", "A stylized humanoid with closely overlapping arms and legs"),
    ("thin appendages", "A slender winged creature with very thin wings and appendages"),
    ("bulky anatomy", "A giant heavy muscular bulky wolf quadruped"),
    ("asymmetric morphology", "A highly asymmetric winged humanoid with one oversized right wing"),
    ("repeated limbs", "A spider insect with eight legs and repeated articulated appendages"),
    ("unusual joint orientation", "A mechanical humanoid with unusual sideways joint orientations"),
    ("multiple articulation roots", "A mech character with two independent articulated mechanisms"),
    ("closed linkage", "A mechanical lizard with closed-loop piston linkages"),
    ("nearby separate surfaces", "A humanoid wearing close-fitting armor plates and separate surface accessories"),
    ("hybrid mechanisms", "A hybrid creature with a skeletal torso and flexible appendages"),
    ("insectoid", "An insectoid creature with six legs, antennae and mandibles"),
    ("quadruped tail", "A quadruped wolf with a long articulated tail"),
    ("multi-wing dragon", "A six-wing dragon with four legs, a segmented tail and a movable jaw"),
    ("axial body", "A long serpentine snake with many spine segments and no limbs"),
    ("slider mechanism", "A hard-surface robot with sliding piston joints and mechanical limbs"),
    ("multiple tails", "A winged creature with two long tails and two wings"),
    ("soft tentacles", "A soft-bodied octopus with eight flexible tentacles"),
    ("bird flight", "A large eagle with two wings and two legs that can fly"),
    ("rigid casing", "A hard-surface humanoid robot with rigid casing and articulated joints"),
    ("one part multiple mechanisms", "A creature whose long tail combines skeletal joints, spline bending and soft deformation"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct F3Case { pub label: String, pub prompt: String, pub gates: Vec<Gate>, pub bridge: DynamicsBridgeReport }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct F3Report {
    pub benchmark: String,
    pub cases: Vec<F3Case>,
    pub gates_passed: usize,
    pub gates_total: usize,
    pub all_passed: bool,
    /// Not software-verifiable. Recorded so a green report is never read as full sign-off.
    pub not_verifiable_here: Vec<String>,
}

fn gate(v: &mut Vec<Gate>, name: &str, passed: bool, detail: String) { v.push(Gate { name: name.into(), passed, detail }); }

pub fn case(label: &str, prompt: &str, cq: Quality) -> Result<F3Case, String> {
    let mut f = forge(prompt, cq)?;
    articulate(&mut f, ArticulationQuality::default())?;
    let ir = f.bundle.articulation_ir.clone().ok_or("articulation IR missing")?;
    let mut g = Vec::new();
    let issues = ir.validate();
    gate(&mut g, "ir_valid", issues.is_empty(), format!("{} IR issues", issues.len()));
    let mut cross = f.bundle.validate();
    cross.extend(cross_validate(&f.graph, &f.bundle, &f.rig));
    gate(&mut g, "canonical_valid", cross.is_empty(), format!("{} bundle/graph cross issues", cross.len()));
    let vertices = f.bundle.mesh.as_ref().map_or(0, |m| m.positions.len());
    let mut skinned = std::collections::BTreeSet::new();
    let mut duplicates = 0usize;
    for b in &ir.skinning_bindings { for v in &b.vertex_weights { if !skinned.insert(v.vertex_index) { duplicates += 1; } } }
    gate(&mut g, "skin_ownership_unique_and_complete", duplicates == 0 && skinned.len() == vertices, format!("{}/{} vertices skinned, {} duplicated", skinned.len(), vertices, duplicates));
    let undecided = ir.motion_capabilities.iter().filter(|c| c.requested && c.state == crate::canon::articulation::CapabilityState::NeedsClarification).count();
    gate(&mut g, "requested_motion_decided", undecided == 0, format!("{undecided} requested capabilities undecided"));
    gate(&mut g, "validation_report_passed", ir.validation.passed, format!("{} errors: {}", ir.validation.errors.len(), ir.validation.errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")));
    let br = bridge(&ir, prompt, 11);
    if br.flexible_systems > 0 {
        gate(&mut g, "dynamics_bridge_stable", br.all_passed(), format!("{} dynamic bodies, {} unmapped", br.bodies.len(), br.unmapped_system_ids.len()));
    }
    Ok(F3Case { label: label.into(), prompt: prompt.into(), gates: g, bridge: br })
}

pub fn run(pilot_quality: Quality) -> Result<F3Report, String> {
    let stress = Quality { cells: 16, cage_cells: 4 };
    let mut cases = Vec::new();
    for (arch, prompt) in PILOTS.iter() { cases.push(case(&format!("pilot/{arch:?}"), prompt, pilot_quality)?); }
    for (label, prompt) in STRESS_CASES.iter() { cases.push(case(&format!("stress/{label}"), prompt, stress)?); }
    let total = cases.iter().map(|c| c.gates.len()).sum();
    let passed = cases.iter().map(|c| c.gates.iter().filter(|g| g.passed).count()).sum();
    Ok(F3Report {
        benchmark: "F3".into(), cases, gates_passed: passed, gates_total: total, all_passed: passed == total,
        not_verifiable_here: vec![
            "Learned articulation/skinning models (TokenRig, Anymate, …) are registered adapters only: no licensed, digest-pinned checkpoint exists in this workspace, so none has been run. The rights gate blocks them by design.".into(),
            "Animator / technical-artist approval of the rigs and deformations is a human review and is not recorded.".into(),
            "Blender and OpenUSD round-trip checks need Blender and the pxr module; neither is installed in this workspace, so only the CI jobs can run them.".into(),
            "GPU-dependent renderer/subsurface tests need a Vulkan adapter and fail in this workspace for environment reasons.".into(),
            "Functional rigs for arbitrary unlabelled meshes need creator intent or observed motion; raw-mesh analysis proposes landmarks and axes only.".into(),
            "Facial targets are procedural falloffs, not sculpted FACS; muscle bulge, skin sliding and self-collision are not modelled by the correctives.".into(),
        ],
    })
}


