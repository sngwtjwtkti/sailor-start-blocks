//! Geometry-only articulation evidence extraction.
//!
//! This module does not pretend a static mesh uniquely determines function.
//! It derives connected components, a stable principal axis, an axial cross
//! section profile, and low-confidence constriction candidates. Those candidates
//! are hypotheses for motion-conditioned review, never silently installed joints.
use crate::canon::articulation::{
    JointType, MeshArticulationInference, MeshJointHypothesis, MeshRegionObservation,
};
use crate::canon::geometry_bundle::{ProductionMesh, SailorCharacterGeometryBundle};
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const SECTION_BINS: usize = 24;

fn principal_axis(points: &[Vec3], centroid: Vec3) -> Vec3 {
    let mut axis = Vec3::new(1.0, 0.731, 0.417).normalize();
    for _ in 0..32 {
        let mut next = Vec3::ZERO;
        for point in points {
            let d = *point - centroid;
            next += d * d.dot(axis);
        }
        if next.length_squared() <= 1e-16 { return Vec3::Y; }
        axis = next.normalize();
    }
    // Give the eigenvector a deterministic sign so equivalent input ordering
    // produces stable serialized hypotheses.
    let components = [axis.x, axis.y, axis.z];
    let dominant = components.iter().enumerate()
        .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i).unwrap_or(1);
    if components[dominant] < 0.0 { -axis } else { axis }
}

fn connected_component_count(mesh: &ProductionMesh, vertices: &BTreeSet<u32>) -> usize {
    let mut adjacency = BTreeMap::<u32, Vec<u32>>::new();
    for tri in mesh.indices.chunks_exact(3) {
        let [a, b, c] = [tri[0], tri[1], tri[2]];
        if vertices.contains(&a) && vertices.contains(&b) && vertices.contains(&c) {
            adjacency.entry(a).or_default().extend([b, c]);
            adjacency.entry(b).or_default().extend([a, c]);
            adjacency.entry(c).or_default().extend([a, b]);
        }
    }
    for neighbours in adjacency.values_mut() {
        neighbours.sort_unstable();
        neighbours.dedup();
    }
    let mut seen = BTreeSet::new();
    let mut components = 0usize;
    for &start in vertices {
        if !seen.insert(start) { continue; }
        components += 1;
        let mut queue = VecDeque::from([start]);
        while let Some(v) = queue.pop_front() {
            if let Some(neighbours) = adjacency.get(&v) {
                for &n in neighbours {
                    if seen.insert(n) { queue.push_back(n); }
                }
            }
        }
    }
    components
}

