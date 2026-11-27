//! `GeometryNormalizationService`: weld, drop degenerate triangles, heal
//! orientation, measure watertightness/manifoldness, then apply the canonical
//! grounding + metric scaling to every representation in the bundle.
use super::mesher::{edge_defects, signed_volume};
use crate::canon::coords::NormalizationRecord;
use crate::canon::geometry_bundle::{manifold_issues, SailorCharacterGeometryBundle};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NormalizationReport {
    pub welded_vertices: usize,
    pub removed_triangles: usize,
    pub flipped_orientation: bool,
    pub repaired_normals: usize,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub winding_consistent: bool,
    pub watertight: bool,
    pub volume_m3: f32,
    pub record: Option<NormalizationRecord>,
}

pub fn run(b: &mut SailorCharacterGeometryBundle, target_height_m: Option<f32>) -> NormalizationReport {
    let mut rep = NormalizationReport { welded_vertices: 0, removed_triangles: 0, flipped_orientation: false, repaired_normals: 0, boundary_edges: 0, non_manifold_edges: 0, winding_consistent: true, watertight: false, volume_m3: 0.0, record: None };
    if let Some(m) = &mut b.mesh {
        // Weld coincident vertices on a 1e-6-of-diagonal lattice.
        let lo = m.positions.iter().fold(Vec3::splat(f32::INFINITY), |a, p| a.min(Vec3::from(*p)));
        let hi = m.positions.iter().fold(Vec3::splat(f32::NEG_INFINITY), |a, p| a.max(Vec3::from(*p)));
        let eps = ((hi - lo).length() * 1e-6).max(1e-9);
        let mut map: HashMap<[i64; 3], u32> = HashMap::new();
        let mut remap = vec![0u32; m.positions.len()];
        let (mut np, mut nn, mut nu) = (vec![], vec![], vec![]);
        for (i, p) in m.positions.iter().enumerate() {
            let k = [0, 1, 2].map(|c| ((p[c] - lo[c]) / eps).round() as i64);
            remap[i] = *map.entry(k).or_insert_with(|| { np.push(*p); nn.push(m.normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0])); if let Some(u) = m.uvs.get(i) { nu.push(*u); } (np.len() - 1) as u32 });
        }
        rep.welded_vertices = m.positions.len() - np.len();
        let (mut idx, mut tp, mut tm) = (vec![], vec![], vec![]);
        for (t, tri) in m.indices.chunks(3).enumerate() {
            let r = [remap[tri[0] as usize], remap[tri[1] as usize], remap[tri[2] as usize]];
            if r[0] == r[1] || r[1] == r[2] || r[0] == r[2] { rep.removed_triangles += 1; continue; }
            idx.extend(r); tp.push(m.triangle_parts[t]); tm.push(m.triangle_materials[t]);
        }
        m.positions = np; m.normals = nn; if !m.uvs.is_empty() { m.uvs = nu; }
        m.indices = idx; m.triangle_parts = tp; m.triangle_materials = tm;
        let vol = signed_volume(&m.positions, &m.indices);
        if vol < 0.0 { rep.flipped_orientation = true; for t in m.indices.chunks_mut(3) { t.swap(1, 2); } for n in &mut m.normals { *n = (-Vec3::from(*n)).into(); } }
        for (i, n) in m.normals.iter_mut().enumerate() {
            let v = Vec3::from(*n);
            if !v.is_finite() || (v.length() - 1.0).abs() > 1e-3 { *n = if v.is_finite() && v.length() > 1e-6 { v.normalize().into() } else { [0.0, 1.0, 0.0] }; rep.repaired_normals += 1; let _ = i; }
        }
        let (bd, nm) = edge_defects(&m.indices);
        rep.boundary_edges = bd; rep.non_manifold_edges = nm;
        rep.winding_consistent = manifold_issues("/mesh", m.indices.chunks(3)).is_empty();
        rep.watertight = bd == 0 && nm == 0;
    }
    if let Some(c) = &mut b.cage {
        let tri: Vec<u32> = c.faces.iter().flat_map(|f| f.iter().cloned()).collect();
        if c.faces.iter().all(|f| f.len() == 3) && signed_volume(&c.positions, &tri) < 0.0 { for f in &mut c.faces { f.reverse(); } }
    }
    rep.record = b.normalize(target_height_m);
    if let Some(m) = &b.mesh { rep.volume_m3 = signed_volume(&m.positions, &m.indices); }
    rep
}
