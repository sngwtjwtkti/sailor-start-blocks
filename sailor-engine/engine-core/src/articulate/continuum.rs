//! Deterministic continuum deformation primitives for Sprint 003.
//!
//! This is a real-time-friendly spline/curve path and a small XPBD distance-chain
//! solver. It is deliberately not described as a full FEM soft-body solver.
use glam::{Quat, Vec3};

fn cumulative_lengths(points: &[Vec3]) -> Result<(Vec<f32>, f32), String> {
    if points.len() < 2 { return Err("a deformation curve needs at least two control points".into()); }
    if points.iter().any(|p| !p.is_finite()) { return Err("curve contains a non-finite point".into()); }
    let mut cumulative = vec![0.0];
    for pair in points.windows(2) {
        let length = (pair[1] - pair[0]).length();
        if !length.is_finite() { return Err("curve segment length is non-finite".into()); }
        cumulative.push(cumulative.last().copied().unwrap_or(0.0) + length);
    }
    let total = *cumulative.last().unwrap_or(&0.0);
    if total <= 1e-8 { return Err("deformation curve has zero total length".into()); }
    Ok((cumulative, total))
}

fn sample_polyline(points: &[Vec3], cumulative: &[f32], total: f32, u: f32) -> (Vec3, Vec3) {
    let target = u.clamp(0.0, 1.0) * total;
    let mut segment = 0usize;
    while segment + 1 < cumulative.len() - 1 && cumulative[segment + 1] < target { segment += 1; }
    let a = points[segment];
    let b = points[segment + 1];
    let d = b - a;
    let len = d.length();
    let t = if len > 1e-8 { ((target - cumulative[segment]) / len).clamp(0.0, 1.0) } else { 0.0 };
    let tangent = if len > 1e-8 { d / len } else { Vec3::Y };
    (a.lerp(b, t), tangent)
}

fn closest_curve_parameter(point: Vec3, curve: &[Vec3], cumulative: &[f32], total: f32) -> (f32, Vec3, Vec3) {
    let mut best_dist2 = f32::INFINITY;
    let mut best_u = 0.0;
    let mut best_point = curve[0];
    let mut best_tangent = Vec3::Y;
    for i in 0..curve.len() - 1 {
        let a = curve[i];
        let b = curve[i + 1];
        let d = b - a;
        let len2 = d.length_squared();
        if len2 <= 1e-12 { continue; }
        let t = ((point - a).dot(d) / len2).clamp(0.0, 1.0);
        let q = a + d * t;
        let dist2 = (point - q).length_squared();
        if dist2 < best_dist2 {
            let len = len2.sqrt();
            best_dist2 = dist2;
            best_u = (cumulative[i] + t * len) / total;
            best_point = q;
            best_tangent = d / len;
        }
    }
    (best_u, best_point, best_tangent)
}

/// Repositions a surface/strand along a new curve while preserving the vertex's
/// local offset from the nearest rest-curve segment. The offset is parallel
/// transported by the minimal tangent rotation; this avoids arbitrary world-up
/// snapping and works for tails, tentacles, antennae and guide curves.
pub fn deform_along_polyline(
    vertices: &[Vec3],
    rest_curve: &[Vec3],
    posed_curve: &[Vec3],
) -> Result<Vec<Vec3>, String> {
    let (rest_lengths, rest_total) = cumulative_lengths(rest_curve)?;
    let (posed_lengths, posed_total) = cumulative_lengths(posed_curve)?;
    if vertices.iter().any(|p| !p.is_finite()) { return Err("surface contains non-finite positions".into()); }
    let mut out = Vec::with_capacity(vertices.len());
    for &vertex in vertices {
        let (u, rest_center, rest_tangent) = closest_curve_parameter(vertex, rest_curve, &rest_lengths, rest_total);
        let (posed_center, posed_tangent) = sample_polyline(posed_curve, &posed_lengths, posed_total, u);
        let rotation = Quat::from_rotation_arc(rest_tangent.normalize_or_zero(), posed_tangent.normalize_or_zero());
        let offset = rotation * (vertex - rest_center);
        let result = posed_center + offset;
        if !result.is_finite() { return Err("curve deformation produced a non-finite position".into()); }
        out.push(result);
    }
    let _ = posed_total; // Retained explicitly: curve length changes are represented by normalized arc-length mapping.
    Ok(out)
}

#[derive(Debug, Clone, PartialEq)]
pub struct XpbdChainReport {
    pub iterations: usize,
    pub max_constraint_error: f32,
    pub finite: bool,
}

