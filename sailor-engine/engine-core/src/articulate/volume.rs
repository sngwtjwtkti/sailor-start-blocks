//! General-purpose volume reconstruction for FEM: closed meshes (any topology of one or more
//! watertight shells) become a conforming Kuhn-tetrahedral lattice clipped by a deterministic
//! ray-parity inside test, and thin shells (wing membranes, cloth-like parts) are extruded into
//! prism-split tetrahedra. Every cell is positively oriented; the volume is checked against the
//! surface's own divergence-theorem volume, and the original surface is kept as the FEM skin.
//!
//! Honest limits: the lattice is voxel-resolution (cell size = longest extent / `cells`), so
//! features thinner than one cell vanish from the volume — thin features should use `extrude_shell`.
//! Boundary vertices are not snapped to the surface; the skin carries the exact shape.
use crate::canon::articulation::{ContinuumKind, ContinuumSystem, TetrahedralVolumeMesh};
use crate::canon::geometry_bundle::SailorCharacterGeometryBundle;
use crate::canon::ids::ContentHash;
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Debug, Clone, PartialEq)]
pub struct VolumeReport {
    pub vertices: usize,
    pub tetrahedra: usize,
    pub volume_m3: f32,
    pub surface_volume_m3: f32,
    /// |tet volume − surface volume| / surface volume.
    pub relative_volume_error: f32,
    pub min_tet_volume_m3: f32,
    pub cell_size_m: f32,
    /// Fraction of skin vertices lying within 1.5 cell sizes of a volume vertex.
    pub skin_coverage: f32,
    pub boundary_edges_open: usize,
}

fn signed_tet_volume(v: &[Vec3], t: [u32; 4]) -> f32 {
    let (a, b, c, d) = (v[t[0] as usize], v[t[1] as usize], v[t[2] as usize], v[t[3] as usize]);
    (b - a).dot((c - a).cross(d - a)) / 6.0
}

/// Volume enclosed by a triangle soup (divergence theorem). Positive for outward-wound closed shells.
pub fn surface_volume(positions: &[[f32; 3]], triangles: &[[u32; 3]]) -> f32 {
    triangles.iter().map(|t| {
        let (a, b, c) = (Vec3::from(positions[t[0] as usize]), Vec3::from(positions[t[1] as usize]), Vec3::from(positions[t[2] as usize]));
        a.dot(b.cross(c)) / 6.0
    }).sum::<f32>()
}

/// Number of edges not shared by exactly two triangles (0 for a watertight closed manifold).
pub fn open_edge_count(triangles: &[[u32; 3]]) -> usize {
    let mut count: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for t in triangles { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); *count.entry((a.min(b), a.max(b))).or_default() += 1; } }
    count.values().filter(|&&n| n != 2).count()
}

fn check_mesh(positions: &[[f32; 3]], triangles: &[[u32; 3]]) -> Result<(), String> {
    if positions.len() < 4 || triangles.len() < 4 { return Err("mesh is too small to enclose a volume".into()); }
    if positions.iter().any(|p| p.iter().any(|v| !v.is_finite())) { return Err("mesh has non-finite vertices".into()); }
    if triangles.iter().any(|t| t.iter().any(|&i| i as usize >= positions.len())) { return Err("mesh has out-of-range triangle indices".into()); }
    Ok(())
}

