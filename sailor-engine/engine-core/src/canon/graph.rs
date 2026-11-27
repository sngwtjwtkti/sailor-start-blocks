//! `SailorCharacterGraph`: seven typed authoring domains (morphology, kinematic,
//! deformation, control, motion, appearance and simulation), with rig-checked references.
//! Morphology-neutral: humans, quadrupeds, wings, mechs and serpents use the
//! same node kinds; nothing here assumes a fixed template.
use super::coords::{CoordinateSystem, Transform};
use super::ids::{content_hash, ContentHash, NodeId};
use super::{finite3, Issue, LoadError, Report, SCHEMA_VERSION};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain { Morphology, Kinematic, Deformation, Control, Motion }

/// A reference that states which subgraph it points into, so a dangling or
/// cross-wired link is a validation error rather than a runtime surprise.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NodeRef { pub domain: Domain, pub id: NodeId }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side { Center, Left, Right }

// ---------- morphology ----------
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MorphNode {
    pub id: NodeId,
    pub name: String,
    pub parent: Option<NodeId>,
    /// Open vocabulary (e.g. "head", "wing", "tail", "wheel", "eye"): no fixed body plan.
    pub part: String,
    pub side: Side,
    /// Mirror partner for symmetric parts.
    pub mirror: Option<NodeId>,
    pub tags: BTreeSet<String>,
    /// Named proportions in metres or ratios (length, girth, …).
    pub proportions: BTreeMap<String, f32>,
}

// ---------- kinematic ----------
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JointKind { Fixed, Hinge, Ball, Slider, Universal, Spline, Free }

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Dof { pub axis: [f32; 3], pub min: f32, pub max: f32, pub rest: f32 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub id: NodeId,
    pub name: String,
    pub parent: Option<NodeId>,
    pub kind: JointKind,
    pub rest: Transform,
    pub dofs: Vec<Dof>,
    /// Morphology parts this joint articulates.
    pub drives: Vec<NodeRef>,
}

/// Extra constraints that close kinematic loops (pistons, four-bar linkages, hands on a rifle).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoopClosure { pub id: NodeId, pub a: NodeId, pub b: NodeId, pub offset: Transform }

