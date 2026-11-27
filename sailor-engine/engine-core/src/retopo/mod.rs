//! Phase 3 — deformation-aware topology. Takes a forged character (Phase 2) and replaces its
//! marching-tetrahedra cage with production quad topology: semantic edge-flow guides, an
//! adaptive field-aligned remesh, baked detail maps, local repair, and the SG-002 benchmark.
#![allow(dead_code)]
pub mod index;
pub mod edge_flow;
pub mod remesh;
pub mod im;
pub mod metrics;
pub mod bake;
pub mod repair;
pub mod sg002;

#[cfg(test)]
mod tests;

use crate::canon::geometry_bundle::SubdivisionCage;
use crate::forge::assemble::Forged;
use crate::forge::mesher::{polygonize, Grid};
use crate::forge::routes::trilinear;
use edge_flow::{plan_flow, FlowPlan};
use glam::Vec3;
use index::SurfaceIndex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RetopoQuality { /// Final quad edges along the character's longest extent.
    pub edges_per_extent: f32, pub iters: usize, pub bake: bool }
impl Default for RetopoQuality { fn default() -> Self { Self { edges_per_extent: 90.0, iters: 6, bake: true } } }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetopoOutcome {
    pub flow: FlowPlan,
    pub stats: metrics::TopologyStats,
    pub pairing_rate: f32,
    pub source_euler: i64,
    pub manifold: repair::ManifoldCheck,
    pub creases: usize,
    pub bake: Option<bake::BakeReport>,
}

pub fn source_euler(indices: &[u32], nv: usize) -> i64 {
    let mut e = std::collections::HashSet::new(); for t in indices.chunks(3) { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); e.insert((a.min(b), a.max(b))); } }
    let used: std::collections::HashSet<u32> = indices.iter().copied().collect(); let _ = nv;
    used.len() as i64 - e.len() as i64 + (indices.len() / 3) as i64
}

/// Starting triangle mesh: the bundle's implicit field resampled at `h` and polygonized.
fn start_mesh(f: &Forged, h: f32) -> Option<remesh::TriMesh> {
    let imp = f.bundle.implicit.as_ref()?; let g = Grid { origin: imp.origin.into(), h: imp.voxel_size, dims: imp.dims, values: imp.values.clone() };
    let b = f.bundle.bounds()?; let (lo, hi) = (Vec3::from(b.min), Vec3::from(b.max));
    let cells = (((hi - lo).max_element() / h).ceil() as u32).max(8);
    let coarse = Grid::sample(lo, hi, cells, &|p| trilinear(&g, p));
    let iso = polygonize(&coarse);
    let mut m = remesh::TriMesh { pos: iso.positions.iter().map(|&p| Vec3::from(p)).collect(), tris: iso.indices.chunks(3).map(|t| [t[0], t[1], t[2]]).collect() };
    m.tris.retain(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]); remesh::compact(&mut m); Some(m)
}

/// Retopologize a forged character in place: new quad cage, face parts, creases and detail maps.
pub fn retopologize(f: &mut Forged, q: RetopoQuality, guided: bool) -> Result<RetopoOutcome, String> {
    let mesh = f.bundle.mesh.as_ref().ok_or("bundle has no production mesh")?;
    let src = SurfaceIndex::from_mesh(mesh); let src_euler = source_euler(&mesh.indices, mesh.positions.len());
    let b = f.bundle.bounds().ok_or("empty bundle")?; let ext = (Vec3::from(b.max) - Vec3::from(b.min)).max_element();
    let base = ext / q.edges_per_extent; let flow = plan_flow(f, base);
    let min_size = flow.density.iter().map(|z| z.factor).fold(1.0f32, f32::min) * base;
    let start = start_mesh(f, (min_size * 1.5).max(src.cell() * 0.5)).ok_or("bundle has no implicit field")?;
    let size = |p: Vec3| flow.size(p);
    let r = remesh::field_aligned_quads(&src, start, if guided { Some(&flow) } else { None }, &size, q.iters)?;
    let m = r.mesh;
    let manifold = repair::verify(&m);
    let stats = metrics::measure(&m, &flow, &src);
    // Creases: hard-surface edges whose dihedral angle exceeds 35° stay sharp under subdivision.
    let mut creases = vec![];
    if flow.hard_surface { for (a, bb) in m.edges() { let Some(h) = m.find_he(a, bb) else { continue }; let Some(t) = m.he[h as usize].twin else { continue };
        let (n1, n2) = (m.face_normal(m.he[h as usize].face as usize), m.face_normal(m.he[t as usize].face as usize)); if n1.dot(n2) < 35f32.to_radians().cos() { creases.push(([a, bb], 2.0)); } } }
    let face_parts: Vec<u32> = (0..m.faces.len()).map(|fi| src.part_at(m.face_center(fi))).collect();
    let (maps, bake_rep) = if q.bake { let (d, rep) = bake::bake(&m, &src, f.bundle.implicit.as_ref()); (Some(d), Some(rep)) } else { (None, None) };
    let ncrease = creases.len();
    f.bundle.cage = Some(SubdivisionCage { positions: m.pos.iter().map(|p| (*p).into()).collect(), faces: m.faces.clone(), creases, face_parts, levels: 2 });
    f.bundle.detail = maps;
    Ok(RetopoOutcome { flow, stats, pairing_rate: r.pre_quads as f32 * 2.0 / (r.pre_quads * 2 + (r.pre_faces - r.pre_quads)).max(1) as f32, source_euler: src_euler, manifold, creases: ncrease, bake: bake_rep })
}

/// The retopologized cage of a bundle as an editable half-edge mesh.
pub fn cage_mesh(f: &Forged) -> Option<crate::dcc::mesh::PolyMesh> {
    let c = f.bundle.cage.as_ref()?; crate::dcc::mesh::PolyMesh::new(c.positions.iter().map(|&p| Vec3::from(p)).collect(), c.faces.clone()).ok()
}
