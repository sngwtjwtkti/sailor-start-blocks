//! Sprint 006 Stage 1 — SailorSimulationIR, graph, solver registry/router and cache keys.
//! Describing a simulation never depends on a particular solver or DCC.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const SIM_SCHEMA: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyKind { Cloth, Strand, Feather, Muscle, Rigid }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SolverKind { XpbdCloth, XpbdStrand, MusclePbd, RigidBasic }

/// Physical material parameters inferred (never guessed at the call site) by autopilot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysMaterial {
    pub name: String,
    /// kg/m² for cloth, kg/m for strands, kg/m³ for volumes.
    pub density: f32,
    /// XPBD compliance (m/N): 0 is rigid, larger is softer.
    pub stretch: f32,
    pub shear: f32,
    pub bend: f32,
    pub damping: f32,
    pub friction: f32,
    pub thickness: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Shape { Sphere { r: f32 }, Capsule { half: f32, r: f32 } }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Collider { pub name: String, pub joint: String, pub shape: Shape, pub offset: [f32; 3] }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimBody {
    pub name: String,
    pub kind: BodyKind,
    pub material: usize,
    /// Joint the body is attached to (root of strands, top edge of cloth, origin of a muscle).
    pub attach: String,
    pub resolution: [u32; 2],
    pub size: [f32; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolverNode { pub id: String, pub kind: SolverKind, pub bodies: Vec<usize>, pub substeps: u32, pub iterations: u32 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationIR {
    pub schema: u32,
    pub name: String,
    pub materials: Vec<PhysMaterial>,
    pub bodies: Vec<SimBody>,
    pub colliders: Vec<Collider>,
    pub solvers: Vec<SolverNode>,
    /// (a, b): solver a must run before solver b (a drives b: body → cloth, cloth → hair...).
    pub edges: Vec<(usize, usize)>,
    pub seed: u64,
}

impl SimulationIR {
    pub fn new(name: &str, seed: u64) -> Self { Self { schema: SIM_SCHEMA, name: name.into(), materials: vec![], bodies: vec![], colliders: vec![], solvers: vec![], edges: vec![], seed } }

    pub fn to_json(&self) -> String { serde_json::to_string(self).expect("IR serialises") }
    pub fn from_json(s: &str) -> Result<Self, String> {
        let ir: SimulationIR = serde_json::from_str(s).map_err(|e| e.to_string())?;
        if ir.schema != SIM_SCHEMA { return Err(format!("unsupported simulation schema {}", ir.schema)) }
        Ok(ir)
    }

    /// Cache key: any change to the described simulation changes the key, nothing else does.
    pub fn cache_key(&self) -> String {
        let mut h = Sha256::new(); h.update(self.to_json().as_bytes());
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Structural validation; returns every problem found.
    pub fn validate(&self) -> Vec<String> {
        let mut e = Vec::new();
        for (i, b) in self.bodies.iter().enumerate() {
            if b.material >= self.materials.len() { e.push(format!("body {i} ({}) references missing material {}", b.name, b.material)) }
            if b.attach.is_empty() { e.push(format!("body {i} ({}) has no attachment joint", b.name)) }
            if b.resolution[0] < 2 { e.push(format!("body {i} ({}) resolution too low", b.name)) }
        }
        for (i, m) in self.materials.iter().enumerate() {
            if !(m.density > 0.0) || m.stretch < 0.0 || m.shear < 0.0 || m.bend < 0.0 || !(0.0..=1.0).contains(&m.friction) || m.damping < 0.0 {
                e.push(format!("material {i} ({}) has an out-of-range parameter", m.name))
            }
        }
        let mut owner = vec![None; self.bodies.len()];
        for (si, s) in self.solvers.iter().enumerate() {
            if s.substeps == 0 || s.iterations == 0 { e.push(format!("solver {} needs substeps and iterations ≥ 1", s.id)) }
            for &b in &s.bodies {
                match owner.get_mut(b) { Some(o) => { if o.replace(si).is_some() { e.push(format!("body {b} is owned by two solvers")) } } None => e.push(format!("solver {} references missing body {b}", s.id)) }
            }
        }
        for (i, o) in owner.iter().enumerate() { if o.is_none() { e.push(format!("body {i} ({}) has no solver", self.bodies[i].name)) } }
        if let Err(c) = self.order() { e.push(c) }
        e
    }

    /// Solver execution order (Kahn). Deterministic: ties break by solver index.
    pub fn order(&self) -> Result<Vec<usize>, String> {
        let n = self.solvers.len();
        let mut indeg = vec![0usize; n];
        for &(a, b) in &self.edges { if a >= n || b >= n { return Err(format!("edge ({a},{b}) references a missing solver")) } indeg[b] += 1 }
        let mut ready: Vec<usize> = (0..n).filter(|&i| indeg[i] == 0).collect();
        let mut out = Vec::new();
        while let Some(&next) = ready.iter().min() {
            ready.retain(|&r| r != next); out.push(next);
            for &(a, b) in &self.edges { if a == next { indeg[b] -= 1; if indeg[b] == 0 { ready.push(b) } } }
        }
        if out.len() == n { Ok(out) } else { Err("solver graph has a dependency cycle".into()) }
    }
}

/// What a solver can do. The router never picks a solver that cannot handle a body.
#[derive(Debug, Clone, PartialEq)]
pub struct SolverCaps { pub kind: SolverKind, pub handles: Vec<BodyKind>, pub max_particles: usize, pub deterministic: bool }

#[derive(Debug, Clone)]
pub struct SolverRegistry { pub caps: Vec<SolverCaps> }

impl Default for SolverRegistry {
    fn default() -> Self {
        Self { caps: vec![
            SolverCaps { kind: SolverKind::XpbdCloth, handles: vec![BodyKind::Cloth], max_particles: 40_000, deterministic: true },
            SolverCaps { kind: SolverKind::XpbdStrand, handles: vec![BodyKind::Strand, BodyKind::Feather], max_particles: 200_000, deterministic: true },
            SolverCaps { kind: SolverKind::MusclePbd, handles: vec![BodyKind::Muscle], max_particles: 50_000, deterministic: true },
            SolverCaps { kind: SolverKind::RigidBasic, handles: vec![BodyKind::Rigid], max_particles: 10_000, deterministic: true },
        ] }
    }
}

impl SolverRegistry {
    /// Pick a solver for a body; `Err` explains why none fits (never a silent fallback).
    pub fn route(&self, b: &SimBody, require_deterministic: bool) -> Result<SolverKind, String> {
        let particles = (b.resolution[0] as usize) * (b.resolution[1].max(1) as usize);
        let fits: Vec<&SolverCaps> = self.caps.iter().filter(|c| c.handles.contains(&b.kind)).collect();
        if fits.is_empty() { return Err(format!("no registered solver handles {:?}", b.kind)) }
        fits.iter().find(|c| particles <= c.max_particles && (c.deterministic || !require_deterministic)).map(|c| c.kind)
            .ok_or_else(|| format!("{particles} particles exceed every solver for {:?}", b.kind))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn sample() -> SimulationIR {
        let mut ir = SimulationIR::new("hero", 7);
        ir.materials.push(PhysMaterial { name: "silk".into(), density: 0.1, stretch: 1e-7, shear: 1e-6, bend: 5e-3, damping: 0.5, friction: 0.3, thickness: 0.004 });
        ir.bodies.push(SimBody { name: "cape".into(), kind: BodyKind::Cloth, material: 0, attach: "neck".into(), resolution: [12, 16], size: [0.5, 0.8] });
        ir.bodies.push(SimBody { name: "ponytail".into(), kind: BodyKind::Strand, material: 0, attach: "head".into(), resolution: [10, 1], size: [0.3, 0.0] });
        ir.solvers.push(SolverNode { id: "cloth".into(), kind: SolverKind::XpbdCloth, bodies: vec![0], substeps: 4, iterations: 4 });
        ir.solvers.push(SolverNode { id: "hair".into(), kind: SolverKind::XpbdStrand, bodies: vec![1], substeps: 4, iterations: 4 });
        ir.edges.push((0, 1));
        ir
    }

    #[test]
    fn valid_ir_round_trips_and_keys_are_stable() {
        let ir = sample();
        assert!(ir.validate().is_empty(), "{:?}", ir.validate());
        let back = SimulationIR::from_json(&ir.to_json()).unwrap();
        assert_eq!(ir, back);
        assert_eq!(ir.cache_key(), back.cache_key());
        let mut changed = ir.clone(); changed.materials[0].bend *= 2.0;
        assert_ne!(ir.cache_key(), changed.cache_key(), "any parameter change invalidates the cache");
    }

    #[test]
    fn validation_reports_every_structural_problem() {
        let mut ir = sample();
        ir.bodies[0].material = 9;
        ir.solvers[1].bodies.push(0);
        ir.edges.push((1, 0));
        let errs = ir.validate().join(" | ");
        assert!(errs.contains("missing material") && errs.contains("two solvers") && errs.contains("cycle"), "{errs}");
    }

    #[test]
    fn solver_order_respects_edges_deterministically() {
        let mut ir = sample(); ir.edges.clear(); ir.edges.push((1, 0));
        assert_eq!(ir.order().unwrap(), vec![1, 0]);
    }

    #[test]
    fn router_matches_capabilities_and_refuses_misfits() {
        let reg = SolverRegistry::default(); let ir = sample();
        assert_eq!(reg.route(&ir.bodies[0], true).unwrap(), SolverKind::XpbdCloth);
        assert_eq!(reg.route(&ir.bodies[1], true).unwrap(), SolverKind::XpbdStrand);
        let mut huge = ir.bodies[0].clone(); huge.resolution = [300, 300];
        assert!(reg.route(&huge, true).is_err());
        assert!(SolverRegistry { caps: vec![] }.route(&ir.bodies[0], true).is_err());
    }
}