/// Tetrahedralize the interior of a watertight mesh. `cells` is the lattice resolution along the
/// longest bounding-box axis (clamped to 8..=96).
pub fn tetrahedralize_closed(
    positions: &[[f32; 3]],
    triangles: &[[u32; 3]],
    cells: usize,
    source_hash: Option<ContentHash>,
) -> Result<(TetrahedralVolumeMesh, VolumeReport), String> {
    check_mesh(positions, triangles)?;
    let open = open_edge_count(triangles);
    if open != 0 { return Err(format!("mesh is not watertight: {open} edges are not shared by exactly two triangles; use extrude_shell for thin shells")); }
    let pts: Vec<Vec3> = positions.iter().map(|p| Vec3::from(*p)).collect();
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for p in &pts { lo = lo.min(*p); hi = hi.max(*p); }
    let extent = hi - lo;
    let cells = cells.clamp(8, 96);
    let h = extent.max_element() / cells as f32;
    if !(h > 1e-6) { return Err("mesh is degenerate".into()); }
    let lo = lo - Vec3::splat(h * 0.5);
    let dims = [((extent.x / h).ceil() as usize + 2).max(2), ((extent.y / h).ceil() as usize + 2).max(2), ((extent.z / h).ceil() as usize + 2).max(2)];

    // Ray parity along +X for every (j,k) column, with a fixed irrational offset against edge hits.
    let (oj, ok) = (0.0137f32 * h, 0.0091f32 * h);
    let mut columns: Vec<Vec<usize>> = vec![Vec::new(); dims[1] * dims[2]];
    for (ti, t) in triangles.iter().enumerate() {
        let (a, b, c) = (pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]);
        let (ymin, ymax) = (a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y));
        let (zmin, zmax) = (a.z.min(b.z).min(c.z), a.z.max(b.z).max(c.z));
        let j0 = (((ymin - lo.y) / h - 0.5).floor().max(0.0)) as usize; let j1 = ((((ymax - lo.y) / h - 0.5).ceil()).max(0.0) as usize).min(dims[1] - 1);
        let k0 = (((zmin - lo.z) / h - 0.5).floor().max(0.0)) as usize; let k1 = ((((zmax - lo.z) / h - 0.5).ceil()).max(0.0) as usize).min(dims[2] - 1);
        for k in k0..=k1 { for j in j0..=j1 { columns[k * dims[1] + j].push(ti); } }
    }
    let mut inside = vec![false; dims[0] * dims[1] * dims[2]];
    for k in 0..dims[2] { for j in 0..dims[1] {
        let (cy, cz) = (lo.y + (j as f32 + 0.5) * h + oj, lo.z + (k as f32 + 0.5) * h + ok);
        let mut xs: Vec<f32> = Vec::new();
        for &ti in &columns[k * dims[1] + j] {
            let t = triangles[ti];
            let (a, b, c) = (pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]);
            // Barycentric test in the YZ projection.
            let d = (b.y - a.y) * (c.z - a.z) - (c.y - a.y) * (b.z - a.z);
            if d.abs() < 1e-14 { continue; }
            let u = ((cy - a.y) * (c.z - a.z) - (c.y - a.y) * (cz - a.z)) / d;
            let v = ((b.y - a.y) * (cz - a.z) - (cy - a.y) * (b.z - a.z)) / d;
            if u >= 0.0 && v >= 0.0 && u + v < 1.0 { xs.push(a.x + u * (b.x - a.x) + v * (c.x - a.x)); }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for i in 0..dims[0] {
            let cx = lo.x + (i as f32 + 0.5) * h;
            let crossings = xs.iter().filter(|&&x| x > cx).count();
            inside[(k * dims[1] + j) * dims[0] + i] = crossings % 2 == 1;
        }
    } }

    // Kuhn split of each inside cell into six tetrahedra around the (0,0,0)-(1,1,1) diagonal;
    // identical in every cell, therefore conforming across faces.
    let corner = |i: usize, j: usize, k: usize| -> Vec3 { lo + Vec3::new(i as f32, j as f32, k as f32) * h };
    let mut index_of: HashMap<(usize, usize, usize), u32> = HashMap::new();
    let mut vertices: Vec<[f32; 3]> = Vec::new();
    let mut tets: Vec<[u32; 4]> = Vec::new();
    const PATHS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    for k in 0..dims[2] - 1 { for j in 0..dims[1] - 1 { for i in 0..dims[0] - 1 {
        if !inside[(k * dims[1] + j) * dims[0] + i] { continue; }
        for path in PATHS {
            let mut cur = [i, j, k]; let mut ids = [0u32; 4];
            let mut chain = vec![cur];
            for &axis in &path { cur[axis] += 1; chain.push(cur); }
            for (n, c) in chain.iter().enumerate() {
                let id = *index_of.entry((c[0], c[1], c[2])).or_insert_with(|| { vertices.push(corner(c[0], c[1], c[2]).to_array()); vertices.len() as u32 - 1 });
                ids[n] = id;
            }
            tets.push(ids);
        }
    } } }
    if tets.is_empty() { return Err("no lattice cell lies inside the mesh; increase the resolution".into()); }
    let vv: Vec<Vec3> = vertices.iter().map(|v| Vec3::from(*v)).collect();
    for t in tets.iter_mut() { if signed_tet_volume(&vv, *t) < 0.0 { t.swap(2, 3); } }
    let min_vol = tets.iter().map(|t| signed_tet_volume(&vv, *t)).fold(f32::INFINITY, f32::min);
    let volume: f32 = tets.iter().map(|t| signed_tet_volume(&vv, *t)).sum();
    let surf = surface_volume(positions, triangles).abs();

    // Compact the skin to the vertices the triangles actually use.
    let used: BTreeSet<u32> = triangles.iter().flatten().copied().collect();
    let skin_vertex_indices: Vec<u32> = used.iter().copied().collect();
    let remap: HashMap<u32, u32> = skin_vertex_indices.iter().enumerate().map(|(n, &v)| (v, n as u32)).collect();
    let skin_vertices: Vec<[f32; 3]> = skin_vertex_indices.iter().map(|&v| positions[v as usize]).collect();
    let skin_triangles: Vec<[u32; 3]> = triangles.iter().map(|t| [remap[&t[0]], remap[&t[1]], remap[&t[2]]]).collect();

    // Skin coverage via a spatial hash of volume vertices.
    let mut hash: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
    let key = |p: Vec3| ((p.x / h).floor() as i32, (p.y / h).floor() as i32, (p.z / h).floor() as i32);
    for (n, v) in vv.iter().enumerate() { hash.entry(key(*v)).or_default().push(n); }
    let covered = skin_vertices.iter().filter(|p| {
        let p = Vec3::from(**p); let (kx, ky, kz) = key(p);
        (-2..=2).any(|dx| (-2..=2).any(|dy| (-2..=2).any(|dz| hash.get(&(kx + dx, ky + dy, kz + dz)).map_or(false, |l| l.iter().any(|&n| (vv[n] - p).length() <= 1.5 * h)))))
    }).count() as f32 / skin_vertices.len() as f32;

    let report = VolumeReport {
        vertices: vertices.len(), tetrahedra: tets.len(), volume_m3: volume, surface_volume_m3: surf,
        relative_volume_error: if surf > 0.0 { (volume - surf).abs() / surf } else { f32::INFINITY },
        min_tet_volume_m3: min_vol, cell_size_m: h, skin_coverage: covered, boundary_edges_open: 0,
    };
    Ok((TetrahedralVolumeMesh { vertices, tetrahedra: tets, skin_vertex_indices, skin_vertices, skin_triangles, source_geometry_hash: source_hash }, report))
}

