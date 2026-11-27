//! `SailorRigProgram`: declarative rig IR. Modular blocks declare controls and
//! the joints they drive; solvers form an explicit DAG evaluated in a single
//! deterministic topological order. Later phases compile this to Godot, glTF,
//! USD and Blender; nothing here is runtime-specific.
use super::ids::{content_hash, ContentHash};
use super::{Issue, LoadError, Report, SCHEMA_VERSION};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BlockKind {
    LimbIkFk { chain: Vec<String>, pole: String },
    SplineSpine { chain: Vec<String> },
    FootRoll { ankle: String, toe: String, heel_pivot: [f32; 3], banking: bool },
    LookAt { joints: Vec<String> },
    FingerCurl { chains: Vec<Vec<String>> },
    TailWave { chain: Vec<String> },
    WingFold { chain: Vec<String> },
    Mechanical { joints: Vec<String> },
    FaceChannels { channels: Vec<String> },
    Root { joint: String },
}

impl BlockKind {
    pub fn joints(&self) -> Vec<&String> {
        match self {
            BlockKind::LimbIkFk { chain, .. } | BlockKind::SplineSpine { chain } | BlockKind::TailWave { chain } | BlockKind::WingFold { chain } => chain.iter().collect(),
            BlockKind::FootRoll { ankle, toe, .. } => vec![ankle, toe],
            BlockKind::LookAt { joints } | BlockKind::Mechanical { joints } => joints.iter().collect(),
            BlockKind::FingerCurl { chains } => chains.iter().flatten().collect(),
            BlockKind::FaceChannels { .. } => vec![],
            BlockKind::Root { joint } => vec![joint],
        }
    }
    fn min_chain(&self) -> usize {
        match self { BlockKind::LimbIkFk { .. } => 3, BlockKind::SplineSpine { .. } | BlockKind::TailWave { .. } | BlockKind::WingFold { .. } => 2, _ => 1 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelRange { Unit, Signed, Angle, Free }

impl ChannelRange {
    pub fn bounds(&self) -> (f32, f32) {
        match self { ChannelRange::Unit => (0.0, 1.0), ChannelRange::Signed => (-1.0, 1.0), ChannelRange::Angle => (-std::f32::consts::PI, std::f32::consts::PI), ChannelRange::Free => (f32::NEG_INFINITY, f32::INFINITY) }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Channel { pub name: String, pub range: ChannelRange, pub default: f32 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block { pub name: String, pub kind: BlockKind, pub channels: Vec<Channel> }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SolverKind { Fk, TwoBoneIk, Fabrik, SplineIk, LookAt, Spring, ClosedLoop, Driver, Blendshape }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Solver {
    pub name: String,
    pub kind: SolverKind,
    pub block: String,
    /// Inputs as "block.channel" or "solver:<name>" (outputs of another solver).
    pub inputs: Vec<String>,
    /// Joints or channels this solver writes.
    pub outputs: Vec<String>,
    #[serde(default)] pub params: BTreeMap<String, f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SailorRigProgram {
    pub schema_version: u32,
    pub asset_id: String,
    pub graph_hash: Option<ContentHash>,
    /// Joint names available to blocks (from the kinematic graph).
    pub joints: Vec<String>,
    pub blocks: Vec<Block>,
    pub solvers: Vec<Solver>,
}

impl SailorRigProgram {
    pub fn new(asset_id: &str, joints: Vec<String>) -> Self {
        Self { schema_version: SCHEMA_VERSION, asset_id: asset_id.into(), graph_hash: None, joints, blocks: vec![], solvers: vec![] }
    }

    pub fn content_hash(&self) -> ContentHash { content_hash(self) }

    /// Solver dependencies: explicit `solver:` inputs, plus write-before-read on shared outputs.
    fn edges(&self) -> Vec<BTreeSet<usize>> {
        let idx: BTreeMap<&str, usize> = self.solvers.iter().enumerate().map(|(i, s)| (s.name.as_str(), i)).collect();
        let mut deps = vec![BTreeSet::new(); self.solvers.len()];
        let mut writer: BTreeMap<&str, usize> = BTreeMap::new();
        for (i, s) in self.solvers.iter().enumerate() {
            for inp in &s.inputs {
                if let Some(n) = inp.strip_prefix("solver:") { if let Some(&j) = idx.get(n) { deps[i].insert(j); } }
                else if let Some(&w) = writer.get(inp.as_str()) { if w != i { deps[i].insert(w); } }
            }
            for o in &s.outputs { writer.insert(o.as_str(), i); }
        }
        deps
    }

    /// Deterministic execution order (Kahn's algorithm, ties broken by declaration order).
    /// `Err` lists the solvers that sit on a cycle.
    pub fn execution_order(&self) -> Result<Vec<usize>, Vec<String>> {
        let deps = self.edges();
        let mut indeg: Vec<usize> = deps.iter().map(|d| d.len()).collect();
        let mut users = vec![vec![]; deps.len()];
        for (i, d) in deps.iter().enumerate() { for &j in d { users[j].push(i); } }
        let mut ready: BTreeSet<usize> = (0..deps.len()).filter(|&i| indeg[i] == 0).collect();
        let mut out = vec![];
        while let Some(&i) = ready.iter().next() {
            ready.remove(&i); out.push(i);
            for &u in &users[i] { indeg[u] -= 1; if indeg[u] == 0 { ready.insert(u); } }
        }
        if out.len() == deps.len() { Ok(out) } else {
            Err((0..deps.len()).filter(|i| !out.contains(i)).map(|i| self.solvers[i].name.clone()).collect())
        }
    }

    pub fn validate(&self) -> Report {
        let mut r = vec![];
        if self.schema_version != SCHEMA_VERSION { r.push(Issue::new("/schema_version", "unsupported schema version")); }
        let joints: BTreeSet<&String> = self.joints.iter().collect();
        if joints.len() != self.joints.len() { r.push(Issue::new("/joints", "duplicate joint names")); }
        let mut blocks: BTreeMap<&str, &Block> = BTreeMap::new();
        let mut owned: BTreeMap<&String, &str> = BTreeMap::new();
        for (i, b) in self.blocks.iter().enumerate() {
            let p = format!("/blocks/{i}");
            if b.name.is_empty() || blocks.insert(b.name.as_str(), b).is_some() { r.push(Issue::new(format!("{p}/name"), "block names must be unique and non-empty")); }
            let js = b.kind.joints();
            if !matches!(b.kind, BlockKind::FaceChannels { .. } | BlockKind::FingerCurl { .. }) && js.len() < b.kind.min_chain() { r.push(Issue::new(format!("{p}/kind"), "chain too short for this block")); }
            if let BlockKind::FaceChannels { channels } = &b.kind { if channels.is_empty() { r.push(Issue::new(format!("{p}/kind"), "face block has no channels")); } }
            for j in js {
                if !joints.contains(j) { r.push(Issue::new(format!("{p}/kind"), format!("unknown joint '{j}'"))); }
                if !matches!(b.kind, BlockKind::LookAt { .. }) {
                    if let Some(o) = owned.insert(j, b.name.as_str()) { if o != b.name { r.push(Issue::new(format!("{p}/kind"), format!("joint '{j}' already owned by block '{o}'"))); } }
                }
            }
            if let BlockKind::LimbIkFk { pole, chain } = &b.kind { if pole.is_empty() || chain.contains(pole) { r.push(Issue::new(format!("{p}/kind/pole"), "pole target must be a separate control")); } }
            let mut cn = BTreeSet::new();
            for (k, c) in b.channels.iter().enumerate() {
                let (lo, hi) = c.range.bounds();
                if c.name.is_empty() || !cn.insert(&c.name) { r.push(Issue::new(format!("{p}/channels/{k}"), "channel names must be unique")); }
                if !c.default.is_finite() || c.default < lo || c.default > hi { r.push(Issue::new(format!("{p}/channels/{k}"), "default outside channel range")); }
            }
        }
        let solver_names: BTreeSet<&str> = self.solvers.iter().map(|s| s.name.as_str()).collect();
        if solver_names.len() != self.solvers.len() { r.push(Issue::new("/solvers", "duplicate solver names")); }
        for (i, s) in self.solvers.iter().enumerate() {
            let p = format!("/solvers/{i}");
            if !blocks.contains_key(s.block.as_str()) { r.push(Issue::new(format!("{p}/block"), "unknown block")); }
            if s.outputs.is_empty() { r.push(Issue::new(format!("{p}/outputs"), "solver writes nothing")); }
            for inp in &s.inputs {
                if let Some(n) = inp.strip_prefix("solver:") {
                    if !solver_names.contains(n) { r.push(Issue::new(format!("{p}/inputs"), format!("unknown solver '{n}'"))); }
                } else if let Some((b, c)) = inp.split_once('.') {
                    if !blocks.get(b).map(|bl| bl.channels.iter().any(|x| x.name == c)).unwrap_or(false) { r.push(Issue::new(format!("{p}/inputs"), format!("unknown channel '{inp}'"))); }
                } else if !joints.contains(inp) {
                    r.push(Issue::new(format!("{p}/inputs"), format!("unknown input '{inp}'")));
                }
            }
            for o in &s.outputs {
                let is_joint = joints.contains(o);
                let is_chan = o.split_once('.').map(|(b, c)| blocks.get(b).map(|bl| bl.channels.iter().any(|x| x.name == c)).unwrap_or(false)).unwrap_or(false);
                if !is_joint && !is_chan { r.push(Issue::new(format!("{p}/outputs"), format!("unknown output '{o}'"))); }
            }
            if s.params.values().any(|v| !v.is_finite()) { r.push(Issue::new(format!("{p}/params"), "non-finite parameter")); }
        }
        if let Err(cyc) = self.execution_order() { r.push(Issue::new("/solvers", format!("dependency cycle: {}", cyc.join(", ")))); }
        r
    }

    pub fn to_json(&self) -> String { serde_json::to_string_pretty(self).expect("rig json") }

    pub fn from_json(s: &str) -> Result<Self, LoadError> {
        let v: serde_json::Value = serde_json::from_str(s).map_err(|e| LoadError::Json(e.to_string()))?;
        let found = v.get("schema_version").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        if found != SCHEMA_VERSION { return Err(LoadError::Version { found, expected: SCHEMA_VERSION }); }
        let p: Self = serde_json::from_value(v).map_err(|e| LoadError::Json(e.to_string()))?;
        let r = p.validate();
        if r.is_empty() { Ok(p) } else { Err(LoadError::Invalid(r)) }
    }
}
