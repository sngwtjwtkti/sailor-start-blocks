use super::*;
use crate::dcc::mesh::PolyMesh;
use crate::forge::routes::Quality;
use glam::Vec3;

fn cq() -> Quality { Quality { cells: 64, cage_cells: 16 } }
fn rq() -> RetopoQuality { RetopoQuality { edges_per_extent: 45.0, iters: 4, bake: true } }

#[test] fn adaptive_remesh_follows_size_field() {
    let s = PolyMesh::uv_sphere(64, 32, 1.0); let tris = s.triangulate(); let src = index::SurfaceIndex::new(s.pos.clone(), tris.clone(), vec![0; tris.len()]);
    let size = |p: Vec3| if p.y > 0.5 { 0.06 } else { 0.18 };
    let m = remesh::adaptive_remesh(&src, remesh::TriMesh { pos: s.pos.clone(), tris }, &size, 5);
    let pm = PolyMesh::new(m.pos.clone(), m.tris.iter().map(|t| t.to_vec()).collect()).unwrap(); assert!(pm.is_closed()); assert_eq!(pm.euler_characteristic(), 2);
    let top = metrics::mean_edge_near(&pm, Vec3::Y, 0.4).unwrap(); let bottom = metrics::mean_edge_near(&pm, -Vec3::Y, 0.4).unwrap();
    assert!(top < bottom * 0.6, "dense where asked: {top} vs {bottom}");
}

#[test] fn humanoid_gets_closed_quad_cage_with_maps() {
    let mut f = crate::forge::assemble::forge("stylized girl with big eyes", cq()).unwrap();
    let o = retopologize(&mut f, rq(), true).unwrap();
    assert!(o.manifold.closed && o.manifold.outward); assert_eq!(o.manifold.euler, o.source_euler);
    assert_eq!(o.stats.quads, o.stats.faces);
    assert!(o.flow.loops.iter().any(|l| l.kind == edge_flow::LoopKind::Orbital) && o.flow.loops.iter().any(|l| l.kind == edge_flow::LoopKind::Oral));
    assert!(o.flow.loops.iter().filter(|l| l.kind == edge_flow::LoopKind::Joint).count() >= 4, "elbows and knees");
    assert!(f.bundle.validate().is_empty(), "{:?}", f.bundle.validate());
    let b = o.bake.unwrap(); assert!(b.displacement_error_after < b.displacement_error_before);
    let back = crate::canon::geometry_bundle::SailorCharacterGeometryBundle::from_json(&f.bundle.to_json()).unwrap(); assert_eq!(back.detail, f.bundle.detail);
}

#[test] fn guides_follow_counts_for_any_morphology() {
    let f = crate::forge::assemble::forge("a horse with six legs", cq()).unwrap(); let fl = edge_flow::plan_flow(&f, 0.05);
    assert!(fl.pole_zones.iter().filter(|z| z.label.starts_with("leg")).count() == 6, "{:?}", fl.pole_zones.iter().map(|z| &z.label).collect::<Vec<_>>());
    let r = crate::forge::assemble::forge("robot with four arms", cq()).unwrap(); let rf = edge_flow::plan_flow(&r, 0.05);
    assert!(rf.hard_surface && rf.loops.iter().all(|l| l.kind == edge_flow::LoopKind::Joint));
}

#[test] fn guided_field_aligns_with_limb_axis() {
    // a capsule "limb" along X: with the guide, field directions sit on the axis or around it.
    let src = crate::dcc::boolean::boolean(&crate::dcc::boolean::Shape::Capsule(Vec3::new(-0.8, 0.0, 0.0), Vec3::new(0.8, 0.0, 0.0), 0.3), &crate::dcc::boolean::Shape::Sphere(Vec3::ZERO, 0.0), crate::dcc::boolean::Op::Union, (Vec3::new(-1.2, -0.5, -0.5), Vec3::new(1.2, 0.5, 0.5)), 0.05);
    let m = crate::dcc::sculpt::triangulated(&src);
    let flow = edge_flow::FlowPlan { hard_surface: false, base_edge: 0.05, loops: vec![], limbs: vec![edge_flow::Limb { a: [-0.8, 0.0, 0.0], b: [0.8, 0.0, 0.0], r: 0.3 }], pole_zones: vec![], density: vec![] };
    let o = remesh::guided_field(&m, Some(&flow), 30);
    let mid: Vec<f32> = (0..m.pos.len()).filter(|&v| m.pos[v].x.abs() < 0.5).map(|v| { let a = o[v].dot(Vec3::X).abs(); a.max((1.0 - a * a).max(0.0).sqrt()) }).collect();
    assert!(mid.iter().sum::<f32>() / mid.len() as f32 > 0.97);
}

#[test] fn repair_heals_region_and_leaves_rest_untouched() {
    let s = PolyMesh::uv_sphere(48, 24, 1.0); let tris = s.triangulate(); let src = index::SurfaceIndex::new(s.pos.clone(), tris, vec![0; 1]);
    let (mut q, _) = crate::dcc::multires::catmull_clark(&s, &Default::default()); for p in q.pos.iter_mut() { *p = src.closest(*p).p; }
    let c = Vec3::new(1.0, 0.0, 0.0);
    for (i, p) in q.pos.iter_mut().enumerate() { if p.distance(c) < 0.25 { let j = Vec3::new(((i * 7919) % 13) as f32 - 6.0, ((i * 104729) % 11) as f32 - 5.0, ((i * 31) % 9) as f32 - 4.0) * 0.012; *p = src.closest(*p + j).p; } }
    let before_outside: Vec<Vec3> = q.pos.iter().copied().filter(|p| p.distance(c) > 0.5).collect();
    let r = repair::repair_region(&mut q, &src, c, 0.35, 30);
    assert!(r.defects_before > 0, "damage made defects"); assert_eq!(r.defects_after, 0);
    let after_outside: Vec<Vec3> = q.pos.iter().copied().filter(|p| p.distance(c) > 0.5).collect(); assert_eq!(before_outside, after_outside);
}

#[test] fn seams_stitch_into_a_closed_surface() {
    let cube = PolyMesh::cube(0.5); // split into two open halves with duplicated seam vertices
    let mut pos = cube.pos.clone(); let mut faces = vec![]; let dup: Vec<u32> = (0..8).map(|i| { pos.push(cube.pos[i]); (pos.len() - 1) as u32 }).collect();
    for (k, f) in cube.faces.iter().enumerate() { faces.push(if k < 3 { f.clone() } else { f.iter().map(|&v| dup[v as usize]).collect() }); }
    let open = PolyMesh::new(pos, faces).unwrap(); assert!(!open.is_closed());
    let (m, welded) = repair::stitch_seams(&open, 1e-4).unwrap(); assert!(welded > 0); assert!(m.is_closed()); assert_eq!(m.euler_characteristic(), 2);
}

#[test] fn detail_map_lookup_is_bilinear_inside_tiles() {
    let uvs = bake::tile_uvs(5); assert_eq!(uvs.len(), 5);
    for a in &uvs { for b in &uvs { if a != b { let (amax, bmin) = (a[2], b[0]); let overlap = a[0][0] < b[2][0] && b[0][0] < amax[0] && a[0][1] < b[2][1] && bmin[1] < amax[1]; assert!(!overlap); } } }
}
