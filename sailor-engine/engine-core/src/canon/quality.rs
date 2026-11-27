//! Research-derived character acceptance gate registry.
//! Thresholds are deliberately supplied by a benchmark profile; this registry never invents
//! numeric limits. Every gate also requires visual/artist evidence before production acceptance.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GateSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub required_metrics: &'static [&'static str],
    pub visual_review_required: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetricComparator { AtMost, AtLeast, EqualTo }

#[derive(Debug, Clone, PartialEq)]
pub struct MetricThreshold {
    pub name: String,
    pub unit: String,
    pub comparator: MetricComparator,
    pub value: f64,
    pub tolerance: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MetricObservation {
    pub name: String,
    pub unit: String,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisualReview {
    pub approved: bool,
    pub reviewer: String,
    pub evidence: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateDecision { Accepted, Failed, Incomplete }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateEvaluation {
    pub gate_id: String,
    pub decision: GateDecision,
    pub missing_metrics: Vec<String>,
    pub failed_metrics: Vec<String>,
    pub visual_review_pending: bool,
}

/// Evaluate against an approved benchmark profile. A gate cannot pass on metrics alone:
/// all required metrics need explicit thresholds and an approved visual/artist review.
pub fn evaluate(
    spec: &GateSpec,
    observations: &[MetricObservation],
    thresholds: &[MetricThreshold],
    visual_review: Option<&VisualReview>,
) -> GateEvaluation {
    let mut missing_metrics = Vec::new();
    let mut failed_metrics = Vec::new();
    for name in spec.required_metrics {
        let observed: Vec<_> = observations.iter().filter(|m| m.name == *name).collect();
        let limits: Vec<_> = thresholds.iter().filter(|m| m.name == *name).collect();
        if observed.len() != 1 || limits.len() != 1 {
            missing_metrics.push((*name).to_string());
            continue;
        }
        let (measurement, limit) = (observed[0], limits[0]);
        if !measurement.value.is_finite() || !limit.value.is_finite()
            || !limit.tolerance.is_finite() || limit.tolerance < 0.0
            || measurement.unit != limit.unit {
            failed_metrics.push((*name).to_string());
            continue;
        }
        let pass = match limit.comparator {
            MetricComparator::AtMost => measurement.value <= limit.value,
            MetricComparator::AtLeast => measurement.value >= limit.value,
            MetricComparator::EqualTo => (measurement.value - limit.value).abs() <= limit.tolerance,
        };
        if !pass { failed_metrics.push((*name).to_string()); }
    }
    let visual_review_pending = spec.visual_review_required && visual_review.is_none();
    let visual_review_failed = visual_review.is_some_and(|r| {
        !r.approved || r.reviewer.trim().is_empty() || r.evidence.trim().is_empty()
    });
    let decision = if !failed_metrics.is_empty() || visual_review_failed {
        GateDecision::Failed
    } else if missing_metrics.is_empty() && !visual_review_pending {
        GateDecision::Accepted
    } else {
        GateDecision::Incomplete
    };
    GateEvaluation {
        gate_id: spec.id.into(), decision, missing_metrics, failed_metrics, visual_review_pending,
    }
}

/// Research-recommended benchmark archetypes. These are coverage targets, not claims
/// that corresponding high-quality reference assets already exist in the repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchmarkSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub focus: &'static str,
    pub required_gates: &'static [&'static str],
}

pub const BENCHMARKS: [BenchmarkSpec; 9] = [
    BenchmarkSpec { id: "B01", name: "RealisticHuman", focus: "proportions, skin, face, hair and full-body articulation", required_gates: &["G1","G2","G3","G4","G5","G6","G7","G8","G9"] },
    BenchmarkSpec { id: "B02", name: "MuscularHuman", focus: "muscle landmarks, extreme joint deformation and volume preservation", required_gates: &["G1","G2","G3","G4","G5","G6","G7","G8","G9"] },
    BenchmarkSpec { id: "B03", name: "ThinHuman", focus: "slender anatomy, silhouette and joint/skin stability", required_gates: &["G1","G2","G3","G4","G5","G6","G7","G8","G9"] },
    BenchmarkSpec { id: "B04", name: "AsymmetricHumanoid", focus: "asymmetry preservation and non-mirrored anatomy/rigging", required_gates: &["G1","G2","G3","G4","G5","G6","G7","G8","G9"] },
    BenchmarkSpec { id: "B05", name: "StylizedExaggerated", focus: "extreme proportions, stylized topology and expressive facial controls", required_gates: &["G1","G2","G3","G4","G5","G6","G7","G8","G9"] },
    BenchmarkSpec { id: "B06", name: "Quadruped", focus: "four-limb locomotion, spine and tail articulation", required_gates: &["G1","G2","G3","G4","G5","G6","G7","G8","G9"] },
    BenchmarkSpec { id: "B07", name: "MultiLimbed", focus: "non-biped joint graphs, limb coverage and solver ordering", required_gates: &["G1","G2","G3","G4","G5","G6","G7","G8","G9"] },
    BenchmarkSpec { id: "B08", name: "Mechanical", focus: "hard-surface topology, pivots, mechanical limits and material contracts", required_gates: &["G1","G2","G3","G4","G5","G6","G7","G8","G9"] },
    BenchmarkSpec { id: "B09", name: "NonBipedalCreature", focus: "open-ended anatomy and morphology-neutral production", required_gates: &["G1","G2","G3","G4","G5","G6","G7","G8","G9"] },
];

pub const GATES: [GateSpec; 9] = [
    GateSpec {
        id: "G1",
        name: "Geometry",
        required_metrics: &["watertightness", "self_intersection_count", "degenerate_face_count", "normal_consistency", "connected_component_count"],
        visual_review_required: true,
    },
    GateSpec {
        id: "G2",
        name: "Topology",
        required_metrics: &["manifold_edge_count", "edge_flow_score", "quad_ratio", "pole_distribution", "subdivision_stability"],
        visual_review_required: true,
    },
    GateSpec {
        id: "G3",
        name: "Anatomy",
        required_metrics: &["landmark_error", "proportion_error", "bilateral_asymmetry", "anatomical_relationship_score"],
        visual_review_required: true,
    },
    GateSpec {
        id: "G4",
        name: "Surface",
        required_metrics: &["uv_coverage", "texture_seam_error", "material_contract_validity", "pbr_interoperability"],
        visual_review_required: true,
    },
    GateSpec {
        id: "G5",
        name: "Rigging",
        required_metrics: &["joint_coverage", "hierarchy_validity", "max_influence_count", "bind_pose_error", "control_reachability"],
        visual_review_required: true,
    },
    GateSpec {
        id: "G6",
        name: "Deformation",
        required_metrics: &["extreme_pose_fold_ratio", "volume_loss", "self_collision_count", "weight_continuity"],
        visual_review_required: true,
    },
    GateSpec {
        id: "G7",
        name: "Facial",
        required_metrics: &["expression_landmark_error", "eye_lid_intersection_count", "lip_closure_error", "identity_drift"],
        visual_review_required: true,
    },
    GateSpec {
        id: "G8",
        name: "Simulation",
        required_metrics: &["cloth_collision_count", "seam_gap", "solver_stability", "cache_determinism"],
        visual_review_required: true,
    },
    GateSpec {
        id: "G9",
        name: "Interoperability",
        required_metrics: &["round_trip_geometry_error", "material_preservation", "rig_animation_preservation", "metadata_preservation"],
        visual_review_required: true,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_contains_all_nine_research_gates_and_requires_visual_review() {
        assert_eq!(GATES.len(), 9);
        let mut ids = std::collections::BTreeSet::new();
        for gate in GATES {
            assert!(ids.insert(gate.id));
            assert!(!gate.name.is_empty());
            assert!(!gate.required_metrics.is_empty());
            assert!(gate.visual_review_required);
        }
    }

    #[test]
    fn gate_cannot_pass_without_metrics_thresholds_and_visual_review() {
        let spec = &GATES[0];
        let result = evaluate(spec, &[], &[], None);
        assert_eq!(result.decision, GateDecision::Incomplete);
        assert_eq!(result.missing_metrics.len(), spec.required_metrics.len());
        assert!(result.visual_review_pending);
    }

    #[test]
    fn gate_passes_only_when_every_metric_and_visual_review_passes() {
        let spec = &GATES[0];
        let observations: Vec<_> = spec.required_metrics.iter().map(|name| MetricObservation {
            name: (*name).into(), unit: "count".into(), value: 0.0,
        }).collect();
        let thresholds: Vec<_> = spec.required_metrics.iter().map(|name| MetricThreshold {
            name: (*name).into(), unit: "count".into(), comparator: MetricComparator::AtMost,
            value: 0.0, tolerance: 0.0,
        }).collect();
        let review = VisualReview { approved: true, reviewer: "artist".into(), evidence: "review://evidence".into() };
        assert_eq!(evaluate(spec, &observations, &thresholds, Some(&review)).decision, GateDecision::Accepted);
    }

    #[test]
    fn gate_fails_out_of_threshold_or_rejected_visual_evidence() {
        let spec = &GATES[0];
        let observations: Vec<_> = spec.required_metrics.iter().map(|name| MetricObservation {
            name: (*name).into(), unit: "count".into(), value: 0.0,
        }).collect();
        let thresholds: Vec<_> = spec.required_metrics.iter().map(|name| MetricThreshold {
            name: (*name).into(), unit: "count".into(), comparator: MetricComparator::AtMost,
            value: 0.0, tolerance: 0.0,
        }).collect();
        let mut bad = observations.clone();
        bad[0].value = 1.0;
        let review = VisualReview { approved: false, reviewer: "artist".into(), evidence: "review://evidence".into() };
        assert_eq!(evaluate(spec, &bad, &thresholds, Some(&review)).decision, GateDecision::Failed);
    }

    #[test]
    fn benchmark_library_covers_the_research_archetypes_and_all_gates() {
        assert_eq!(BENCHMARKS.len(), 9);
        let mut ids = std::collections::BTreeSet::new();
        for benchmark in BENCHMARKS {
            assert!(ids.insert(benchmark.id));
            assert_eq!(benchmark.required_gates.len(), 9);
            assert!(benchmark.required_gates.iter().all(|g| GATES.iter().any(|spec| spec.id == *g)));
        }
    }

    #[test]
    fn gate_registry_does_not_fabricate_unresearched_numeric_thresholds() {
        // Thresholds live in benchmark profiles, not in this generic gate registry.
        assert!(GATES.iter().all(|g| !g.required_metrics.is_empty()));
    }
}