/// Solves adjacent distance constraints for a flexible chain with XPBD-style
/// compliance. Set inverse mass to zero for pinned control points.
pub fn solve_xpbd_chain(
    positions: &[Vec3],
    rest_lengths: &[f32],
    inverse_masses: &[f32],
    dt: f32,
    compliance: f32,
    iterations: usize,
) -> Result<(Vec<Vec3>, XpbdChainReport), String> {
    if positions.len() < 2 || rest_lengths.len() + 1 != positions.len() || inverse_masses.len() != positions.len() {
        return Err("XPBD chain arrays have inconsistent lengths".into());
    }
    if !dt.is_finite() || dt <= 0.0 || !compliance.is_finite() || compliance < 0.0 || iterations == 0 {
        return Err("XPBD dt/compliance/iteration settings are invalid".into());
    }
    if positions.iter().any(|p| !p.is_finite())
        || rest_lengths.iter().any(|l| !l.is_finite() || *l < 0.0)
        || inverse_masses.iter().any(|m| !m.is_finite() || *m < 0.0) {
        return Err("XPBD chain contains invalid numeric input".into());
    }
    let mut p = positions.to_vec();
    let alpha = compliance / (dt * dt);
    let mut lambdas = vec![0.0f32; rest_lengths.len()];
    for _ in 0..iterations {
        for i in 0..rest_lengths.len() {
            let delta = p[i + 1] - p[i];
            let length = delta.length();
            if length <= 1e-8 { continue; }
            let wa = inverse_masses[i];
            let wb = inverse_masses[i + 1];
            let denom = wa + wb + alpha;
            if denom <= 1e-12 { continue; }
            let c = length - rest_lengths[i];
            let dl = (-c - alpha * lambdas[i]) / denom;
            lambdas[i] += dl;
            let n = delta / length;
            p[i] -= n * (wa * dl);
            p[i + 1] += n * (wb * dl);
        }
    }
    if p.iter().any(|v| !v.is_finite()) { return Err("XPBD solve produced non-finite positions".into()); }
    let max_error = p.windows(2).zip(rest_lengths).map(|(w, r)| ((w[1] - w[0]).length() - r).abs()).fold(0.0, f32::max);
    Ok((p, XpbdChainReport { iterations, max_constraint_error: max_error, finite: true }))
}

#[derive(Debug, Clone, PartialEq)]
pub struct XpbdCurveReport {
    pub iterations: usize,
    pub max_distance_error: f32,
    pub max_bend_error: f32,
    pub finite: bool,
}