fn infer_region(
    geometry_part: &str,
    mesh: &ProductionMesh,
    vertices: &BTreeSet<u32>,
    triangle_count: usize,
) -> Option<MeshRegionObservation> {
    if vertices.len() < 8 || triangle_count == 0 { return None; }
    let points: Vec<Vec3> = vertices.iter()
        .filter_map(|&index| mesh.positions.get(index as usize).copied().map(Vec3::from))
        .collect();
    if points.len() < 8 || points.iter().any(|p| !p.is_finite()) { return None; }

    let centroid = points.iter().copied().sum::<Vec3>() / points.len() as f32;
    let axis = principal_axis(&points, centroid);
    let projections: Vec<f32> = points.iter().map(|p| (*p - centroid).dot(axis)).collect();
    let min = projections.iter().copied().fold(f32::INFINITY, f32::min);
    let max = projections.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let extent = max - min;
    if !extent.is_finite() || extent <= 1e-6 { return None; }

    let mut radius_sum = [0.0f64; SECTION_BINS];
    let mut counts = [0usize; SECTION_BINS];
    for (point, projection) in points.iter().zip(&projections) {
        let u = ((*projection - min) / extent).clamp(0.0, 1.0);
        let bin = ((u * SECTION_BINS as f32).floor() as usize).min(SECTION_BINS - 1);
        let center = centroid + axis * *projection;
        let radius = (*point - center).length();
        radius_sum[bin] += (radius * radius) as f64;
        counts[bin] += 1;
    }
    let mut radii: Vec<f32> = (0..SECTION_BINS)
        .map(|i| if counts[i] > 0 {
            (radius_sum[i] / counts[i] as f64).sqrt() as f32
        } else { f32::NAN })
        .collect();

    // Fill sparse bins by nearest populated samples; no extrapolation is used
    // to create candidate joints at either endpoint.
    for i in 0..SECTION_BINS {
        if radii[i].is_finite() { continue; }
        let left = (0..i).rev().find(|&j| radii[j].is_finite());
        let right = (i + 1..SECTION_BINS).find(|&j| radii[j].is_finite());
        radii[i] = match (left, right) {
            (Some(a), Some(b)) => {
                let t = (i - a) as f32 / (b - a) as f32;
                radii[a].lerp(radii[b], t)
            }
            (Some(a), None) => radii[a],
            (None, Some(b)) => radii[b],
            (None, None) => 0.0,
        };
    }

    let mut hypotheses = Vec::new();
    let mut last_candidate_bin = 0usize;
    for i in 3..(SECTION_BINS - 3) {
        if counts[i] < 3 || radii[i] <= 1e-6 { continue; }
        let neighbour_radius = (radii[i - 2] + radii[i - 1] + radii[i + 1] + radii[i + 2]) * 0.25;
        if neighbour_radius <= 1e-6 || radii[i] >= neighbour_radius * 0.78 { continue; }
        if i.saturating_sub(last_candidate_bin) < 3 { continue; }
        let constriction = ((neighbour_radius - radii[i]) / neighbour_radius).clamp(0.0, 1.0);
        let confidence = (0.18 + constriction * 0.58).clamp(0.0, 0.68);
        let u = (i as f32 + 0.5) / SECTION_BINS as f32;
        let projection = min + extent * u;
        let position = centroid + axis * projection;
        hypotheses.push(MeshJointHypothesis {
            id: format!("mesh_joint/{geometry_part}/{i}"),
            geometry_part: geometry_part.to_string(),
            normalized_axis_position: u,
            position: position.to_array(),
            principal_axis: axis.to_array(),
            local_radius_m: radii[i],
            confidence,
            candidate_types: vec![JointType::Revolute, JointType::Spherical, JointType::Composite],
            evidence: vec![
                format!("cross-section radius is {:.1}% below nearby axial sections", constriction * 100.0),
                format!("geometry-only profile bin {i}/{SECTION_BINS}"),
            ],
            ambiguity: "A geometric constriction is not proof of an articulation joint or its movement type; creator intent or observed deformation sequences are required.".into(),
        });
        last_candidate_bin = i;
    }

    Some(MeshRegionObservation {
        geometry_part: geometry_part.to_string(),
        vertex_count: points.len(),
        triangle_count,
        connected_components: connected_component_count(mesh, vertices),
        centroid: centroid.to_array(),
        principal_axis: axis.to_array(),
        extent_m: extent,
        cross_section_radii_m: radii,
        joint_hypotheses: hypotheses,
    })
}

pub struct MeshArticulationInferenceEngine;