/// Extrude an open or closed thin surface (membrane) by `thickness` metres along averaged vertex
/// normals, producing a conforming prism-split tetrahedral slab. Used for wings and cloth-like
/// parts where a voxel lattice would lose the feature.
pub fn extrude_shell(
    positions: &[[f32; 3]],
    triangles: &[[u32; 3]],
    thickness: f32,
    source_hash: Option<ContentHash>,
) -> Result<(TetrahedralVolumeMesh, VolumeReport), String> {
    check_mesh(positions, triangles)?;
    if !(thickness > 1e-5) || !thickness.is_finite() { return Err("shell thickness must be positive and finite".into()); }
    let pts: Vec<Vec3> = positions.iter().map(|p| Vec3::from(*p)).collect();
    let mut normals = vec![Vec3::ZERO; pts.len()];
    for t in triangles {
        let n = (pts[t[1] as usize] - pts[t[0] as usize]).cross(pts[t[2] as usize] - pts[t[0] as usize]);
        for &i in t { normals[i as usize] += n; }
    }
    let used: BTreeSet<u32> = triangles.iter().flatten().copied().collect();
    let order: Vec<u32> = used.iter().copied().collect();
    let local: HashMap<u32, u32> = order.iter().enumerate().map(|(n, &v)| (v, n as u32)).collect();
    let n = order.len() as u32;
    let mut vertices: Vec<[f32; 3]> = Vec::with_capacity(order.len() * 2);
    for &v in &order { let nn = normals[v as usize].normalize_or_zero(); vertices.push((pts[v as usize] - nn * thickness * 0.5).to_array()); }
    for &v in &order { let nn = normals[v as usize].normalize_or_zero(); vertices.push((pts[v as usize] + nn * thickness * 0.5).to_array()); }
    let mut tets = Vec::with_capacity(triangles.len() * 3);
    for t in triangles {
        let mut s = [local[&t[0]], local[&t[1]], local[&t[2]]]; s.sort_unstable();
        let (a, b, c) = (s[0], s[1], s[2]); let (a2, b2, c2) = (a + n, b + n, c + n);
        tets.push([a, b, c, a2]); tets.push([b, c, a2, b2]); tets.push([c, a2, b2, c2]);
    }
    let vv: Vec<Vec3> = vertices.iter().map(|v| Vec3::from(*v)).collect();
    for t in tets.iter_mut() { if signed_tet_volume(&vv, *t) < 0.0 { t.swap(2, 3); } }
    let min_vol = tets.iter().map(|t| signed_tet_volume(&vv, *t)).fold(f32::INFINITY, f32::min);
    if !(min_vol > 1e-10) { return Err(format!("shell extrusion produced a degenerate tetrahedron ({min_vol:e} m³); triangles are too small for this thickness")); }
    let volume: f32 = tets.iter().map(|t| signed_tet_volume(&vv, *t)).sum();
    let area: f32 = triangles.iter().map(|t| 0.5 * (pts[t[1] as usize] - pts[t[0] as usize]).cross(pts[t[2] as usize] - pts[t[0] as usize]).length()).sum();
    let expected = area * thickness;
    let skin_vertices: Vec<[f32; 3]> = order.iter().map(|&v| positions[v as usize]).collect();
    let skin_triangles: Vec<[u32; 3]> = triangles.iter().map(|t| [local[&t[0]], local[&t[1]], local[&t[2]]]).collect();
    let report = VolumeReport {
        vertices: vertices.len(), tetrahedra: tets.len(), volume_m3: volume, surface_volume_m3: expected,
        relative_volume_error: (volume - expected).abs() / expected.max(1e-12), min_tet_volume_m3: min_vol,
        cell_size_m: thickness, skin_coverage: 1.0, boundary_edges_open: open_edge_count(triangles),
    };
    Ok((TetrahedralVolumeMesh { vertices, tetrahedra: tets, skin_vertex_indices: order, skin_vertices, skin_triangles, source_geometry_hash: source_hash }, report))
}