/// XPBD flexible-curve solver with both edge-length stretch constraints and
/// chord-length bending constraints. The chord between points i and i+2
/// preserves the included bend angle while remaining rotation invariant.
pub fn solve_xpbd_curve(
    positions: &[Vec3],
    rest_lengths: &[f32],
    rest_bend_chords: &[f32],
    inverse_masses: &[f32],
    dt: f32,
    distance_compliance: f32,
    bend_compliance: f32,
    iterations: usize,
) -> Result<(Vec<Vec3>, XpbdCurveReport), String> {
    if positions.len() < 3 || rest_lengths.len() + 1 != positions.len()
        || rest_bend_chords.len() + 2 != positions.len()
        || inverse_masses.len() != positions.len() {
        return Err("XPBD curve arrays have inconsistent lengths".into());
    }
    if !dt.is_finite() || dt <= 0.0
        || !distance_compliance.is_finite() || distance_compliance < 0.0
        || !bend_compliance.is_finite() || bend_compliance < 0.0
        || iterations == 0 {
        return Err("XPBD curve solver settings are invalid".into());
    }
    if positions.iter().any(|p| !p.is_finite())
        || rest_lengths.iter().any(|v| !v.is_finite() || *v < 0.0)
        || rest_bend_chords.iter().any(|v| !v.is_finite() || *v < 0.0)
        || inverse_masses.iter().any(|v| !v.is_finite() || *v < 0.0) {
        return Err("XPBD curve input contains invalid numeric values".into());
    }
    let mut p = positions.to_vec();
    let distance_alpha = distance_compliance / (dt * dt);
    let bend_alpha = bend_compliance / (dt * dt);
    let mut distance_lambdas = vec![0.0f32; rest_lengths.len()];
    let mut bend_lambdas = vec![0.0f32; rest_bend_chords.len()];

    for _ in 0..iterations {
        for i in 0..rest_lengths.len() {
            let delta = p[i + 1] - p[i];
            let length = delta.length();
            if length <= 1e-8 { continue; }
            let wa = inverse_masses[i];
            let wb = inverse_masses[i + 1];
            let denom = wa + wb + distance_alpha;
            if denom <= 1e-12 { continue; }
            let c = length - rest_lengths[i];
            let dl = (-c - distance_alpha * distance_lambdas[i]) / denom;
            distance_lambdas[i] += dl;
            let n = delta / length;
            p[i] -= n * (wa * dl);
            p[i + 1] += n * (wb * dl);
        }

        for i in 0..rest_bend_chords.len() {
            let delta = p[i + 2] - p[i];
            let length = delta.length();
            if length <= 1e-8 { continue; }
            let wa = inverse_masses[i];
            let wb = inverse_masses[i + 2];
            let denom = wa + wb + bend_alpha;
            if denom <= 1e-12 { continue; }
            let c = length - rest_bend_chords[i];
            let dl = (-c - bend_alpha * bend_lambdas[i]) / denom;
            bend_lambdas[i] += dl;
            let n = delta / length;
            p[i] -= n * (wa * dl);
            p[i + 2] += n * (wb * dl);
        }
    }

    if p.iter().any(|v| !v.is_finite()) {
        return Err("XPBD curve solve produced non-finite positions".into());
    }
    let max_distance_error = p.windows(2).zip(rest_lengths)
        .map(|(w, rest)| ((w[1] - w[0]).length() - rest).abs())
        .fold(0.0, f32::max);
    let max_bend_error = p.windows(3).zip(rest_bend_chords)
        .map(|(w, rest)| ((w[2] - w[0]).length() - rest).abs())
        .fold(0.0, f32::max);
    Ok((p, XpbdCurveReport {
        iterations, max_distance_error, max_bend_error, finite: true,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spline_deformation_transports_surface_offsets() {
        let rest = [Vec3::ZERO, Vec3::Y, Vec3::Y * 2.0];
        let posed = [Vec3::ZERO, Vec3::new(1.0, 1.0, 0.0), Vec3::new(2.0, 2.0, 0.0)];
        let vertices = [Vec3::new(0.1, 0.5, 0.0), Vec3::new(0.1, 1.5, 0.0)];
        let result = deform_along_polyline(&vertices, &rest, &posed).unwrap();
        assert_eq!(result.len(), vertices.len());
        assert!(result.iter().all(|p| p.is_finite()));
        assert!(result[0].x > 0.4 && result[0].x < 0.8, "offset should follow the rotated guide: {:?}", result[0]);
    }

    #[test]
    fn xpbd_preserves_pins_and_relaxes_stretch() {
        let p = [Vec3::ZERO, Vec3::new(1.5, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0)];
        let (out, report) = solve_xpbd_chain(&p, &[1.0, 1.0], &[0.0, 1.0, 0.0], 1.0 / 60.0, 0.0, 16).unwrap();
        assert_eq!(out[0], p[0]);
        assert_eq!(out[2], p[2]);
        assert!(report.finite);
        assert!(report.max_constraint_error < 0.01, "expected the feasible two-link chain to return to rest lengths: {:?}", out);
    }

    #[test]
    fn xpbd_curve_preserves_rest_bend_and_distance_constraints() {
        let rest = [
            Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::new(2.0, 1.0, 0.0)
        ];
        let perturbed = [
            rest[0], Vec3::new(0.7, 0.3, 0.0), Vec3::new(1.4, 0.7, 0.0), rest[3]
        ];
        let lengths: Vec<f32> = rest.windows(2).map(|w| (w[1] - w[0]).length()).collect();
        let bends: Vec<f32> = rest.windows(3).map(|w| (w[2] - w[0]).length()).collect();
        let (solved, report) = solve_xpbd_curve(
            &perturbed, &lengths, &bends, &[0.0, 1.0, 1.0, 0.0],
            1.0 / 60.0, 0.0, 0.0, 64
        ).unwrap();
        assert_eq!(solved[0], rest[0]);
        assert_eq!(solved[3], rest[3]);
        assert!(report.finite);
        assert!(report.max_distance_error < 0.02, "{:?}", report);
        assert!(report.max_bend_error < 0.02, "{:?}", report);
    }

    #[test]
    fn rejects_invalid_curves_and_non_finite_input() {
        assert!(deform_along_polyline(&[], &[Vec3::ZERO], &[Vec3::ZERO]).is_err());
        assert!(solve_xpbd_chain(&[Vec3::ZERO, Vec3::X], &[], &[1.0], 0.016, 0.0, 2).is_err());
    }
}
