//! Canonical character data layer (Phase 1). Every later stage — geometry routes,
//! remeshing, rigging, control compilation, motion, dynamics and QA — reads and
//! writes these versioned contracts instead of private structs.
#![allow(dead_code)]
pub mod ids;
pub mod coords;
pub mod graph;
pub mod geometry_bundle;
pub mod articulation;
pub mod rig_program;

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
    let blocks: BTreeSet<&str> = rig.blocks.iter().map(|b| b.name.as_str()).collect();
    for (i, c) in g.control.iter().enumerate() {
        if !blocks.contains(c.rig_block.as_str()) { r.push(Issue::new(format!("/graph/control/{i}/rig_block"), "rig block not in rig program")); }
    }
    if let Some(ir) = &b.articulation_ir {
        if ir.asset_id != g.asset_id { r.push(Issue::new("/articulation_ir/asset_id", "articulation IR asset differs from character graph")); }
        if ir.graph_hash.as_ref() != Some(&h) { r.push(Issue::new("/articulation_ir/graph_hash", "articulation IR targets a different graph revision")); }
        let mut geometry_without_ir = b.clone();
        geometry_without_ir.articulation_ir = None;
        let expected_geometry_hash = geometry_without_ir.content_hash();
        if ir.geometry_hash.as_ref() != Some(&expected_geometry_hash) {
            r.push(Issue::new("/articulation_ir/geometry_hash", "articulation IR targets a different geometry revision"));
        }
        if ir.inference.input_graph_hash.as_ref() != ir.graph_hash.as_ref()
            || ir.inference.input_geometry_hash.as_ref() != ir.geometry_hash.as_ref() {
            r.push(Issue::new("/articulation_ir/inference", "inference provenance hashes differ from the articulation source revisions"));
        }
        if ir.mesh_inference.source_geometry_hash.as_ref() != Some(&expected_geometry_hash) {
            r.push(Issue::new("/articulation_ir/mesh_inference/source_geometry_hash", "mesh inference was not derived from the current geometry revision"));
        }
        for (region_index, region) in ir.mesh_inference.regions.iter().enumerate() {
            if !labels.contains(region.geometry_part.as_str()) && !region.geometry_part.starts_with("unlabelled_part_") {
                r.push(Issue::new(format!("/articulation_ir/mesh_inference/regions/{region_index}/geometry_part"), "mesh inference references an unknown geometry part"));
            }
        }
        let graph_joint_names: BTreeSet<&str> = g.kinematic.iter().map(|joint| joint.name.as_str()).collect();
        let ir_joint_names: BTreeSet<&str> = ir.joints.iter().map(|joint| joint.name.as_str()).collect();
        if graph_joint_names != ir_joint_names {
            r.push(Issue::new("/articulation_ir/joints", "universal articulation joints differ from the canonical character graph"));
        }
        let structures: BTreeSet<&str> = ir.bodies.iter().map(|body| body.structure_id.as_str()).collect();
        for (i, system) in ir.continuum_systems.iter().enumerate() {
            for part in &system.geometry_ids {
                if !labels.contains(part.as_str()) {
                    r.push(Issue::new(format!("/articulation_ir/continuum_systems/{i}/geometry_ids"), format!("unknown geometry part '{part}'")));
                }
            }
        }
        for (system_index, system) in ir.continuum_systems.iter().enumerate() {
            let Some(volume) = &system.volume_mesh else { continue };
            let mut expected_skin = BTreeSet::new();
            for binding in &ir.geometry_bindings {
                if system.geometry_ids.iter().any(|part| part == &binding.geometry_part) {
                    expected_skin.extend(binding.vertex_indices.iter().copied());
                }
            }
            let actual_skin: BTreeSet<u32> = volume.skin_vertex_indices.iter().copied().collect();
            if actual_skin != expected_skin {
                r.push(Issue::new(
                    format!("/articulation_ir/continuum_systems/{system_index}/volume_mesh/skin_vertex_indices"),
                    "FEM skin mapping differs from the semantic geometry binding vertex set"
                ));
            }
            if let Some(mesh) = &b.mesh {
                for (skin_index, &global_index) in volume.skin_vertex_indices.iter().enumerate() {
                    if let Some(source) = mesh.positions.get(global_index as usize) {
                        if let Some(skin) = volume.skin_vertices.get(skin_index) {
                            let error = (glam::Vec3::from(*source) - glam::Vec3::from(*skin)).length();
                            if !error.is_finite() || error > 1e-5 {
                                r.push(Issue::new(
                                    format!("/articulation_ir/continuum_systems/{system_index}/volume_mesh/skin_vertices/{skin_index}"),
                                    "FEM skin position differs from its source production mesh vertex"
                                ));
                            }
                        }
                    }
                }
            }
        }
        for (i, system) in ir.deformation_systems.iter().enumerate() {
            for part in &system.geometry_parts {
                if !labels.contains(part.as_str()) {
                    r.push(Issue::new(format!("/articulation_ir/deformation_systems/{i}/geometry_parts"), format!("unknown geometry part '{part}'")));
                }
            }
        }
        for (i, body) in ir.bodies.iter().enumerate() {
            for part in &body.geometry_ids {
                if !labels.contains(part.as_str()) {
                    r.push(Issue::new(format!("/articulation_ir/bodies/{i}/geometry_ids"), format!("unknown geometry part '{part}'")));
                }
            }
        }
        let vertex_count = b.mesh.as_ref().map_or(0, |mesh| mesh.positions.len());
        let mut bound_vertices = BTreeSet::new();
        for (i, binding) in ir.geometry_bindings.iter().enumerate() {
            if !labels.contains(binding.geometry_part.as_str()) {
                r.push(Issue::new(format!("/articulation_ir/geometry_bindings/{i}/geometry_part"), "unknown geometry part"));
            }
            if !structures.contains(binding.structure_id.as_str()) {
                r.push(Issue::new(format!("/articulation_ir/geometry_bindings/{i}/structure_id"), "unknown articulation structure"));
            }
            if let Some(deformer) = ir.deformation_systems.iter().find(|system| system.id == binding.deformation_system_id) {
                if !deformer.geometry_parts.iter().any(|part| part == &binding.geometry_part) {
                    r.push(Issue::new(format!("/articulation_ir/geometry_bindings/{i}/deformation_system_id"), "deformer does not declare the bound geometry part"));
                }
            }
            for &vertex in &binding.vertex_indices {
                if vertex as usize >= vertex_count {
                    r.push(Issue::new(format!("/articulation_ir/geometry_bindings/{i}/vertex_indices"), "vertex index exceeds the geometry mesh"));
                }
                bound_vertices.insert(vertex);
            }
        }
        if vertex_count > 0 && bound_vertices.len() != vertex_count {
            r.push(Issue::new("/articulation_ir/geometry_bindings", format!("{} of {vertex_count} mesh vertices have a semantic deformation binding", bound_vertices.len())));
        }
        let mut weighted_vertices = BTreeSet::new();
        for (i, skinning) in ir.skinning_bindings.iter().enumerate() {
            if !labels.contains(skinning.geometry_part.as_str()) {
                r.push(Issue::new(format!("/articulation_ir/skinning_bindings/{i}/geometry_part"), "unknown geometry part"));
            }
            if let Some(deformer) = ir.deformation_systems.iter().find(|system| system.id == skinning.deformation_system_id) {
                if !deformer.geometry_parts.iter().any(|part| part == &skinning.geometry_part) {
                    r.push(Issue::new(format!("/articulation_ir/skinning_bindings/{i}/deformation_system_id"), "deformer does not declare the skinning geometry part"));
                }
            }
            for vertex in &skinning.vertex_weights {
                if vertex.vertex_index as usize >= vertex_count {
                    r.push(Issue::new(format!("/articulation_ir/skinning_bindings/{i}/vertex_weights"), "skinning vertex index exceeds geometry mesh"));
                }
                if !weighted_vertices.insert(vertex.vertex_index) {
                    r.push(Issue::new(format!("/articulation_ir/skinning_bindings/{i}/vertex_weights"), "mesh vertex is skinned by more than one semantic part binding"));
                }
            }
        }
        if vertex_count > 0 && weighted_vertices.len() != vertex_count {
            r.push(Issue::new("/articulation_ir/skinning_bindings", format!("{} of {vertex_count} mesh vertices have canonical skinning weights", weighted_vertices.len())));
        }
        for (i, skinning) in ir.skinning_bindings.iter().enumerate() {
            let semantic_binding = ir.geometry_bindings.iter()
                .find(|binding| binding.geometry_part == skinning.geometry_part);
            match semantic_binding {
                Some(binding) => {
                    let expected: BTreeSet<u32> = binding.vertex_indices.iter().copied().collect();
                    let actual: BTreeSet<u32> = skinning.vertex_weights.iter().map(|vertex| vertex.vertex_index).collect();
                    if expected != actual {
                        r.push(Issue::new(format!("/articulation_ir/skinning_bindings/{i}/vertex_weights"),
                            "canonical skinning vertices differ from the geometry/deformer binding"));
                    }
                }
                None => r.push(Issue::new(format!("/articulation_ir/skinning_bindings/{i}/geometry_part"),
                    "skinning binding has no matching geometry binding")),
            }
            if let Some(deformer) = ir.deformation_systems.iter()
                .find(|system| system.id == skinning.deformation_system_id) {
                if skinning.max_influences > deformer.max_influences {
                    r.push(Issue::new(format!("/articulation_ir/skinning_bindings/{i}/max_influences"),
                        "skinning influence count exceeds the deformation system declaration"));
                }
            }
        }
    }
    r
}
