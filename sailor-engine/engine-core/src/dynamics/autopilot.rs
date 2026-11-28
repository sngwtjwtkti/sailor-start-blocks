//! Sprint 006 Stage 5 — autonomous dynamics setup. From a character's joint names and garment/hair
//! wishes it infers attachments, materials and colliders into a `SimulationIR`, builds the solver
//! sims, runs a probe, diagnoses failures (stretch, explosion, penetration, jitter) and repairs
//! parameters until the probe passes or the retry budget is spent. No questions asked of the user.
use super::ir::*;
use super::xpbd::{self, Collider as XCollider, Params, Sim};
use glam::Vec3;

#[derive(Debug, Clone, PartialEq)]
pub enum Issue { NonFinite, Stretch(f32), Penetration(f32), Jitter(f32) }

/// Library of physical presets, keyed by garment/hair words.
pub fn material_for(word: &str) -> PhysMaterial {
    let w = word.to_ascii_lowercase();
    let (name, density, stretch, shear, bend, damping) =
        if w.contains("silk") || w.contains("cape") || w.contains("scarf") { ("silk", 0.08, 1e-7, 1e-6, 2e-3, 0.5) }
        else if w.contains("leather") || w.contains("coat") { ("leather", 0.7, 1e-8, 1e-7, 1e-4, 0.8) }
        else if w.contains("denim") || w.contains("jeans") { ("denim", 0.4, 1e-8, 1e-7, 3e-4, 0.7) }
        else if w.contains("hair") || w.contains("tail") || w.contains("braid") { ("hair", 0.02, 1e-7, 1e-6, 5e-3, 1.5) }
        else if w.contains("feather") { ("feather", 0.004, 1e-8, 1e-7, 1e-4, 1.5) }
        else { ("cotton", 0.2, 1e-7, 1e-6, 1e-3, 0.6) };
    PhysMaterial { name: name.into(), density, stretch, shear, bend, damping, friction: 0.35, thickness: 0.004 }
}

#[derive(Debug, Clone)]
pub struct Wish { pub name: String, pub kind: BodyKind, pub attach: String, pub size: [f32; 2] }

/// Joint → collider proxy radius heuristic (never asks: finite, deterministic table).
fn collider_for(joint: &str) -> Option<(Shape, [f32; 3])> {
    let j = joint.to_ascii_lowercase();
    if j.contains("head") { Some((Shape::Sphere { r: 0.11 }, [0.0, 0.08, 0.0])) }
    else if j.contains("spine") || j.contains("chest") || j.contains("torso") { Some((Shape::Capsule { half: 0.15, r: 0.15 }, [0.0; 3])) }
    else if j.contains("arm") || j.contains("leg") || j.contains("thigh") || j.contains("shin") { Some((Shape::Capsule { half: 0.12, r: 0.055 }, [0.0; 3])) }
    else { None }
}

pub fn setup(name: &str, joints: &[String], wishes: &[Wish], seed: u64) -> SimulationIR {
    let mut ir = SimulationIR::new(name, seed);
    for j in joints { if let Some((shape, offset)) = collider_for(j) { ir.colliders.push(Collider { name: format!("{j}_col"), joint: j.clone(), shape, offset }) } }
    for w in wishes {
        let m = material_for(&w.name);
        let mi = match ir.materials.iter().position(|x| x.name == m.name) { Some(i) => i, None => { ir.materials.push(m); ir.materials.len() - 1 } };
        let res = match w.kind { BodyKind::Cloth => [14, 18], BodyKind::Strand => [12, 1], BodyKind::Feather => [14, 1], _ => [8, 1] };
        let bi = ir.bodies.len();
        ir.bodies.push(SimBody { name: w.name.clone(), kind: w.kind, material: mi, attach: w.attach.clone(), resolution: res, size: w.size });
        let reg = SolverRegistry::default();
        let kind = reg.route(&ir.bodies[bi], true).unwrap_or(SolverKind::RigidBasic);
        let (sub, it) = (4, 4);
        ir.solvers.push(SolverNode { id: format!("solver_{}", w.name), kind, bodies: vec![bi], substeps: sub, iterations: it });
    }
    // Garments are driven by the body first, hair/feathers after (they may rest on cloth).
    for (i, a) in ir.bodies.iter().enumerate() { for (j, b) in ir.bodies.iter().enumerate() { if a.kind == BodyKind::Cloth && b.kind != BodyKind::Cloth && i != j { ir.edges.push((i, j)) } } }
    ir
}

