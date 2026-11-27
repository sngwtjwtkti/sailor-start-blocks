//! Cross-stage production graph for asset identity, correspondence and invalidation.
//! Additive sidecar: it does not change the schema of the existing character graph.
use super::geometry_bundle::SailorCharacterGeometryBundle;
use super::graph::SailorCharacterGraph;
use super::ids::{content_hash, ContentHash, NodeId};
use super::rig_program::SailorRigProgram;
use super::Issue;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const PRODUCTION_GRAPH_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    CharacterGraph, GeometryBundle, DenseMesh, SubdivisionCage, DetailMaps,
    Articulation, RigProgram, MotionClip, SurfaceMaterials, GltfExport,
    UsdExport, BlenderExport, AnatomicalFaceTopology, GroomSystem, GarmentSystem,
    LearnedMotionPrior, AppearanceDomain, SimulationProgram, SimulationCache,
    BlenderRoundTrip, CreatorWorkflow, PlayableGameRuntime, QualityGate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactStatus {
    Validated, Prototype, NotIntegrated, Unavailable, NotGenerated, NotRun, NotImplemented,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyKind {
    DerivedFrom, Retopologizes, BakesDetailFor, Deforms, Controls, Animates, AppliesTo, Exports,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductionArtifact {
    pub id: NodeId,
    pub path: String,
    pub kind: ArtifactKind,
    pub status: ArtifactStatus,
    pub content_hash: Option<ContentHash>,
    pub validation_scope: String,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductionDependency {
    /// Source artifact whose change may invalidate the dependent artifact.
    pub from: NodeId,
    pub to: NodeId,
    pub kind: DependencyKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SailorProductionGraph {
    pub schema_version: u32,
    pub asset_id: String,
    pub source_graph_hash: ContentHash,
    pub source_geometry_hash: ContentHash,
    pub source_rig_hash: ContentHash,
    pub artifacts: Vec<ProductionArtifact>,
    pub dependencies: Vec<ProductionDependency>,
}

impl SailorProductionGraph {
    fn artifact_id(asset_id: &str, path: &str) -> NodeId {
        NodeId::derive(asset_id, &format!("production/{path}"))
    }

    fn push(
        &mut self, path: impl Into<String>, kind: ArtifactKind, status: ArtifactStatus,
        hash: Option<ContentHash>, scope: impl Into<String>, notes: Vec<String>,
    ) -> NodeId {
        let path = path.into();
        let id = Self::artifact_id(&self.asset_id, &path);
        self.artifacts.push(ProductionArtifact {
            id: id.clone(), path, kind, status, content_hash: hash,
            validation_scope: scope.into(), notes,
        });
        id
    }

    fn link(&mut self, from: &NodeId, to: &NodeId, kind: DependencyKind) {
        self.dependencies.push(ProductionDependency { from: from.clone(), to: to.clone(), kind });
    }

    /// Materializes a truthful manifest from actual forge outputs. Missing capabilities are
    /// explicit non-ready nodes, not fabricated placeholder assets.
    pub fn from_pipeline(
        graph: &SailorCharacterGraph,
        bundle: &SailorCharacterGeometryBundle,
        rig: &SailorRigProgram,
        motion_outputs: &[Value],
    ) -> Self {
        let mut out = Self {
            schema_version: PRODUCTION_GRAPH_VERSION,
            asset_id: graph.asset_id.clone(),
            source_graph_hash: graph.content_hash(),
            source_geometry_hash: bundle.content_hash(),
            source_rig_hash: rig.content_hash(),
            artifacts: Vec::new(),
            dependencies: Vec::new(),
        };

        let graph_id = out.push(
            "canonical/character_graph", ArtifactKind::CharacterGraph, ArtifactStatus::Validated,
            Some(graph.content_hash()), "canonical_schema",
            vec!["Typed morphology, kinematic, deformation, control, motion, appearance and simulation domains with schema validation".into()],
        );
        let bundle_id = out.push(
            "canonical/geometry_bundle", ArtifactKind::GeometryBundle, ArtifactStatus::Validated,
            Some(bundle.content_hash()), "canonical_schema",
            vec!["Graph hash is checked against the canonical character graph".into()],
        );
        out.link(&graph_id, &bundle_id, DependencyKind::DerivedFrom);

        let mesh_id = bundle.mesh.as_ref().map(|mesh| out.push(
            "geometry/dense_mesh", ArtifactKind::DenseMesh, ArtifactStatus::Validated,
            Some(content_hash(mesh)), "mesh_structure",
            vec!["Indices, normals, part labels and material references validate; no artistic-fidelity claim".into()],
        ));
        if let Some(id) = &mesh_id { out.link(&bundle_id, id, DependencyKind::DerivedFrom); }

        let cage_id = bundle.cage.as_ref().map(|cage| out.push(
            "topology/subdivision_cage", ArtifactKind::SubdivisionCage, ArtifactStatus::Prototype,
            Some(content_hash(cage)), "partial_topology_gates",
            vec!["SG-002 is 74/88; joint/face encircling loops and production UV unwrap remain incomplete".into()],
        ));
        if let (Some(mesh), Some(cage)) = (&mesh_id, &cage_id) {
            out.link(mesh, cage, DependencyKind::Retopologizes);
        }

        let detail_id = bundle.detail.as_ref().map(|detail| out.push(
            "topology/detail_maps", ArtifactKind::DetailMaps, ArtifactStatus::Prototype,
            Some(content_hash(detail)), "detail_bake_mechanics",
            vec!["Per-quad tile atlas; not a packed artist UV set".into()],
        ));
        if let (Some(cage), Some(detail)) = (&cage_id, &detail_id) {
            out.link(cage, detail, DependencyKind::BakesDetailFor);
        }

        let articulation_id = bundle.articulation.as_ref().map(|articulation| out.push(
            "deformation/articulation", ArtifactKind::Articulation, ArtifactStatus::Prototype,
            Some(content_hash(articulation)), "partial_pose_sweep",
            vec!["SG-003 is 107/109; residual joint-band folds remain above the 2% gate".into()],
        ));
        if let (Some(mesh), Some(articulation)) = (&mesh_id, &articulation_id) {
            out.link(mesh, articulation, DependencyKind::Deforms);
        }

        let rig_id = out.push(
            "rig/control_program", ArtifactKind::RigProgram, ArtifactStatus::Validated,
            Some(rig.content_hash()), "rig_mechanics",
            vec!["SG-004 mechanics pass; Blender import, animator usability and full DOF pose-sweep evidence remain unverified".into()],
        );
        out.link(&graph_id, &rig_id, DependencyKind::DerivedFrom);

        if !graph.appearance.is_empty() {
            let appearance_id = out.push(
                "appearance/semantic_surface_assignments", ArtifactKind::AppearanceDomain, ArtifactStatus::Prototype,
                Some(graph.appearance_hash()), "semantic_part_material_shader_assignments",
                vec!["Surface nodes are derived from actual triangle-to-part/material assignments; shader compilation, texture authoring and visual lookdev remain separate acceptance gates".into()],
            );
            out.link(&graph_id, &appearance_id, DependencyKind::DerivedFrom);
        } else {
            out.push(
                "appearance/semantic_surface_assignments", ArtifactKind::AppearanceDomain, ArtifactStatus::NotGenerated,
                None, "no_surface_assignments",
                vec!["No semantic appearance nodes were produced by this pipeline route".into()],
            );
        }

        let simulation_program_id = if !graph.simulation.is_empty() {
            let id = out.push(
                "simulation/solver_bindings", ArtifactKind::SimulationProgram, ArtifactStatus::Prototype,
                Some(graph.simulation_hash()), "typed_solver_bindings",
                vec!["Simulation nodes describe actual rig-anchored solver bindings; they are not baked caches or proof of full-body dynamics".into()],
            );
            out.link(&graph_id, &id, DependencyKind::DerivedFrom);
            out.link(&rig_id, &id, DependencyKind::Controls);
            Some(id)
        } else {
            out.push(
                "simulation/solver_bindings", ArtifactKind::SimulationProgram, ArtifactStatus::NotGenerated,
                None, "no_solver_bindings",
                vec!["No canonical simulation solver bindings were emitted for this asset".into()],
            );
            None
        };

        if let Some(mesh) = &bundle.mesh {
            if !mesh.materials.is_empty() {
                let material_id = out.push(
                    "appearance/surface_materials", ArtifactKind::SurfaceMaterials, ArtifactStatus::Prototype,
                    Some(content_hash(&mesh.materials)), "material_structure",
                    vec!["Material records exist; measured skin transport, strand scattering, lookdev and target-GPU acceptance remain incomplete".into()],
                );
                if let Some(mesh_id) = &mesh_id { out.link(mesh_id, &material_id, DependencyKind::AppliesTo); }
            }
        }

        for (index, motion) in motion_outputs.iter().enumerate() {
            let base = format!("motion/clip/{index}");
            let clip_id = out.push(
                base.clone(), ArtifactKind::MotionClip, ArtifactStatus::Prototype,
                Some(content_hash(motion)), "procedural_motion_mechanics",
                vec!["Procedural synthesizer output; learned JCA/ARDY/GenRA priors are not connected".into()],
            );
            out.link(&rig_id, &clip_id, DependencyKind::Animates);
            let exports = motion.get("exports").and_then(Value::as_object);
            if let Some(value) = exports.and_then(|x| x.get("gltf")).and_then(Value::as_str) {
                let id = out.push(
                    format!("{base}/export/gltf"), ArtifactKind::GltfExport, ArtifactStatus::Prototype,
                    Some(content_hash(&value)), "serialized_export",
                    vec!["Structural export generated; application import and round-trip remain unverified".into()],
                );
                out.link(&clip_id, &id, DependencyKind::Exports);
                if let Some(mesh) = &mesh_id { out.link(mesh, &id, DependencyKind::Exports); }
            }
            if let Some(value) = exports.and_then(|x| x.get("usda")).and_then(Value::as_str) {
                let id = out.push(
                    format!("{base}/export/usd"), ArtifactKind::UsdExport, ArtifactStatus::Prototype,
                    Some(content_hash(&value)), "serialized_export",
                    vec!["USD text generated; DCC scene open/validation remains unverified".into()],
                );
                out.link(&clip_id, &id, DependencyKind::Exports);
            }
            if let Some(value) = exports.and_then(|x| x.get("blender_python")).and_then(Value::as_str) {
                let id = out.push(
                    format!("{base}/export/blender"), ArtifactKind::BlenderExport, ArtifactStatus::Prototype,
                    Some(content_hash(&value)), "serialized_export",
                    vec!["Blender script generated; headless Blender execution remains unverified".into()],
                );
                out.link(&clip_id, &id, DependencyKind::Exports);
            }
        }

        if let Some(face) = &bundle.face_topology {
            let face_id = out.push(
                "anatomy/face_loop_topology", ArtifactKind::AnatomicalFaceTopology, ArtifactStatus::Prototype,
                Some(content_hash(face)), "head_local_quad_cage_and_closed_feature_loops",
                vec!["Head-local anatomical cage is integrated into the forge bundle and references the canonical head joint; it remains a separate subasset, not welded into the body-route mesh".into()],
            );
            out.link(&graph_id, &face_id, DependencyKind::DerivedFrom);
            if let Some(mesh) = &mesh_id { out.link(mesh, &face_id, DependencyKind::AppliesTo); }
        } else {
            out.push(
                "anatomy/face_loop_topology", ArtifactKind::AnatomicalFaceTopology, ArtifactStatus::NotIntegrated,
                None, "not_applicable_or_not_generated",
                vec!["No head-local anatomical face-loop cage was generated for this asset".into()],
            );
        }
        if let Some(groom) = &bundle.groom_system {
            let groom_id = out.push(
                "appearance/groom_guides", ArtifactKind::GroomSystem, ArtifactStatus::Prototype,
                Some(content_hash(groom)), "head_local_guide_curves",
                vec!["Canonical head-local guide curves and groom settings are integrated; child-fibre generation, strand rendering, shadows, LOD, collision and simulation remain downstream".into()],
            );
            out.link(&graph_id, &groom_id, DependencyKind::DerivedFrom);
            if let Some(face) = out.artifacts.iter().find(|a| a.path == "anatomy/face_loop_topology").map(|a| a.id.clone()) {
                out.link(&face, &groom_id, DependencyKind::AppliesTo);
            }
        } else {
            out.push(
                "appearance/groom_guides", ArtifactKind::GroomSystem, ArtifactStatus::NotIntegrated,
                None, "no_canonical_groom",
                vec!["No canonical groom guide field was emitted by this pipeline route".into()],
            );
        }
        out.push(
            "appearance/garment", ArtifactKind::GarmentSystem, ArtifactStatus::NotIntegrated,
            None, "not_in_main_forge",
            vec!["Wardrobe and cloth prototypes are not emitted as linked, versioned artifacts by this character CLI".into()],
        );
        out.push(
            "motion/learned_priors", ArtifactKind::LearnedMotionPrior, ArtifactStatus::Unavailable,
            None, "provider_unavailable",
            vec!["JCA, ARDY and GenRA require licensed model weights and an inference runtime".into()],
        );
        if bundle.simulation_caches.is_empty() {
            out.push(
                "simulation/cache", ArtifactKind::SimulationCache, ArtifactStatus::NotGenerated,
                None, "no_canonical_cache",
                vec!["No deterministic topology-bound simulation cache was supplied by this forge run".into()],
            );
        } else {
            for (index, cache) in bundle.simulation_caches.iter().enumerate() {
                let cache_id = out.push(
                    format!("simulation/cache/{index}"), ArtifactKind::SimulationCache, ArtifactStatus::Prototype,
                    Some(content_hash(cache)), "topology_bound_deterministic_samples",
                    vec![format!("{} cache for {} at {:.1} Hz; topology payload {}; solver quality and physical calibration remain separate gates",
                        cache.solver, cache.geometry_part,
                        if cache.has_reconstructable_topology() { "is reconstructable and hash-verified" } else { "is absent; legacy cache cannot be reconstructed" })],
                );
                out.link(&bundle_id, &cache_id, DependencyKind::DerivedFrom);
                if let Some(program) = &simulation_program_id {
                    out.link(program, &cache_id, DependencyKind::Controls);
                }
            }
        }
        for gate in super::quality::GATES {
            let id = out.push(
                format!("qa/{}/{}", gate.id, gate.name.to_lowercase()),
                ArtifactKind::QualityGate,
                ArtifactStatus::NotRun,
                None,
                "metrics_and_visual_review_required",
                vec![format!("Required metrics: {}; visual/artist review required. Numeric thresholds must come from an approved benchmark profile.", gate.required_metrics.join(", "))],
            );
            out.link(&graph_id, &id, DependencyKind::DerivedFrom);
            out.link(&bundle_id, &id, DependencyKind::AppliesTo);
            out.link(&rig_id, &id, DependencyKind::Controls);
        }

        out.push(
            "dcc/blender_round_trip", ArtifactKind::BlenderRoundTrip, ArtifactStatus::NotRun,
            None, "not_executed",
            vec!["Interchange source has not been imported, evaluated, saved and re-imported in Blender".into()],
        );
        out.push(
            "platform/creator_workflow", ArtifactKind::CreatorWorkflow, ArtifactStatus::NotIntegrated,
            None, "no_creator_adapter",
            vec!["No owner-facing character-job UI, progress/cancel, preview or signed asset delivery is connected".into()],
        );
        out.push(
            "runtime/playable_game", ArtifactKind::PlayableGameRuntime, ArtifactStatus::NotImplemented,
            None, "not_a_game_compiler",
            vec!["The current CLI builds a character asset; it does not produce a complete scene/project/runtime compiler or publish pipeline".into()],
        );
        out
    }

    pub fn validate(&self) -> Vec<Issue> {
        let mut issues = vec![];
        if self.schema_version != PRODUCTION_GRAPH_VERSION {
            issues.push(Issue::new("/production_graph/schema_version", "unsupported production graph version"));
        }
        if self.asset_id.trim().is_empty() {
            issues.push(Issue::new("/production_graph/asset_id", "asset id is empty"));
        }
        let mut ids = BTreeSet::new();
        let mut paths = BTreeSet::new();
        let mut positions = BTreeMap::new();
        for (index, artifact) in self.artifacts.iter().enumerate() {
            if !artifact.id.is_well_formed() {
                issues.push(Issue::new(format!("/production_graph/artifacts/{index}/id"), "malformed artifact id"));
            }
            if !ids.insert(artifact.id.clone()) {
                issues.push(Issue::new(format!("/production_graph/artifacts/{index}/id"), "duplicate artifact id"));
            }
            if !paths.insert(artifact.path.as_str()) {
                issues.push(Issue::new(format!("/production_graph/artifacts/{index}/path"), "duplicate artifact path"));
            }
            positions.insert(artifact.id.clone(), index);
            let has_hash = artifact.content_hash.is_some();
            let requires_hash = matches!(artifact.status, ArtifactStatus::Validated | ArtifactStatus::Prototype);
            if requires_hash != has_hash {
                issues.push(Issue::new(format!("/production_graph/artifacts/{index}/content_hash"), "hash presence must match materialized artifact status"));
            }
            if let Some(hash) = &artifact.content_hash {
                let valid = hash.0.strip_prefix("sha256:").map(|v| v.len() == 64 && v.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())).unwrap_or(false);
                if !valid {
                    issues.push(Issue::new(format!("/production_graph/artifacts/{index}/content_hash"), "expected lowercase sha256:<64 hex>"));
                }
            }
        }
        let mut edge_set = BTreeSet::new();
        let mut indegree = vec![0usize; self.artifacts.len()];
        let mut users = vec![Vec::<usize>::new(); self.artifacts.len()];
        for (index, edge) in self.dependencies.iter().enumerate() {
            let from = positions.get(&edge.from).copied();
            let to = positions.get(&edge.to).copied();
            if from.is_none() || to.is_none() {
                issues.push(Issue::new(format!("/production_graph/dependencies/{index}"), "dangling dependency"));
                continue;
            }
            let (from, to) = (from.unwrap(), to.unwrap());
            if from == to || !edge_set.insert((from, to, edge.kind)) {
                issues.push(Issue::new(format!("/production_graph/dependencies/{index}"), "self or duplicate dependency"));
                continue;
            }
            indegree[to] += 1;
            users[from].push(to);
        }
        let mut ready: BTreeSet<usize> = indegree.iter().enumerate().filter(|(_, d)| **d == 0).map(|(i, _)| i).collect();
        let mut visited = 0usize;
        while let Some(&index) = ready.iter().next() {
            ready.remove(&index);
            visited += 1;
            for &next in &users[index] {
                indegree[next] -= 1;
                if indegree[next] == 0 { ready.insert(next); }
            }
        }
        if visited != self.artifacts.len() {
            issues.push(Issue::new("/production_graph/dependencies", "dependency cycle"));
        }
        issues
    }

    /// Downstream artifacts that must be revalidated/rebuilt after a source changes.
    pub fn invalidation_closure(&self, changed: &NodeId) -> Result<Vec<NodeId>, String> {
        if !self.artifacts.iter().any(|a| &a.id == changed) {
            return Err("unknown source artifact".into());
        }
        let mut seen = BTreeSet::new();
        let mut ordered = Vec::new();
        let mut queue = VecDeque::from([changed.clone()]);
        while let Some(current) = queue.pop_front() {
            for edge in self.dependencies.iter().filter(|e| e.from == current) {
                if seen.insert(edge.to.clone()) {
                    ordered.push(edge.to.clone());
                    queue.push_back(edge.to.clone());
                }
            }
        }
        Ok(ordered)
    }

    /// Deterministic topological order for the production dependency graph.
    pub fn build_order(&self) -> Result<Vec<NodeId>, String> {
        let mut indegree: BTreeMap<NodeId, usize> = self.artifacts.iter().map(|a| (a.id.clone(), 0)).collect();
        let mut users: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
        for edge in &self.dependencies {
            if !indegree.contains_key(&edge.from) || !indegree.contains_key(&edge.to) {
                return Err("dangling production dependency".into());
            }
            *indegree.get_mut(&edge.to).unwrap() += 1;
            users.entry(edge.from.clone()).or_default().push(edge.to.clone());
        }
        let mut ready: BTreeSet<NodeId> = indegree.iter().filter(|(_, d)| **d == 0).map(|(id, _)| id.clone()).collect();
        let mut out = Vec::with_capacity(self.artifacts.len());
        while let Some(id) = ready.iter().next().cloned() {
            ready.remove(&id);
            out.push(id.clone());
            if let Some(next) = users.get(&id) {
                for n in next {
                    let d = indegree.get_mut(n).unwrap();
                    *d -= 1;
                    if *d == 0 { ready.insert(n.clone()); }
                }
            }
        }
        if out.len() == self.artifacts.len() { Ok(out) } else { Err("production dependency cycle".into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(asset: &str, path: &str) -> ProductionArtifact {
        ProductionArtifact {
            id: NodeId::derive(asset, &format!("production/{path}")),
            path: path.into(),
            kind: ArtifactKind::DenseMesh,
            status: ArtifactStatus::Validated,
            content_hash: Some(ContentHash(format!("sha256:{}", "a".repeat(64)))),
            validation_scope: "test".into(),
            notes: vec![],
        }
    }

    #[test]
    fn stable_ids_and_dependency_invalidation() {
        let mut graph = SailorProductionGraph {
            schema_version: PRODUCTION_GRAPH_VERSION,
            asset_id: "asset:test".into(),
            source_graph_hash: ContentHash(format!("sha256:{}", "a".repeat(64))),
            source_geometry_hash: ContentHash(format!("sha256:{}", "b".repeat(64))),
            source_rig_hash: ContentHash(format!("sha256:{}", "c".repeat(64))),
            artifacts: vec![node("asset:test", "mesh"), node("asset:test", "cage"), node("asset:test", "rig")],
            dependencies: vec![],
        };
        let ids: Vec<_> = graph.artifacts.iter().map(|a| a.id.clone()).collect();
        assert_eq!(ids[0], NodeId::derive("asset:test", "production/mesh"));
        graph.link(&ids[0], &ids[1], DependencyKind::Retopologizes);
        graph.link(&ids[1], &ids[2], DependencyKind::Controls);
        assert!(graph.validate().is_empty());
        assert_eq!(graph.invalidation_closure(&ids[0]).unwrap(), vec![ids[1].clone(), ids[2].clone()]);
        assert_eq!(graph.build_order().unwrap().len(), 3);
    }

    #[test]
    fn pipeline_manifest_marks_missing_frontiers_without_faking_assets() {
        use crate::canon::geometry_bundle::SailorCharacterGeometryBundle;
        use crate::canon::graph::{Provenance, SailorCharacterGraph};
        use crate::canon::rig_program::SailorRigProgram;
        let graph = SailorCharacterGraph::new("asset:test", "test", Provenance {
            generator: "test".into(), route: "test".into(), seed: 7, notes: vec![],
        });
        let bundle = SailorCharacterGeometryBundle::new("asset:test");
        let rig = SailorRigProgram::new("asset:test", vec![]);
        let production = SailorProductionGraph::from_pipeline(&graph, &bundle, &rig, &[]);
        assert!(production.validate().is_empty());
        assert!(production.artifacts.iter().any(|a| a.path == "motion/learned_priors" && a.status == ArtifactStatus::Unavailable));
        assert!(production.artifacts.iter().any(|a| a.path == "runtime/playable_game" && a.status == ArtifactStatus::NotImplemented));
        assert!(production.artifacts.iter().any(|a| a.path == "anatomy/face_loop_topology" && a.status == ArtifactStatus::NotIntegrated));
    }

    #[test]
    fn rejects_cycles_dangling_edges_and_unhashed_materialized_nodes() {
        let mut graph = SailorProductionGraph {
            schema_version: PRODUCTION_GRAPH_VERSION,
            asset_id: "asset:test".into(),
            source_graph_hash: ContentHash(format!("sha256:{}", "a".repeat(64))),
            source_geometry_hash: ContentHash(format!("sha256:{}", "b".repeat(64))),
            source_rig_hash: ContentHash(format!("sha256:{}", "c".repeat(64))),
            artifacts: vec![node("asset:test", "a"), node("asset:test", "b")],
            dependencies: vec![],
        };
        let a = graph.artifacts[0].id.clone();
        let b = graph.artifacts[1].id.clone();
        graph.link(&a, &b, DependencyKind::DerivedFrom);
        graph.link(&b, &a, DependencyKind::DerivedFrom);
        graph.artifacts[0].content_hash = None;
        assert!(!graph.validate().is_empty());
        assert!(graph.build_order().is_err());
    }
}
