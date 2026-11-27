//! Canonical character data layer (Phase 1). Every later stage — geometry routes,
//! remeshing, rigging, control compilation, motion, dynamics and QA — reads and
//! writes these versioned contracts instead of private structs.
#![allow(dead_code)]
pub mod ids;
pub mod coords;
pub mod graph;
pub mod geometry_bundle;
pub mod rig_program;
pub mod production_graph;
pub mod quality;

/// Bumped on any breaking change to a canonical schema.
pub const SCHEMA_VERSION: u32 = 1;

/// A single, located validation failure. `path` is a JSON-pointer-like locator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub path: String,
    pub message: String,
}

impl Issue {
    pub fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self { path: path.into(), message: message.into() }
    }
}

impl std::fmt::Display for Issue {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

/// Validation never stops at the first problem: QA and repair loops need all of them.
pub type Report = Vec<Issue>;

pub fn finite3(v: &[f32; 3]) -> bool {
    v.iter().all(|c| c.is_finite())
}

#[derive(Debug)]
pub enum LoadError {
    Json(String),
    Version { found: u32, expected: u32 },
    Invalid(Report),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            LoadError::Json(e) => write!(f, "json: {e}"),
            LoadError::Version { found, expected } => write!(f, "schema version {found}, expected {expected}"),
            LoadError::Invalid(r) => {
                write!(f, "{} issue(s)", r.len())?;
                for i in r { write!(f, "; {i}")?; }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests;

/// Checks that a graph, its geometry bundle and its rig program agree with each
/// other: same asset, matching hashes, and every cross-artifact name resolves.
pub fn cross_validate(
    g: &graph::SailorCharacterGraph,
    b: &geometry_bundle::SailorCharacterGeometryBundle,
    rig: &rig_program::SailorRigProgram,
) -> Report {
    use std::collections::BTreeSet;
    let mut r = vec![];
    if g.asset_id != b.asset_id || g.asset_id != rig.asset_id { r.push(Issue::new("/asset_id", "graph, bundle and rig name different assets")); }
    let h = g.content_hash();
    if b.graph_hash.as_ref() != Some(&h) { r.push(Issue::new("/bundle/graph_hash", "bundle was built for a different graph revision")); }
    if rig.graph_hash.as_ref() != Some(&h) { r.push(Issue::new("/rig/graph_hash", "rig was built for a different graph revision")); }
    let morph: BTreeSet<&str> = g.morphology.iter().map(|n| n.id.0.as_str()).collect();
    for (i, p) in b.parts.iter().enumerate() {
        if let Some(m) = &p.morph_node { if !morph.contains(m.as_str()) { r.push(Issue::new(format!("/bundle/parts/{i}/morph_node"), "unknown morphology node")); } }
    }
    let joint_names: BTreeSet<&str> = g.kinematic.iter().map(|j| j.name.as_str()).collect();
    let joint_ids: BTreeSet<&str> = g.kinematic.iter().map(|j| j.id.0.as_str()).collect();
    let rig_joints: BTreeSet<&str> = rig.joints.iter().map(|s| s.as_str()).collect();
    if rig_joints != joint_names { r.push(Issue::new("/rig/joints", "rig joints differ from the kinematic graph")); }
    for (i, s) in b.sockets.iter().enumerate() {
        if let Some(j) = &s.joint { if !joint_ids.contains(j.as_str()) { r.push(Issue::new(format!("/bundle/sockets/{i}/joint"), "unknown joint")); } }
    }
    let labels: BTreeSet<&str> = b.parts.iter().map(|p| p.label.as_str()).collect();
    for (i, d) in g.deformation.iter().enumerate() {
        let part = match &d.kind {
            graph::DeformKind::Skin { geometry_part, .. } | graph::DeformKind::Blendshape { geometry_part, .. }
            | graph::DeformKind::Corrective { geometry_part, .. } | graph::DeformKind::Dynamics { geometry_part, .. } => geometry_part,
        };
        if !labels.contains(part.as_str()) { r.push(Issue::new(format!("/graph/deformation/{i}"), format!("geometry part '{part}' not in bundle"))); }
    }
    for (i, surface) in g.appearance.iter().enumerate() {
        if !labels.contains(surface.geometry_part.as_str()) {
            r.push(Issue::new(format!("/graph/appearance/{i}/geometry_part"), format!("geometry part '{}' not in bundle", surface.geometry_part)));
        }
    }
    for (i, simulation) in g.simulation.iter().enumerate() {
        if !labels.contains(simulation.geometry_part.as_str()) {
            r.push(Issue::new(format!("/graph/simulation/{i}/geometry_part"), format!("geometry part '{}' not in bundle", simulation.geometry_part)));
        }
    }
    if let Some(face) = &b.face_topology {
        if !joint_names.contains(face.anchor_joint.as_str()) {
            r.push(Issue::new("/bundle/face_topology/anchor_joint", "face topology anchor is not a kinematic joint"));
        }
    }
    if let Some(groom) = &b.groom_system {
        if !joint_names.contains(groom.anchor_joint.as_str()) {
            r.push(Issue::new("/bundle/groom_system/anchor_joint", "groom system anchor is not a kinematic joint"));
        }
    }
    for (i, cache) in b.simulation_caches.iter().enumerate() {
        if !g.simulation.iter().any(|node| node.geometry_part == cache.geometry_part && node.solver == cache.solver) {
            r.push(Issue::new(format!("/bundle/simulation_caches/{i}"), "cache has no matching canonical simulation solver binding"));
        }
    }
    let blocks: BTreeSet<&str> = rig.blocks.iter().map(|b| b.name.as_str()).collect();
    for (i, c) in g.control.iter().enumerate() {
        if !blocks.contains(c.rig_block.as_str()) { r.push(Issue::new(format!("/graph/control/{i}/rig_block"), "rig block not in rig program")); }
    }
    r
}