/// Build the runnable probe sim for one body of the IR (garment hung from its attachment, or strand).
pub fn probe_sim(ir: &SimulationIR, body: usize) -> Sim {
    let b = &ir.bodies[body]; let m = &ir.materials[b.material];
    let s = ir.solvers.iter().find(|s| s.bodies.contains(&body)).expect("every body has a solver");
    let p = Params { substeps: s.substeps, iterations: s.iterations, damping: m.damping, friction: m.friction, thickness: m.thickness, ..Default::default() };
    match b.kind {
        BodyKind::Cloth => {
            let (w, h) = (b.resolution[0] as usize, b.resolution[1] as usize);
            let spacing = b.size[0] / (w - 1) as f32;
            let mut sim = xpbd::cloth_grid(w, h, spacing, Vec3::new(-b.size[0] * 0.5, 1.5, 0.0), m.density, m.stretch, m.shear, m.bend, p);
            for i in 0..w { sim.pin(i) }
            sim.colliders.push(XCollider::Plane { y: 0.0 });
            sim
        }
        _ => xpbd::strand(b.resolution[0] as usize, b.size[0].max(0.05), Vec3::new(0.0, 1.5, 0.0), -Vec3::Y, m.density, m.stretch, m.bend, p),
    }
}

/// Run a probe (a root shake then rest) and report what is wrong.
pub fn diagnose(sim: &mut Sim, frames: usize) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut worst_stretch = 0.0f32; let mut speed_tail = 0.0f32;
    let anchored: Vec<usize> = (0..sim.x.len()).filter(|&i| sim.inv_m[i] == 0.0).collect();
    let rest: Vec<Vec3> = anchored.iter().map(|&i| sim.x[i]).collect();
    for f in 0..frames {
        let sway = if f < frames / 3 { (f as f32 * 0.25).sin() * 0.12 } else { 0.0 };
        for (k, &i) in anchored.iter().enumerate() { sim.set_anchor(i, rest[k] + Vec3::new(sway, 0.0, 0.0)) }
        sim.step(1.0 / 60.0);
        if !sim.finite() { return vec![Issue::NonFinite] }
        worst_stretch = worst_stretch.max(sim.max_stretch());
        if f + 20 >= frames { speed_tail = speed_tail.max(sim.max_speed()) }
    }
    if worst_stretch > 0.08 { issues.push(Issue::Stretch(worst_stretch)) }
    if sim.penetration() > 2e-3 { issues.push(Issue::Penetration(sim.penetration())) }
    if speed_tail > 0.6 { issues.push(Issue::Jitter(speed_tail)) }
    issues
}

/// Fix what `diagnose` found by tightening the solve; returns false when nothing is left to tighten.
pub fn repair(ir: &mut SimulationIR, body: usize, issues: &[Issue]) -> bool {
    let si = ir.solvers.iter().position(|s| s.bodies.contains(&body)).unwrap();
    let mi = ir.bodies[body].material;
    let mut changed = false;
    for i in issues {
        match i {
            Issue::NonFinite | Issue::Stretch(_) => {
                let s = &mut ir.solvers[si];
                if s.substeps < 32 { s.substeps *= 2; changed = true }
                else if s.iterations < 16 { s.iterations *= 2; changed = true }
                let m = &mut ir.materials[mi];
                if m.stretch > 1e-9 { m.stretch *= 0.1; changed = true }
            }
            Issue::Penetration(_) => { let m = &mut ir.materials[mi]; if m.thickness < 0.02 { m.thickness *= 1.5; changed = true } let s = &mut ir.solvers[si]; if s.iterations < 16 { s.iterations *= 2; changed = true } }
            Issue::Jitter(_) => { let m = &mut ir.materials[mi]; if m.damping < 3.0 { m.damping *= 1.5; changed = true } let s = &mut ir.solvers[si]; if s.substeps < 32 { s.substeps *= 2; changed = true } }
        }
    }
    changed
}

