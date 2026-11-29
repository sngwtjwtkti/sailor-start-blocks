//! UV layout: deterministic shelf packing of islands into UDIM tiles, overlap and density checks.
//! This packs islands that already exist; it does not cut or unwrap a mesh.
use serde::Serialize;

#[derive(Debug, Clone, Copy)]
pub struct Island { pub id: usize, pub w: f32, pub h: f32 }

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Placement { pub id: usize, pub tile: u32, pub u: f32, pub v: f32, pub w: f32, pub h: f32 }

/// UDIM number for a tile index laid out along U in rows of ten (1001, 1002, … 1010, 1011 …).
pub fn udim_number(tile_index: u32) -> u32 { 1001 + tile_index % 10 + 10 * (tile_index / 10) }
pub fn udim_of(u: f32, v: f32) -> u32 { 1001 + u.floor().max(0.0) as u32 + 10 * v.floor().max(0.0) as u32 }

/// Pack into as many unit tiles as needed. Heights descend within a shelf; ties break by id.
pub fn pack(islands: &[Island], padding: f32) -> Result<Vec<Placement>, String> {
    let limit = 1.0 - 2.0 * padding;
    for i in islands { if i.w > limit || i.h > limit || i.w <= 0.0 || i.h <= 0.0 { return Err(format!("island {} ({}×{}) does not fit a tile with padding {padding}", i.id, i.w, i.h)) } }
    let mut order: Vec<Island> = islands.to_vec();
    order.sort_by(|a, b| b.h.partial_cmp(&a.h).unwrap().then(a.id.cmp(&b.id)));
    let mut out = Vec::new();
    let (mut tile, mut x, mut y, mut shelf_h) = (0u32, padding, padding, 0.0f32);
    for i in order {
        if x + i.w + padding > 1.0 { x = padding; y += shelf_h + padding; shelf_h = 0.0 }
        if y + i.h + padding > 1.0 { tile += 1; x = padding; y = padding; shelf_h = 0.0 }
        out.push(Placement { id: i.id, tile: udim_number(tile), u: x, v: y, w: i.w, h: i.h });
        x += i.w + padding; shelf_h = shelf_h.max(i.h);
    }
    out.sort_by_key(|p| p.id);
    Ok(out)
}

/// True if any two placements in the same tile are closer than `padding` (or overlap).
pub fn has_overlap(ps: &[Placement], padding: f32) -> bool {
    for (a, pa) in ps.iter().enumerate() { for pb in &ps[a + 1..] {
        if pa.tile != pb.tile { continue }
        let sep_x = pa.u + pa.w + padding <= pb.u + 1e-6 || pb.u + pb.w + padding <= pa.u + 1e-6;
        let sep_y = pa.v + pa.h + padding <= pb.v + 1e-6 || pb.v + pb.h + padding <= pa.v + 1e-6;
        if !(sep_x || sep_y) { return true }
    } }
    false
}

pub fn in_tile_bounds(ps: &[Placement]) -> bool { ps.iter().all(|p| p.u >= 0.0 && p.v >= 0.0 && p.u + p.w <= 1.0 + 1e-6 && p.v + p.h <= 1.0 + 1e-6) }

/// Signed UV area of a triangle (negative = flipped).
pub fn tri_area(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 { 0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])) }

/// Fraction of triangles that are flipped or degenerate in UV space.
pub fn bad_triangle_fraction(uvs: &[[f32; 2]], tris: &[[u32; 3]]) -> f32 {
    if tris.is_empty() { return 0.0 }
    let bad = tris.iter().filter(|t| tri_area(uvs[t[0] as usize], uvs[t[1] as usize], uvs[t[2] as usize]) <= 1e-9).count();
    bad as f32 / tris.len() as f32
}

/// Texel-density spread: (max/min) of 3D-area / UV-area ratios across triangles; 1.0 is perfectly uniform.
pub fn density_spread(pos: &[[f32; 3]], uvs: &[[f32; 2]], tris: &[[u32; 3]]) -> f32 {
    let mut lo = f32::MAX; let mut hi = 0.0f32;
    for t in tris {
        let (p0, p1, p2) = (glam::Vec3::from(pos[t[0] as usize]), glam::Vec3::from(pos[t[1] as usize]), glam::Vec3::from(pos[t[2] as usize]));
        let a3 = 0.5 * (p1 - p0).cross(p2 - p0).length();
        let a2 = tri_area(uvs[t[0] as usize], uvs[t[1] as usize], uvs[t[2] as usize]).abs();
        if a3 < 1e-12 || a2 < 1e-12 { continue }
        let d = (a2 / a3).sqrt(); lo = lo.min(d); hi = hi.max(d);
    }
    if hi == 0.0 { 1.0 } else { hi / lo }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn islands(n: usize) -> Vec<Island> { (0..n).map(|i| Island { id: i, w: 0.15 + 0.05 * ((i * 7) % 5) as f32, h: 0.12 + 0.06 * ((i * 3) % 6) as f32 }).collect() }

    #[test]
    fn packing_has_no_overlap_stays_in_bounds_and_is_deterministic() {
        let isl = islands(40);
        let a = pack(&isl, 0.01).unwrap(); let b = pack(&isl, 0.01).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.len(), 40);
        assert!(!has_overlap(&a, 0.01), "islands overlap");
        assert!(in_tile_bounds(&a));
        let tiles: std::collections::BTreeSet<u32> = a.iter().map(|p| p.tile).collect();
        assert!(tiles.len() > 1 && tiles.contains(&1001), "uses several UDIM tiles: {tiles:?}");
    }

    #[test]
    fn oversized_island_is_rejected_and_overlap_is_detected() {
        assert!(pack(&[Island { id: 0, w: 1.2, h: 0.2 }], 0.01).is_err());
        let ps = [Placement { id: 0, tile: 1001, u: 0.1, v: 0.1, w: 0.3, h: 0.3 }, Placement { id: 1, tile: 1001, u: 0.35, v: 0.2, w: 0.3, h: 0.3 }];
        assert!(has_overlap(&ps, 0.01));
        let other = [ps[0], Placement { tile: 1002, ..ps[1] }];
        assert!(!has_overlap(&other, 0.01));
    }

    #[test]
    fn udim_numbering() {
        assert_eq!((udim_number(0), udim_number(9), udim_number(10)), (1001, 1010, 1011));
        assert_eq!((udim_of(0.5, 0.5), udim_of(1.5, 0.2), udim_of(0.1, 1.9)), (1001, 1002, 1011));
    }

    #[test]
    fn flipped_triangles_and_uniform_density_are_measured() {
        let uv = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
        let pos = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [2.0, 2.0, 0.0]];
        let tris = [[0u32, 1, 2], [1, 3, 2]];
        assert_eq!(bad_triangle_fraction(&uv, &tris), 0.0);
        assert!((density_spread(&pos, &uv, &tris) - 1.0).abs() < 1e-5);
        assert_eq!(bad_triangle_fraction(&uv, &[[0, 2, 1]]), 1.0, "reversed winding is flagged");
    }
}
