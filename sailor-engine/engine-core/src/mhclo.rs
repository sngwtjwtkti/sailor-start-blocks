//! MakeHuman proxy fitting (.mhclo + .obj, CC0 assets): hair, eyes, eyebrows, eyelashes, teeth and clothes that are bound to the
//! MPFB2/MakeHuman base mesh by barycentric weights, so they follow ANY body shape of that mesh (including Anny) with no simulation.
//! Each asset vertex = w1*body[a] + w2*body[b] + w3*body[c] + offset * scale, where scale comes from the body's own proportions.
use glam::Vec3;

#[derive(Clone, Debug)]
pub enum Bind { Exact(u32), Tri([u32; 3], [f32; 3], Vec3) }
#[derive(Clone, Debug, Default)]
pub struct Mhclo { pub name: String, pub obj_file: String, pub material: String, pub scale: [Option<(u32, u32, f32)>; 3], pub binds: Vec<Bind> }

pub fn parse(txt: &str) -> Result<Mhclo, String> {
    let mut m = Mhclo::default(); let mut in_verts = false;
    for line in txt.lines() { let l = line.trim(); if l.is_empty() || l.starts_with('#') { continue; }
        let w: Vec<&str> = l.split_whitespace().collect();
        if in_verts && w[0].chars().next().map_or(false, |c| c.is_ascii_alphabetic()) { match w[0] { "material" => m.material = w[1].into(), _ => {} } continue; } // keys may follow the vertex block
        if in_verts { match w.len() {
            1 => m.binds.push(Bind::Exact(w[0].parse().map_err(|_| format!("bad vertex line: {l}"))?)),
            9 => { let p = |i: usize| w[i].parse::<f32>().map_err(|_| format!("bad number in: {l}"));
                m.binds.push(Bind::Tri([p(0)? as u32, p(1)? as u32, p(2)? as u32], [p(3)?, p(4)?, p(5)?], Vec3::new(p(6)?, p(7)?, p(8)?))) }
            _ => return Err(format!("unexpected vertex line: {l}")) }
            continue; }
        match w[0] {
            "name" => m.name = w[1..].join(" "), "obj_file" => m.obj_file = w[1].into(), "material" => m.material = w[1].into(),
            "x_scale" | "y_scale" | "z_scale" if w.len() >= 4 => { let k = match w[0] { "x_scale" => 0, "y_scale" => 1, _ => 2 };
                m.scale[k] = Some((w[1].parse().map_err(|_| "bad scale")?, w[2].parse().map_err(|_| "bad scale")?, w[3].parse().map_err(|_| "bad scale")?)); }
            "verts" => in_verts = true, _ => {} } }
    if m.binds.is_empty() { return Err("mhclo has no vertex bindings".into()); }
    Ok(m)
}

/// Positions of every asset vertex (in the asset OBJ's vertex order) on `body` (the base mesh vertices, same indexing as MakeHuman's base).
pub fn fit(m: &Mhclo, body: &[Vec3]) -> Result<Vec<Vec3>, String> {
    let at = |i: u32| body.get(i as usize).copied().filter(|v| v.is_finite()).ok_or_else(|| format!("asset binds base vertex {i}, but the body has only {} vertices (different base mesh)", body.len()));
    let mut s = [1.0f32; 3];
    for k in 0..3 { if let Some((a, b, f)) = m.scale[k] { let (pa, pb) = (at(a)?, at(b)?); s[k] = (pa[k] - pb[k]).abs() / f.max(1e-9); } }
    let sc = Vec3::new(s[0], s[1], s[2]);
    m.binds.iter().map(|b| match b { Bind::Exact(i) => at(*i), Bind::Tri(v, w, o) => Ok(at(v[0])? * w[0] + at(v[1])? * w[1] + at(v[2])? * w[2] + *o * sc) }).collect()
}

/// A textured asset mesh: triangles with per-corner UVs (quads split), vertices keyed like the OBJ's `v` list so `fit` output applies directly.
#[derive(Clone, Debug, Default)]
pub struct Obj { pub v: Vec<Vec3>, pub vt: Vec<[f32; 2]>, pub tris: Vec<[(u32, u32); 3]> }
pub fn parse_obj(txt: &str) -> Obj {
    let mut o = Obj::default();
    for l in txt.lines() { let w: Vec<&str> = l.split_whitespace().collect(); match w.first() {
        Some(&"v") if w.len() >= 4 => o.v.push(Vec3::new(w[1].parse().unwrap_or(0.0), w[2].parse().unwrap_or(0.0), w[3].parse().unwrap_or(0.0))),
        Some(&"vt") if w.len() >= 3 => o.vt.push([w[1].parse().unwrap_or(0.0), w[2].parse().unwrap_or(0.0)]),
        Some(&"f") if w.len() >= 4 => { let c: Vec<(u32, u32)> = w[1..].iter().map(|s| { let mut p = s.split('/'); let a = p.next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(1) - 1; let b = p.next().and_then(|x| x.parse::<u32>().ok()).map_or(0, |x| x - 1); (a, b) }).collect();
            for k in 1..c.len() - 1 { o.tris.push([c[0], c[k], c[k + 1]]); } }
        _ => {} } }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn asset_follows_a_scaled_body() {
        let txt = "name cap\nobj_file cap.obj\nx_scale 0 1 2.0\ny_scale 2 0 2.0\nz_scale 0 1 2.0\nverts 0\n0 1 2 0.5 0.25 0.25 0.0 1.0 0.0\n2\n";
        let m = parse(txt).unwrap(); assert_eq!(m.binds.len(), 2);
        let base = |k: f32| vec![Vec3::new(-1.0, 0.0, 0.0) * k, Vec3::new(1.0, 0.0, 0.0) * k, Vec3::new(0.0, 2.0, 0.0) * k];
        let a = fit(&m, &base(1.0)).unwrap(); let b = fit(&m, &base(2.0)).unwrap();
        assert!((a[1] - Vec3::new(0.0, 2.0, 0.0)).length() < 1e-5, "exact bind");
        // body twice as wide: the whole asset, including its offset, doubles
        assert!((b[0] - a[0] * 2.0).length() < 1e-4, "{:?} vs {:?}", b[0], a[0]);
        assert!(fit(&m, &base(1.0)[..2]).is_err(), "a different base mesh is refused, not silently mis-fitted");
    }
    #[test]
    fn keys_after_the_vertex_block_are_not_vertices() {
        let m = parse("verts 0\nmaterial hat.mhmat\n0 1 2 1 0 0 0 0 0\n").unwrap(); assert_eq!(m.binds.len(), 1); assert_eq!(m.material, "hat.mhmat");
    }
    #[test]
    fn obj_quads_become_triangles_with_uvs() {
        let o = parse_obj("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nf 1/1 2/2 3/3 4/4\n");
        assert_eq!(o.tris.len(), 2); assert_eq!(o.tris[1][2], (3, 3));
    }
}