impl MeshArticulationInferenceEngine {
    pub fn analyze(bundle: &SailorCharacterGeometryBundle) -> MeshArticulationInference {
        let mut output = MeshArticulationInference {
            algorithm: "sailor.mesh-structure-observation.v1".into(),
            source_geometry_hash: Some(bundle.content_hash()),
            regions: Vec::new(),
            warnings: Vec::new(),
        };
        let Some(mesh) = &bundle.mesh else {
            output.warnings.push("No production mesh was supplied; raw-mesh articulation inference was skipped.".into());
            return output;
        };
        if mesh.indices.len() % 3 != 0 || mesh.triangle_parts.len() != mesh.indices.len() / 3 {
            output.warnings.push("Mesh triangle/part arrays are inconsistent; no geometry-only inference was emitted.".into());
            return output;
        }
        if mesh.indices.iter().any(|&index| index as usize >= mesh.positions.len()) {
            output.warnings.push("Mesh contains out-of-range triangle indices; no geometry-only inference was emitted.".into());
            return output;
        }

        let mut by_part = BTreeMap::<u32, (BTreeSet<u32>, usize)>::new();
        for (triangle_index, tri) in mesh.indices.chunks_exact(3).enumerate() {
            let part = mesh.triangle_parts[triangle_index];
            let entry = by_part.entry(part).or_default();
            entry.1 += 1;
            entry.0.extend(tri.iter().copied());
        }

        for (part_index, (vertices, triangle_count)) in by_part {
            let label = bundle.parts.get(part_index as usize)
                .map(|part| part.label.clone())
                .unwrap_or_else(|| format!("unlabelled_part_{part_index}"));
            if let Some(region) = infer_region(&label, mesh, &vertices, triangle_count) {
                if region.connected_components > 1 {
                    output.warnings.push(format!(
                        "Geometry part '{}' contains {} disconnected components; determine whether these are separate articulated structures or intentionally joined geometry.",
                        label, region.connected_components
                    ));
                }
                if !region.joint_hypotheses.is_empty() {
                    output.warnings.push(format!(
                        "Geometry-only analysis proposed {} low-confidence constriction landmarks in '{}'; none were installed as joints.",
                        region.joint_hypotheses.len(), label
                    ));
                }
                output.regions.push(region);
            } else {
                output.warnings.push(format!(
                    "Geometry part '{}' did not contain enough valid surface samples for axial structure inference.",
                    label
                ));
            }
        }

        if output.regions.is_empty() {
            output.warnings.push("No semantic mesh region produced a usable geometry observation.".into());
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_only_profile_proposes_a_constriction_without_claiming_a_joint() {
        // Two wide lobes separated by a narrow waist. This test verifies the
        // geometric evidence extractor only; it deliberately does not assert
        // that a joint can be inferred from static geometry.
        let mut positions = Vec::new();
        let mut indices = Vec::new();
        let slices = 24usize;
        let rings = 32usize;
        for (z, radius) in [
            (-1.0f32, 0.42f32), (-0.75, 0.40), (-0.5, 0.30), (-0.25, 0.13),
            (0.0, 0.10), (0.25, 0.13), (0.5, 0.30), (0.75, 0.40), (1.0, 0.42)
        ] {
            let base = positions.len() as u32;
            for i in 0..slices {
                let angle = std::f32::consts::TAU * i as f32 / slices as f32;
                positions.push([radius * angle.cos(), radius * angle.sin(), z]);
            }
            if base >= slices as u32 {
                let previous = base - slices as u32;
                for i in 0..slices {
                    let next = (i + 1) % slices;
                    indices.extend([previous + i as u32, previous + next as u32, base + i as u32]);
                    indices.extend([previous + next as u32, base + next as u32, base + i as u32]);
                }
            }
        }
        let mesh = ProductionMesh {
            positions,
            normals: Vec::new(),
            uvs: Vec::new(),
            indices: indices.clone(),
            triangle_parts: vec![0; indices.len() / 3],
            triangle_materials: vec![0; indices.len() / 3],
            materials: Vec::new(),
        };
        let vertices: BTreeSet<u32> = (0..mesh.positions.len() as u32).collect();
        let region = infer_region("unlabelled_mesh", &mesh, &vertices, indices.len() / 3).unwrap();
        assert!(region.extent_m > 1.9);
        assert!(region.joint_hypotheses.iter().any(|hypothesis| {
            hypothesis.confidence <= 0.68 && hypothesis.ambiguity.contains("not proof")
        }));
        assert_eq!(region.principal_axis[2].abs(), 1.0);
    }
}