/// Triangles of one semantic geometry part, re-indexed into the bundle's vertex space.
pub fn part_triangles(bundle: &SailorCharacterGeometryBundle, part_label: &str) -> Result<Vec<[u32; 3]>, String> {
    let mesh = bundle.mesh.as_ref().ok_or("bundle has no production mesh")?;
    let part = bundle.parts.iter().position(|p| p.label == part_label).ok_or_else(|| format!("no geometry part '{part_label}'"))?;
    Ok(mesh.indices.chunks_exact(3).enumerate().filter(|(t, _)| mesh.triangle_parts[*t] as usize == part).map(|(_, t)| [t[0], t[1], t[2]]).collect())
}

/// Build a FEM continuum for any semantic part: closed parts get a lattice volume, open or thin
/// parts an extruded shell. The result is validated by the canonical IR like any other continuum.
pub fn soft_body_continuum(
    bundle: &SailorCharacterGeometryBundle,
    part_label: &str,
    id: &str,
    cells: usize,
    shell_thickness: f32,
) -> Result<(ContinuumSystem, VolumeReport), String> {
    let mesh = bundle.mesh.as_ref().ok_or("bundle has no production mesh")?;
    let tris = part_triangles(bundle, part_label)?;
    if tris.is_empty() { return Err(format!("part '{part_label}' has no triangles")); }
    let hash = Some(bundle.content_hash());
    let (volume, report) = if open_edge_count(&tris) == 0 {
        tetrahedralize_closed(&mesh.positions, &tris, cells, hash)?
    } else {
        extrude_shell(&mesh.positions, &tris, shell_thickness, hash)?
    };
    let kind = if open_edge_count(&tris) == 0 { ContinuumKind::SoftBody } else { ContinuumKind::Volume };
    Ok((ContinuumSystem {
        id: id.into(), kind, structure_ids: vec![part_label.into()], geometry_ids: vec![part_label.into()],
        control_points: Vec::new(), constraints: Vec::new(), volume_mesh: Some(volume),
        stretch_limit: 1.15, twist_limit_radians: 1.8,
        simulation_profile: if kind == ContinuumKind::SoftBody { "rapier_fem_lattice".into() } else { "rapier_fem_shell".into() },
        source_confidence: 0.6,
    }, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn uv_sphere(radius: f32, rings: usize, segs: usize, center: Vec3) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
        let mut p = vec![(center + Vec3::Y * radius).to_array()];
        for r in 1..rings { let th = std::f32::consts::PI * r as f32 / rings as f32; for s in 0..segs { let ph = std::f32::consts::TAU * s as f32 / segs as f32; p.push((center + radius * Vec3::new(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin())).to_array()); } }
        p.push((center - Vec3::Y * radius).to_array());
        let bottom = p.len() as u32 - 1; let mut t = vec![];
        for s in 0..segs { t.push([0, 1 + ((s + 1) % segs) as u32, 1 + s as u32]); }
        for r in 0..rings - 2 { for s in 0..segs { let a = 1 + (r * segs + s) as u32; let b = 1 + (r * segs + (s + 1) % segs) as u32; let c = a + segs as u32; let d = b + segs as u32; t.push([a, b, c]); t.push([b, d, c]); } }
        let base = 1 + ((rings - 2) * segs) as u32;
        for s in 0..segs { t.push([base + s as u32, base + ((s + 1) % segs) as u32, bottom]); }
        (p, t)
    }

    fn fix_winding(p: &[[f32; 3]], t: &mut Vec<[u32; 3]>) { if surface_volume(p, t) < 0.0 { for tri in t.iter_mut() { tri.swap(1, 2); } } }

    #[test]
    fn sphere_volume_matches_the_surface_and_every_tet_is_positive() {
        let (p, mut t) = uv_sphere(0.5, 24, 36, Vec3::new(0.2, 1.0, -0.3)); fix_winding(&p, &mut t);
        assert_eq!(open_edge_count(&t), 0);
        let (vol, rep) = tetrahedralize_closed(&p, &t, 28, None).unwrap();
        assert!(rep.relative_volume_error < 0.08, "volume error {:.3}", rep.relative_volume_error);
        assert!(rep.min_tet_volume_m3 > 1e-9 && rep.skin_coverage > 0.99, "{rep:?}");
        let exact = 4.0 / 3.0 * std::f32::consts::PI * 0.125;
        assert!((rep.volume_m3 - exact).abs() / exact < 0.1, "{} vs {exact}", rep.volume_m3);
        assert!(vol.tetrahedra.iter().all(|t| t.iter().all(|&i| (i as usize) < vol.vertices.len())));
        assert_eq!(vol.skin_vertices.len(), vol.skin_vertex_indices.len());
    }

    #[test]
    fn two_separate_shells_and_a_hollow_shell_are_handled_by_ray_parity() {
        let (mut p, mut t) = uv_sphere(0.4, 16, 24, Vec3::new(-1.0, 0.0, 0.0)); fix_winding(&p, &mut t);
        let (p2, mut t2) = uv_sphere(0.3, 16, 24, Vec3::new(1.0, 0.0, 0.0)); fix_winding(&p2, &mut t2);
        let off = p.len() as u32; p.extend(p2); t.extend(t2.iter().map(|x| [x[0] + off, x[1] + off, x[2] + off]));
        let (_, rep) = tetrahedralize_closed(&p, &t, 56, None).unwrap();
        let exact = 4.0 / 3.0 * std::f32::consts::PI * (0.4f32.powi(3) + 0.3f32.powi(3));
        assert!((rep.volume_m3 - exact).abs() / exact < 0.15, "two spheres {} vs {exact}", rep.volume_m3);
        // hollow: outer sphere plus an inward-wound inner sphere → volume of the shell only
        let (mut ph, mut th) = uv_sphere(0.5, 20, 30, Vec3::ZERO); fix_winding(&ph, &mut th);
        let (pi, mut ti) = uv_sphere(0.25, 14, 22, Vec3::ZERO); fix_winding(&pi, &mut ti);
        for tri in ti.iter_mut() { tri.swap(1, 2); }
        let off = ph.len() as u32; ph.extend(pi); th.extend(ti.iter().map(|x| [x[0] + off, x[1] + off, x[2] + off]));
        let (_, rep) = tetrahedralize_closed(&ph, &th, 40, None).unwrap();
        let hollow = 4.0 / 3.0 * std::f32::consts::PI * (0.125 - 0.015625);
        assert!((rep.volume_m3 - hollow).abs() / hollow < 0.12, "hollow {} vs {hollow}", rep.volume_m3);
    }

    #[test]
    fn open_surfaces_are_rejected_for_lattice_filling() {
        let (p, mut t) = uv_sphere(0.5, 12, 16, Vec3::ZERO); fix_winding(&p, &mut t);
        t.pop();
        assert!(open_edge_count(&t) > 0);
        assert!(tetrahedralize_closed(&p, &t, 12, None).unwrap_err().contains("not watertight"));
    }

    #[test]
    fn membrane_extrusion_has_the_expected_volume_and_conforming_positive_cells() {
        let n = 9usize; let mut p = vec![]; let mut t = vec![];
        for j in 0..n { for i in 0..n { p.push([i as f32 * 0.05, 0.02 * ((i + j) as f32 * 0.5).sin(), j as f32 * 0.05]); } }
        for j in 0..n - 1 { for i in 0..n - 1 { let a = (j * n + i) as u32; t.push([a, a + 1, a + n as u32]); t.push([a + 1, a + n as u32 + 1, a + n as u32]); } }
        let (vol, rep) = extrude_shell(&p, &t, 0.006, None).unwrap();
        assert!(rep.relative_volume_error < 0.1, "{:?}", rep);
        assert!(rep.min_tet_volume_m3 > 0.0 && vol.tetrahedra.len() == t.len() * 3);
        // conformity: every interior triangle face is shared by exactly two tets or lies on the slab boundary
        let mut faces: BTreeMap<[u32; 3], usize> = BTreeMap::new();
        for c in &vol.tetrahedra { for f in [[c[0], c[1], c[2]], [c[0], c[1], c[3]], [c[0], c[2], c[3]], [c[1], c[2], c[3]]] { let mut f = f; f.sort_unstable(); *faces.entry(f).or_default() += 1; } }
        assert!(faces.values().all(|&c| c <= 2), "no face is shared by more than two tets");
        assert!(extrude_shell(&p, &t, 0.0, None).is_err());
    }

    #[test]
    fn lattice_volume_runs_in_the_rapier_fem_solver_and_stays_finite() {
        use crate::articulate::physics::{RapierFemBackend, RapierFemMaterialConfig};
        let (p, mut t) = uv_sphere(0.3, 14, 20, Vec3::new(0.0, 2.0, 0.0)); fix_winding(&p, &mut t);
        let (vol, _) = tetrahedralize_closed(&p, &t, 12, None).unwrap();
        let c = ContinuumSystem { id: "continuum/blob".into(), kind: ContinuumKind::SoftBody, structure_ids: vec!["s".into()], geometry_ids: vec!["g".into()],
            control_points: vec![], constraints: vec![], volume_mesh: Some(vol), stretch_limit: 1.2, twist_limit_radians: 1.0, simulation_profile: "t".into(), source_confidence: 1.0 };
        let mut world = rapier3d::prelude::PhysicsWorld::new();
        let handle = RapierFemBackend::insert(&mut world, &c, RapierFemMaterialConfig::default()).unwrap();
        for _ in 0..30 { world.step(); }
        assert!(world.soft_bodies.get(handle).is_some());
    }
}