#[derive(Debug, Clone)]
pub struct Outcome { pub body: String, pub attempts: u32, pub passed: bool, pub history: Vec<Vec<Issue>> }

/// The whole loop: diagnose → repair → retry per body, within `max_attempts`.
pub fn autotune(ir: &mut SimulationIR, max_attempts: u32) -> Vec<Outcome> {
    let mut out = Vec::new();
    for body in 0..ir.bodies.len() {
        let mut history = Vec::new(); let mut passed = false; let mut attempts = 0;
        while attempts < max_attempts {
            attempts += 1;
            let mut sim = probe_sim(ir, body);
            let issues = diagnose(&mut sim, 240);
            let ok = issues.is_empty();
            history.push(issues.clone());
            if ok { passed = true; break }
            if !repair(ir, body, &issues) { break }
        }
        out.push(Outcome { body: ir.bodies[body].name.clone(), attempts, passed, history });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joints() -> Vec<String> { ["head", "spine_02", "upperarm_L", "thigh_R"].iter().map(|s| s.to_string()).collect() }
    fn wishes() -> Vec<Wish> { vec![
        Wish { name: "silk cape".into(), kind: BodyKind::Cloth, attach: "spine_02".into(), size: [0.5, 0.8] },
        Wish { name: "ponytail hair".into(), kind: BodyKind::Strand, attach: "head".into(), size: [0.3, 0.0] },
    ] }

    #[test]
    fn setup_infers_a_valid_ir_without_asking() {
        let ir = setup("hero", &joints(), &wishes(), 1);
        assert!(ir.validate().is_empty(), "{:?}", ir.validate());
        assert_eq!(ir.materials.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), vec!["silk", "hair"]);
        assert_eq!(ir.colliders.len(), 4);
        assert_eq!(ir.solvers[0].kind, SolverKind::XpbdCloth);
        assert_eq!(ir.solvers[1].kind, SolverKind::XpbdStrand);
        assert_eq!(ir.order().unwrap(), vec![0, 1], "cloth runs before hair");
    }

    #[test]
    fn autotune_makes_the_inferred_setup_stable() {
        let mut ir = setup("hero", &joints(), &wishes(), 1);
        let res = autotune(&mut ir, 6);
        assert!(res.iter().all(|o| o.passed), "{res:?}");
        assert!(ir.validate().is_empty());
    }

    #[test]
    fn a_broken_setup_is_diagnosed_and_repaired() {
        let mut ir = setup("hero", &joints(), &wishes()[..1], 1);
        // sabotage: very soft stretch, one substep, one iteration → visibly stretched sheet
        ir.materials[0].stretch = 5e-3; ir.materials[0].bend = 5e-2;
        ir.solvers[0].substeps = 1; ir.solvers[0].iterations = 1;
        let first = diagnose(&mut probe_sim(&ir, 0), 240);
        assert!(!first.is_empty(), "sabotaged setup must fail its probe");
        let res = autotune(&mut ir, 8);
        assert!(res[0].passed && res[0].attempts > 1, "{:?}", res[0]);
        assert!(ir.solvers[0].substeps > 1 || ir.materials[0].stretch < 5e-3, "repair changed parameters");
    }

    #[test]
    fn material_presets_are_ordered_by_stiffness() {
        assert!(material_for("leather coat").bend < material_for("silk scarf").bend);
        assert!(material_for("leather coat").density > material_for("silk scarf").density);
        assert_eq!(material_for("unknown thing").name, "cotton");
    }
}

