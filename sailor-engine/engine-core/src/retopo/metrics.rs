//! Topology measurements used by the SG-002 gates: irregular vertices, poles inside deformation
//! bands, edge alignment to joint axes, closed encircling edge loops, density per zone and
//! surface deviation from the dense source.
use super::edge_flow::{FlowPlan, LoopGuide, LoopKind};
use super::index::SurfaceIndex;
use crate::dcc::mesh::PolyMesh;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuideScore { pub label: String, pub kind: LoopKind, pub edges: usize, pub aligned: f32, pub poles: usize, pub closed_loops: usize }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopologyStats {
    pub vertices: usize, pub faces: usize, pub quads: usize,
    pub irregular: usize, pub irregular_ratio: f32, pub max_valence: usize,
    pub band_vertices: usize, pub band_poles: usize, pub band_pole_ratio: f32,
    pub joint_alignment: f32, pub joints_with_closed_loop: usize, pub joints: usize,
    pub face_rings_closed: usize, pub face_rings: usize,
    pub mean_deviation: f32, pub max_deviation: f32, pub mean_edge: f32,
    pub guides: Vec<GuideScore>,
}

pub fn valences(m: &PolyMesh) -> Vec<usize> { (0..m.pos.len() as u32).map(|v| m.one_ring(v).len()).collect() }

/// Walk the edge loop that continues straight through valence-4 vertices; returns the vertex ring if it closes.
pub fn trace_loop(m: &PolyMesh, start: u32, val: &[usize], max: usize) -> Option<Vec<u32>> {
    let mut h = start; let mut ring = vec![m.he[h as usize].origin];
    for _ in 0..max {
        let v = m.dest(h); if v == ring[0] { return Some(ring); }
        if val[v as usize] != 4 { return None; }
        ring.push(v);
        let nx = m.he[h as usize].next; let t = m.he[nx as usize].twin?; h = m.he[t as usize].next;
        if m.faces[m.he[h as usize].face as usize].len() != 4 { return None; }
    }
    None
}

fn winding(ring: &[u32], m: &PolyMesh, c: Vec3, ax: Vec3) -> f32 {
    let u = ax.any_orthonormal_vector(); let w = ax.cross(u); let ang = |p: Vec3| { let d = p - c; d.dot(w).atan2(d.dot(u)) };
    let mut tot = 0.0; for k in 0..ring.len() { let a = ang(m.pos[ring[k] as usize]); let b = ang(m.pos[ring[(k + 1) % ring.len()] as usize]);
        let mut d = b - a; while d > std::f32::consts::PI { d -= std::f32::consts::TAU; } while d < -std::f32::consts::PI { d += std::f32::consts::TAU; } tot += d; }
    tot
}

fn score_guide(m: &PolyMesh, g: &LoopGuide, val: &[usize], n: &[Vec3]) -> GuideScore {
    let (c, ax) = (g.c(), g.ax());
    let inside: Vec<bool> = m.pos.iter().map(|&p| g.contains(p)).collect();
    let poles = (0..m.pos.len()).filter(|&v| inside[v] && val[v] != 4).count();
    let mut edges = 0; let mut aligned = 0;
    for (a, b) in m.edges() { if !(inside[a as usize] && inside[b as usize]) { continue; } edges += 1;
        let e = (m.pos[b as usize] - m.pos[a as usize]).normalize_or_zero(); let nn = n[a as usize];
        let reference = match g.kind { LoopKind::Joint => ax, _ => m.pos[a as usize] - c };
        let t = (reference - nn * reference.dot(nn)).normalize_or_zero(); let t2 = nn.cross(t);
        if e.dot(t).abs().max(e.dot(t2).abs()) > 20f32.to_radians().cos() { aligned += 1; } }
    // closed loops: start from in-band half-edges, keep those whose ring encircles the guide axis once.
    let mut rings: HashSet<Vec<u32>> = HashSet::new();
    for (h, e) in m.he.iter().enumerate() { if !inside[e.origin as usize] { continue; }
        if let Some(r) = trace_loop(m, h as u32, val, 400) {
            if r.iter().all(|&v| { let d = m.pos[v as usize] - c; match g.kind { LoopKind::Joint => d.dot(ax).abs() <= g.band * 1.5, _ => d.length() <= g.band * 1.6 } })
                && (winding(&r, m, c, ax).abs() - std::f32::consts::TAU).abs() < 0.5 { let mut k = r.clone(); k.sort(); rings.insert(k); } } }
    GuideScore { label: g.label.clone(), kind: g.kind, edges, aligned: if edges == 0 { 0.0 } else { aligned as f32 / edges as f32 }, poles, closed_loops: rings.len() }
}

pub fn measure(m: &PolyMesh, flow: &FlowPlan, src: &SurfaceIndex) -> TopologyStats {
    let val = valences(m); let n = m.vertex_normals();
    let irregular = val.iter().filter(|&&v| v != 4).count();
    let guides: Vec<GuideScore> = flow.loops.iter().map(|g| score_guide(m, g, &val, &n)).collect();
    let in_band: Vec<bool> = m.pos.iter().map(|&p| flow.loops.iter().any(|g| g.contains(p))).collect();
    let band_vertices = in_band.iter().filter(|&&b| b).count();
    let band_poles = (0..m.pos.len()).filter(|&v| in_band[v] && val[v] != 4).count();
    let joints: Vec<&GuideScore> = guides.iter().filter(|g| g.kind == LoopKind::Joint).collect();
    let jw: usize = joints.iter().map(|g| g.edges).sum();
    let joint_alignment = if jw == 0 { 1.0 } else { joints.iter().map(|g| g.aligned * g.edges as f32).sum::<f32>() / jw as f32 };
    let face: Vec<&GuideScore> = guides.iter().filter(|g| g.kind != LoopKind::Joint).collect();
    let devs: Vec<f32> = m.pos.iter().map(|&p| src.closest(p).dist).collect();
    let es = m.edges(); let mean_edge = es.iter().map(|&(a, b)| m.pos[a as usize].distance(m.pos[b as usize])).sum::<f32>() / es.len().max(1) as f32;
    TopologyStats { vertices: m.pos.len(), faces: m.faces.len(), quads: m.faces.iter().filter(|f| f.len() == 4).count(), irregular, irregular_ratio: irregular as f32 / m.pos.len().max(1) as f32,
        max_valence: *val.iter().max().unwrap_or(&0), band_vertices, band_poles, band_pole_ratio: band_poles as f32 / band_vertices.max(1) as f32, joint_alignment,
        joints_with_closed_loop: joints.iter().filter(|g| g.closed_loops > 0).count(), joints: joints.len(),
        face_rings_closed: face.iter().filter(|g| g.closed_loops > 0).count(), face_rings: face.len(),
        mean_deviation: devs.iter().sum::<f32>() / devs.len().max(1) as f32, max_deviation: devs.iter().cloned().fold(0.0, f32::max), mean_edge, guides }
}

/// Mean edge length of edges whose midpoint lies within `r` of `c`.
pub fn mean_edge_near(m: &PolyMesh, c: Vec3, r: f32) -> Option<f32> {
    let l: Vec<f32> = m.edges().iter().filter(|&&(a, b)| ((m.pos[a as usize] + m.pos[b as usize]) * 0.5).distance(c) < r).map(|&(a, b)| m.pos[a as usize].distance(m.pos[b as usize])).collect();
    if l.is_empty() { None } else { Some(l.iter().sum::<f32>() / l.len() as f32) }
}