// ---------- deformation ----------
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DeformKind {
    /// Skin binding of a geometry part to joints.
    Skin { geometry_part: String, influences: Vec<NodeRef>, dual_quaternion: bool, max_influences: u8 },
    /// Additive shape target (FACS, correctives); `channel` names it.
    Blendshape { geometry_part: String, channel: String },
    /// Shape driven by a joint pose (pose-space corrective).
    Corrective { geometry_part: String, driver: NodeRef, channel: String },
    /// Secondary dynamics region (jiggle, cloth, hair) attached to joints.
    Dynamics { geometry_part: String, solver: String, anchors: Vec<NodeRef> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeformNode { pub id: NodeId, pub name: String, pub kind: DeformKind }

// ---------- control ----------
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControlNode {
    pub id: NodeId,
    pub name: String,
    /// Points to the `SailorRigProgram` block that implements this control.
    pub rig_block: String,
    pub targets: Vec<NodeRef>,
}

// ---------- motion ----------
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionNode {
    pub id: NodeId,
    pub name: String,
    pub duration_s: f32,
    pub looping: bool,
    /// Ordered intent phases, e.g. anticipation → takeoff → flight → landing.
    pub phases: Vec<MotionPhase>,
    pub drives: Vec<NodeRef>,
    pub tags: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionPhase { pub name: String, pub start_s: f32, pub end_s: f32 }

// ---------- graph ----------
/// Material/shader assignment for one semantic geometry part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SurfaceNode {
    pub id: NodeId,
    pub name: String,
    pub geometry_part: String,
    pub material: String,
    pub shader: String,
    #[serde(default)]
    pub parameters: BTreeMap<String, f32>,
}

/// A simulation subsystem attached to semantic geometry and rig anchors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationNode {
    pub id: NodeId,
    pub name: String,
    pub geometry_part: String,
    pub solver: String,
    pub anchors: Vec<NodeRef>,
    #[serde(default)]
    pub parameters: BTreeMap<String, f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Provenance { pub generator: String, pub route: String, pub seed: u64, pub notes: Vec<String> }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SailorCharacterGraph {
    pub schema_version: u32,
    pub asset_id: String,
    pub name: String,
    pub coordinates: CoordinateSystem,
    pub provenance: Provenance,
    pub morphology: Vec<MorphNode>,
    pub kinematic: Vec<Joint>,
    pub loops: Vec<LoopClosure>,
    pub deformation: Vec<DeformNode>,
    pub control: Vec<ControlNode>,
    pub motion: Vec<MotionNode>,
    /// Appearance/surface authoring domain, additive and backward-compatible.
    #[serde(default)]
    pub appearance: Vec<SurfaceNode>,
    /// Simulation/cache authoring domain, additive and backward-compatible.
    #[serde(default)]
    pub simulation: Vec<SimulationNode>,
}

impl SailorCharacterGraph {
    pub fn new(asset_id: &str, name: &str, provenance: Provenance) -> Self {
        Self {
            schema_version: SCHEMA_VERSION, asset_id: asset_id.into(), name: name.into(),
            coordinates: CoordinateSystem::SAILOR, provenance,
            morphology: vec![], kinematic: vec![], loops: vec![], deformation: vec![], control: vec![], motion: vec![],
            appearance: vec![], simulation: vec![],
        }
    }

    pub fn id(&self, domain: Domain, path: &str) -> NodeId {
        NodeId::derive(&self.asset_id, &format!("{domain:?}/{path}"))
    }

    pub fn content_hash(&self) -> ContentHash { content_hash(self) }

    pub fn appearance_hash(&self) -> ContentHash { content_hash(&self.appearance) }
    pub fn simulation_hash(&self) -> ContentHash { content_hash(&self.simulation) }

    /// Hash of one subgraph, so stages can tell exactly what changed.
    pub fn domain_hash(&self, d: Domain) -> ContentHash {
        match d {
            Domain::Morphology => content_hash(&self.morphology),
            Domain::Kinematic => content_hash(&(&self.kinematic, &self.loops)),
            Domain::Deformation => content_hash(&self.deformation),
            Domain::Control => content_hash(&self.control),
            Domain::Motion => content_hash(&self.motion),
        }
    }

    fn ids_of(&self, d: Domain) -> BTreeSet<&NodeId> {
        match d {
            Domain::Morphology => self.morphology.iter().map(|n| &n.id).collect(),
            Domain::Kinematic => self.kinematic.iter().map(|n| &n.id).collect(),
            Domain::Deformation => self.deformation.iter().map(|n| &n.id).collect(),
            Domain::Control => self.control.iter().map(|n| &n.id).collect(),
            Domain::Motion => self.motion.iter().map(|n| &n.id).collect(),
        }
    }

    pub fn validate(&self) -> Report {
        let mut r = vec![];
        if self.schema_version != SCHEMA_VERSION { r.push(Issue::new("/schema_version", "unsupported schema version")); }
        if self.asset_id.trim().is_empty() { r.push(Issue::new("/asset_id", "asset id is empty")); }
        r.extend(self.coordinates.validate("/coordinates"));

        // Unique, well-formed ids across the whole graph.
        let mut seen = BTreeSet::new();
        let all: Vec<(String, &NodeId)> = self.morphology.iter().enumerate().map(|(i, n)| (format!("/morphology/{i}"), &n.id))
            .chain(self.kinematic.iter().enumerate().map(|(i, n)| (format!("/kinematic/{i}"), &n.id)))
            .chain(self.loops.iter().enumerate().map(|(i, n)| (format!("/loops/{i}"), &n.id)))
            .chain(self.deformation.iter().enumerate().map(|(i, n)| (format!("/deformation/{i}"), &n.id)))
            .chain(self.control.iter().enumerate().map(|(i, n)| (format!("/control/{i}"), &n.id)))
            .chain(self.motion.iter().enumerate().map(|(i, n)| (format!("/motion/{i}"), &n.id)))
            .chain(self.appearance.iter().enumerate().map(|(i, n)| (format!("/appearance/{i}"), &n.id)))
            .chain(self.simulation.iter().enumerate().map(|(i, n)| (format!("/simulation/{i}"), &n.id)))
            .collect();
        for (p, id) in &all {
            if !id.is_well_formed() { r.push(Issue::new(format!("{p}/id"), "malformed node id")); }
            if !seen.insert(*id) { r.push(Issue::new(format!("{p}/id"), "duplicate node id")); }
        }

        let check_ref = |r: &mut Report, p: String, nr: &NodeRef, allowed: &[Domain]| {
            if !allowed.contains(&nr.domain) { r.push(Issue::new(p.clone(), format!("reference into {:?} not allowed here", nr.domain))); }
            if !self.ids_of(nr.domain).contains(&nr.id) { r.push(Issue::new(p, "dangling reference")); }
        };

        // Morphology tree + mirrors.
        let morph: BTreeMap<&NodeId, &MorphNode> = self.morphology.iter().map(|n| (&n.id, n)).collect();
        for (i, n) in self.morphology.iter().enumerate() {
            let p = format!("/morphology/{i}");
            if let Some(pa) = &n.parent { if !morph.contains_key(pa) { r.push(Issue::new(format!("{p}/parent"), "unknown parent")); } }
            if let Some(m) = &n.mirror {
                match morph.get(m) {
                    None => r.push(Issue::new(format!("{p}/mirror"), "unknown mirror partner")),
                    Some(o) => {
                        if o.mirror.as_ref() != Some(&n.id) { r.push(Issue::new(format!("{p}/mirror"), "mirror is not reciprocal")); }
                        if n.side == Side::Center || o.side == n.side { r.push(Issue::new(format!("{p}/side"), "mirrored parts need opposite sides")); }
                    }
                }
            }
            if n.proportions.values().any(|v| !v.is_finite()) { r.push(Issue::new(format!("{p}/proportions"), "non-finite proportion")); }
        }
        r.extend(tree_cycles("/morphology", self.morphology.iter().map(|n| (&n.id, n.parent.as_ref()))));

        // Kinematic tree, DOFs and drives.
        let joints: BTreeMap<&NodeId, &Joint> = self.kinematic.iter().map(|j| (&j.id, j)).collect();
        for (i, j) in self.kinematic.iter().enumerate() {
            let p = format!("/kinematic/{i}");
            if let Some(pa) = &j.parent { if !joints.contains_key(pa) { r.push(Issue::new(format!("{p}/parent"), "unknown parent joint")); } }
            r.extend(j.rest.validate(&format!("{p}/rest")));
            let want = match j.kind { JointKind::Fixed => Some(0), JointKind::Hinge | JointKind::Slider => Some(1), JointKind::Universal => Some(2), JointKind::Ball => Some(3), JointKind::Free => Some(6), JointKind::Spline => None };
            if let Some(w) = want { if j.dofs.len() != w { r.push(Issue::new(format!("{p}/dofs"), format!("{:?} joint needs {w} dof(s), has {}", j.kind, j.dofs.len()))); } }
            for (k, d) in j.dofs.iter().enumerate() {
                let dp = format!("{p}/dofs/{k}");
                if !finite3(&d.axis) || !(d.min.is_finite() && d.max.is_finite() && d.rest.is_finite()) { r.push(Issue::new(dp, "non-finite dof")); continue; }
                let n = d.axis.iter().map(|c| c * c).sum::<f32>().sqrt();
                if (n - 1.0).abs() > 1e-3 { r.push(Issue::new(dp.clone(), "dof axis must be unit length")); }
                if d.min > d.max { r.push(Issue::new(dp.clone(), "dof min exceeds max")); }
                if d.rest < d.min || d.rest > d.max { r.push(Issue::new(dp, "rest outside limits")); }
            }
            for (k, d) in j.drives.iter().enumerate() { check_ref(&mut r, format!("{p}/drives/{k}"), d, &[Domain::Morphology]); }
        }
        r.extend(tree_cycles("/kinematic", self.kinematic.iter().map(|j| (&j.id, j.parent.as_ref()))));
        for (i, l) in self.loops.iter().enumerate() {
            let p = format!("/loops/{i}");
            if !joints.contains_key(&l.a) || !joints.contains_key(&l.b) { r.push(Issue::new(p.clone(), "loop closure names unknown joints")); }
            if l.a == l.b { r.push(Issue::new(p.clone(), "loop closure joins a joint to itself")); }
            r.extend(l.offset.validate(&format!("{p}/offset")));
        }

        // Deformation.
        for (i, d) in self.deformation.iter().enumerate() {
            let p = format!("/deformation/{i}");
            let part = match &d.kind {
                DeformKind::Skin { geometry_part, influences, max_influences, .. } => {
                    if influences.is_empty() { r.push(Issue::new(format!("{p}/influences"), "skin needs at least one joint")); }
                    if *max_influences == 0 || *max_influences > 8 { r.push(Issue::new(format!("{p}/max_influences"), "max influences must be 1..=8")); }
                    for (k, x) in influences.iter().enumerate() { check_ref(&mut r, format!("{p}/influences/{k}"), x, &[Domain::Kinematic]); }
                    geometry_part
                }
                DeformKind::Blendshape { geometry_part, channel } => {
                    if channel.is_empty() { r.push(Issue::new(format!("{p}/channel"), "blendshape channel is empty")); }
                    geometry_part
                }
                DeformKind::Corrective { geometry_part, driver, channel } => {
                    if channel.is_empty() { r.push(Issue::new(format!("{p}/channel"), "corrective channel is empty")); }
                    check_ref(&mut r, format!("{p}/driver"), driver, &[Domain::Kinematic, Domain::Control]);
                    geometry_part
                }
                DeformKind::Dynamics { geometry_part, solver, anchors } => {
                    if solver.is_empty() { r.push(Issue::new(format!("{p}/solver"), "dynamics solver is empty")); }
                    for (k, x) in anchors.iter().enumerate() { check_ref(&mut r, format!("{p}/anchors/{k}"), x, &[Domain::Kinematic]); }
                    geometry_part
                }
            };
            if part.is_empty() { r.push(Issue::new(format!("{p}/geometry_part"), "geometry part is empty")); }
        }

        for (i, c) in self.control.iter().enumerate() {
            let p = format!("/control/{i}");
            if c.rig_block.is_empty() { r.push(Issue::new(format!("{p}/rig_block"), "control has no rig block")); }
            if c.targets.is_empty() { r.push(Issue::new(format!("{p}/targets"), "control drives nothing")); }
            for (k, x) in c.targets.iter().enumerate() { check_ref(&mut r, format!("{p}/targets/{k}"), x, &[Domain::Kinematic, Domain::Deformation]); }
        }

        for (i, m) in self.motion.iter().enumerate() {
            let p = format!("/motion/{i}");
            if !(m.duration_s.is_finite() && m.duration_s > 0.0) { r.push(Issue::new(format!("{p}/duration_s"), "duration must be positive")); }
            let mut last = 0.0f32;
            for (k, ph) in m.phases.iter().enumerate() {
                let pp = format!("{p}/phases/{k}");
                if !(ph.start_s <= ph.end_s) || ph.start_s < last - 1e-6 || ph.end_s > m.duration_s + 1e-6 { r.push(Issue::new(pp, "phases must be ordered and inside the clip")); }
                last = ph.end_s;
            }
            for (k, x) in m.drives.iter().enumerate() { check_ref(&mut r, format!("{p}/drives/{k}"), x, &[Domain::Control, Domain::Kinematic, Domain::Deformation]); }
        }
        // Appearance is a first-class authoring domain, not just a renderer material index.
        for (i, surface) in self.appearance.iter().enumerate() {
            let p = format!("/appearance/{i}");
            if surface.name.trim().is_empty() || surface.geometry_part.trim().is_empty()
                || surface.material.trim().is_empty() || surface.shader.trim().is_empty() {
                r.push(Issue::new(p.clone(), "surface name, geometry part, material and shader are required"));
            }
            if surface.parameters.values().any(|v| !v.is_finite()) {
                r.push(Issue::new(format!("{p}/parameters"), "surface parameters must be finite"));
            }
        }

        // Simulation is represented independently from deformation so solver configuration,
        // anchors and future cache references can evolve without overloading skin bindings.
        for (i, simulation) in self.simulation.iter().enumerate() {
            let p = format!("/simulation/{i}");
            if simulation.name.trim().is_empty() || simulation.geometry_part.trim().is_empty()
                || simulation.solver.trim().is_empty() {
                r.push(Issue::new(p.clone(), "simulation name, geometry part and solver are required"));
            }
            if simulation.parameters.values().any(|v| !v.is_finite()) {
                r.push(Issue::new(format!("{p}/parameters"), "simulation parameters must be finite"));
            }
            for (k, anchor) in simulation.anchors.iter().enumerate() {
                check_ref(&mut r, format!("{p}/anchors/{k}"), anchor, &[Domain::Kinematic]);
            }
        }
        r
    }

    pub fn to_json(&self) -> String { serde_json::to_string_pretty(self).expect("graph json") }

    pub fn from_json(s: &str) -> Result<Self, LoadError> {
        let v: serde_json::Value = serde_json::from_str(s).map_err(|e| LoadError::Json(e.to_string()))?;
        let found = v.get("schema_version").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        if found != SCHEMA_VERSION { return Err(LoadError::Version { found, expected: SCHEMA_VERSION }); }
        let g: Self = serde_json::from_value(v).map_err(|e| LoadError::Json(e.to_string()))?;
        let r = g.validate();
        if r.is_empty() { Ok(g) } else { Err(LoadError::Invalid(r)) }
    }

    /// Joints ordered parents-before-children (stable by declaration order).
    pub fn joint_order(&self) -> Option<Vec<usize>> {
        let idx: BTreeMap<&NodeId, usize> = self.kinematic.iter().enumerate().map(|(i, j)| (&j.id, i)).collect();
        let mut out = vec![]; let mut placed = vec![false; self.kinematic.len()];
        while out.len() < self.kinematic.len() {
            let before = out.len();
            for (i, j) in self.kinematic.iter().enumerate() {
                if placed[i] { continue; }
                let ok = match &j.parent { None => true, Some(p) => idx.get(p).map(|&pi| placed[pi]).unwrap_or(true) };
                if ok { placed[i] = true; out.push(i); }
            }
            if out.len() == before { return None; }
        }
        Some(out)
    }
}

fn tree_cycles<'a>(base: &str, items: impl Iterator<Item = (&'a NodeId, Option<&'a NodeId>)>) -> Report {
    let parent: BTreeMap<&NodeId, Option<&NodeId>> = items.collect();
    let mut r = vec![];
    for (&start, _) in &parent {
        let mut cur = start; let mut steps = 0;
        while let Some(Some(p)) = parent.get(cur) {
            if *p == start || steps > parent.len() { r.push(Issue::new(base, format!("parent cycle through {}", start.0))); break; }
            cur = p; steps += 1;
        }
    }
    r
}
