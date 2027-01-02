//! Sewing-pattern garments: reads a GarmentCode pattern specification (MIT-licensed pattern DSL, run as an asset step),
//! meshes every panel in 2D (spade constrained Delaunay, boundary edges kept so seams match vertex for vertex), places the
//! panels in 3D and drapes them onto the body with an XPBD solver (stretch, bend, seam closure, body collision, self-collision).
//! Each panel keeps its flat 2D layout as UVs, so tileable fabric materials map without distortion.
use glam::{Mat3, Vec2, Vec3};
use std::collections::HashMap;

#[derive(Clone, Debug)]
enum Curve { Line, Quad(Vec2), Cubic(Vec2, Vec2), Arc { r: f32, large: bool, sweep: bool } }
struct Edge { a: usize, b: usize, curve: Curve }
struct Panel { name: String, v: Vec<Vec2>, edges: Vec<Edge>, rot: Mat3, trans: Vec3 }

pub struct Garment {
    pub pos: Vec<Vec3>, pub rest: Vec<Vec3>, pub uv: Vec<[f32; 2]>, pub idx: Vec<u32>, pub panel_of: Vec<u16>,
    pub panel_names: Vec<String>, pub seams: Vec<(u32, u32)>,
}

fn rel_to_abs(s: Vec2, e: Vec2, r: Vec2) -> Vec2 { let d = e - s; let perp = Vec2::new(-d.y, d.x); s + d * r.x + perp * r.y }

fn eval(s: Vec2, e: Vec2, c: &Curve, t: f32) -> Vec2 {
    match c {
        Curve::Line => s.lerp(e, t),
        Curve::Quad(cp) => { let p = rel_to_abs(s, e, *cp); let u = 1.0 - t; s * u * u + p * 2.0 * u * t + e * t * t }
        Curve::Cubic(c1, c2) => { let (p1, p2) = (rel_to_abs(s, e, *c1), rel_to_abs(s, e, *c2)); let u = 1.0 - t;
            s * u * u * u + p1 * 3.0 * u * u * t + p2 * 3.0 * u * t * t + e * t * t * t }
        Curve::Arc { r, large, sweep } => { // SVG endpoint arc -> centre parameterisation (no x-axis rotation, circle)
            let mid = (s - e) * 0.5; let r = r.max(mid.length() * 1.0001);
            let k = ((r * r - mid.length_squared()) / mid.length_squared().max(1e-12)).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
            let cp = Vec2::new(mid.y, -mid.x) * k; let c = cp + (s + e) * 0.5;
            let a0 = (s - c).to_angle(); let a1 = (e - c).to_angle(); let mut da = a1 - a0;
            if *sweep && da < 0.0 { da += std::f32::consts::TAU; } if !*sweep && da > 0.0 { da -= std::f32::consts::TAU; }
            let a = a0 + da * t; c + Vec2::new(a.cos(), a.sin()) * r }
    }
}

fn euler_xyz(d: [f32; 3]) -> Mat3 { let r = |x: f32| x.to_radians(); Mat3::from_rotation_z(r(d[2])) * Mat3::from_rotation_y(r(d[1])) * Mat3::from_rotation_x(r(d[0])) }

fn parse(json: &str) -> Result<(Vec<Panel>, Vec<((usize, usize), (usize, usize), bool)>, f32), String> {
    let j: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let pat = &j["pattern"]; let upm = j["properties"]["units_in_meter"].as_f64().unwrap_or(100.0) as f32;
    let order: Vec<String> = pat["panel_order"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let names: Vec<String> = if order.is_empty() { pat["panels"].as_object().ok_or("no panels")?.keys().cloned().collect() } else { order };
    let f2 = |v: &serde_json::Value| Vec2::new(v[0].as_f64().unwrap_or(0.0) as f32, v[1].as_f64().unwrap_or(0.0) as f32);
    let f3 = |v: &serde_json::Value| [v[0].as_f64().unwrap_or(0.0) as f32, v[1].as_f64().unwrap_or(0.0) as f32, v[2].as_f64().unwrap_or(0.0) as f32];
    let mut panels = vec![];
    for n in &names { let p = &pat["panels"][n];
        let v: Vec<Vec2> = p["vertices"].as_array().ok_or("vertices")?.iter().map(f2).collect();
        let edges = p["edges"].as_array().ok_or("edges")?.iter().map(|e| {
            let ep = &e["endpoints"]; let (a, b) = (ep[0].as_u64().unwrap_or(0) as usize, ep[1].as_u64().unwrap_or(0) as usize);
            let c = &e["curvature"];
            let curve = if c.is_null() { Curve::Line } else if c.is_array() { Curve::Quad(f2(c)) } else { match c["type"].as_str().unwrap_or("") {
                "quadratic" => Curve::Quad(f2(&c["params"][0])), "cubic" => Curve::Cubic(f2(&c["params"][0]), f2(&c["params"][1])),
                "circle" => { let pr = &c["params"]; Curve::Arc { r: pr[0].as_f64().unwrap_or(1.0) as f32, large: pr[1].as_bool().unwrap_or(false), sweep: !pr[2].as_bool().unwrap_or(false) } }
                _ => Curve::Line } };
            Edge { a, b, curve } }).collect();
        let t = f3(&p["translation"]);
        panels.push(Panel { name: n.clone(), v, edges, rot: euler_xyz(f3(&p["rotation"])), trans: Vec3::from(t) }); }
    let idx_of: HashMap<&str, usize> = names.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
    let mut st = vec![];
    for s in pat["stitches"].as_array().ok_or("stitches")? {
        let side = |x: &serde_json::Value| -> Option<(usize, usize)> { Some((*idx_of.get(x["panel"].as_str()?)?, x["edge"].as_u64()? as usize)) };
        if let (Some(a), Some(b)) = (side(&s[0]), side(&s[1])) { let swap = !(s.as_array().map_or(0, |x| x.len()) == 3 && s[2].as_str() == Some("right_wrong")); st.push((a, b, swap)); } }
    Ok((panels, st, upm))
}

fn edge_len(p: &Panel, e: &Edge) -> f32 { let (s, t) = (p.v[e.a], p.v[e.b]); let mut l = 0.0; let mut q = s; for k in 1..=64 { let r = eval(s, t, &e.curve, k as f32 / 64.0); l += r.distance(q); q = r; } l }
/// n+1 points along the edge, equal arc length.
fn sample(p: &Panel, e: &Edge, n: usize) -> Vec<Vec2> {
    let (s, t) = (p.v[e.a], p.v[e.b]); let m = 256; let pts: Vec<Vec2> = (0..=m).map(|k| eval(s, t, &e.curve, k as f32 / m as f32)).collect();
    let mut cum = vec![0.0f32]; for k in 1..=m { cum.push(cum[k - 1] + pts[k].distance(pts[k - 1])); } let total = cum[m];
    (0..=n).map(|i| { let target = total * i as f32 / n as f32; let k = cum.partition_point(|&c| c < target).clamp(1, m);
        let f = (target - cum[k - 1]) / (cum[k] - cum[k - 1]).max(1e-9); pts[k - 1].lerp(pts[k], f) }).collect()
}

/// Build the flat-panel garment from a pattern spec. `h` = target edge length in pattern units (cm).
/// `to_world` maps pattern-frame metres into the body's frame.
pub fn build(spec_json: &str, h: f32, to_world: &dyn Fn(Vec3) -> Vec3) -> Result<Garment, String> {
    use spade::{ConstrainedDelaunayTriangulation, Point2, RefinementParameters, Triangulation};
    let (panels, stitches, units) = parse(spec_json)?;
    // seam-consistent sample counts
    let mut count: HashMap<(usize, usize), usize> = HashMap::new();
    for (pi, p) in panels.iter().enumerate() { for (ei, e) in p.edges.iter().enumerate() { count.insert((pi, ei), ((edge_len(p, e) / h).ceil() as usize).max(1)); } }
    for (a, b, _) in &stitches { let n = count[a].max(count[b]); count.insert(*a, n); count.insert(*b, n); }
    let mut g = Garment { pos: vec![], rest: vec![], uv: vec![], idx: vec![], panel_of: vec![], panel_names: panels.iter().map(|p| p.name.clone()).collect(), seams: vec![] };
    let mut edge_ids: HashMap<(usize, usize), Vec<u32>> = HashMap::new();
    for (pi, p) in panels.iter().enumerate() {
        // boundary loop in edge order; remember the global ids of each edge's sample points
        let mut cdt: ConstrainedDelaunayTriangulation<Point2<f64>> = ConstrainedDelaunayTriangulation::new();
        let mut loop_pts: Vec<Vec2> = vec![]; let mut edge_ranges: Vec<(usize, usize)> = vec![];
        for (ei, e) in p.edges.iter().enumerate() { let s = sample(p, e, count[&(pi, ei)]); let start = loop_pts.len(); loop_pts.extend_from_slice(&s[..s.len() - 1]); edge_ranges.push((start, s.len())); let _ = ei; }
        let m = loop_pts.len();
        let handles: Vec<_> = loop_pts.iter().map(|q| cdt.insert(Point2::new(q.x as f64, q.y as f64)).map_err(|e| format!("{e:?}"))).collect::<Result<_, _>>()?;
        for k in 0..m { let (a, b) = (handles[k], handles[(k + 1) % m]); if a != b && cdt.can_add_constraint(a, b) { cdt.add_constraint(a, b); } }
        let res = cdt.refine(RefinementParameters::<f64>::new().with_max_allowed_area((h * h * 0.5) as f64).keep_constraint_edges().exclude_outer_faces(true).with_angle_limit(spade::AngleLimit::from_deg(25.0)).with_max_additional_vertices(200_000));
        let base = g.pos.len() as u32; let mut vmap: HashMap<usize, u32> = HashMap::new();
        for v in cdt.vertices() { let q = v.position(); let l = Vec2::new(q.x as f32, q.y as f32);
            let w = to_world((p.rot * Vec3::new(l.x, l.y, 0.0) + p.trans) / units);
            vmap.insert(v.fix().index(), g.pos.len() as u32); g.pos.push(w); g.rest.push(Vec3::new(l.x, l.y, 0.0) / units); g.uv.push([l.x / units, l.y / units]); g.panel_of.push(pi as u16); }
        let _ = base;
        for f in cdt.inner_faces() { if res.excluded_faces.contains(&f.fix()) { continue; }
            let vs = f.vertices(); g.idx.extend(vs.iter().map(|v| vmap[&v.fix().index()])); }
        for (ei, (start, n1)) in edge_ranges.iter().enumerate() { let ids: Vec<u32> = (0..*n1).map(|k| vmap[&handles[(start + k) % m].index()]).collect(); edge_ids.insert((pi, ei), ids); }
    }
    for (a, b, swap) in &stitches { let (la, lb) = (&edge_ids[a], &edge_ids[b]); let n = la.len().min(lb.len());
        for i in 0..n { let j = if *swap { lb.len() - 1 - i } else { i }; if la[i] != lb[j] { g.seams.push((la[i], lb[j])); } } }
    g.seams.sort(); g.seams.dedup();
    Ok(g)
}

/// Static collider: a triangle mesh with a uniform grid for closest-point queries.
pub struct Collider { pos: Vec<Vec3>, n: Vec<Vec3>, tris: Vec<[u32; 3]>, cell: f32, grid: HashMap<(i32, i32, i32), Vec<u32>> }
impl Collider {
    pub fn new(pos: &[Vec3], idx: &[u32], cell: f32) -> Self {
        let tris: Vec<[u32; 3]> = idx.chunks(3).map(|t| [t[0], t[1], t[2]]).collect();
        let mut n = vec![Vec3::ZERO; pos.len()];
        for t in &tris { let f = (pos[t[1] as usize] - pos[t[0] as usize]).cross(pos[t[2] as usize] - pos[t[0] as usize]); for &k in t { n[k as usize] += f; } }
        for v in &mut n { *v = v.normalize_or_zero(); }
        let key = |p: Vec3| ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32);
        let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
        for (ti, t) in tris.iter().enumerate() { let (a, b, c) = (pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]);
            let (k0, k1) = (key(a.min(b).min(c)), key(a.max(b).max(c)));
            for x in k0.0..=k1.0 { for y in k0.1..=k1.1 { for z in k0.2..=k1.2 { grid.entry((x, y, z)).or_default().push(ti as u32); } } } }
        Collider { pos: pos.to_vec(), n, tris, cell, grid }
    }
    /// Closest surface point within `reach`: (point, interpolated outward normal, signed distance).
    pub fn query(&self, p: Vec3, reach: f32) -> Option<(Vec3, Vec3, f32)> {
        let c = self.cell; let r = (reach / c).ceil() as i32; let k = ((p.x / c).floor() as i32, (p.y / c).floor() as i32, (p.z / c).floor() as i32);
        let mut best: Option<(f32, Vec3, Vec3)> = None;
        for dx in -r..=r { for dy in -r..=r { for dz in -r..=r { if let Some(l) = self.grid.get(&(k.0 + dx, k.1 + dy, k.2 + dz)) { for &ti in l {
            let t = self.tris[ti as usize]; let (a, b, cc) = (self.pos[t[0] as usize], self.pos[t[1] as usize], self.pos[t[2] as usize]);
            let (q, w) = closest_on_tri(p, a, b, cc); let d = q.distance_squared(p);
            if best.map_or(true, |bb| d < bb.0) { let nn = (self.n[t[0] as usize] * w.x + self.n[t[1] as usize] * w.y + self.n[t[2] as usize] * w.z).normalize_or_zero(); best = Some((d, q, nn)); } } } } } }
        best.filter(|b| b.0 <= reach * reach).map(|(d, q, nn)| { let s = if (p - q).dot(nn) < 0.0 { -1.0 } else { 1.0 }; (q, nn, s * d.sqrt()) })
    }
}

/// Closest point on triangle with barycentric weights (Ericson).
pub fn closest_on_tri(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (Vec3, Vec3) {
    let (ab, ac, ap) = (b - a, c - a, p - a); let (d1, d2) = (ab.dot(ap), ac.dot(ap)); if d1 <= 0.0 && d2 <= 0.0 { return (a, Vec3::X); }
    let bp = p - b; let (d3, d4) = (ab.dot(bp), ac.dot(bp)); if d3 >= 0.0 && d4 <= d3 { return (b, Vec3::Y); }
    let vc = d1 * d4 - d3 * d2; if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { let v = d1 / (d1 - d3); return (a + ab * v, Vec3::new(1.0 - v, v, 0.0)); }
    let cp = p - c; let (d5, d6) = (ab.dot(cp), ac.dot(cp)); if d6 >= 0.0 && d5 <= d6 { return (c, Vec3::Z); }
    let vb = d5 * d2 - d1 * d6; if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { let w = d2 / (d2 - d6); return (a + ac * w, Vec3::new(1.0 - w, 0.0, w)); }
    let va = d3 * d6 - d5 * d4; if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 { let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)); return (b + (c - b) * w, Vec3::new(0.0, 1.0 - w, w)); }
    let den = 1.0 / (va + vb + vc); let (v, w) = (vb * den, vc * den); (a + ab * v + ac * w, Vec3::new(1.0 - v - w, v, w))
}

pub struct DrapeStats { pub steps: usize, pub max_seam_gap_mm: f32, pub mean_seam_gap_mm: f32, pub body_penetration: usize, pub max_stretch: f32, pub self_hits: usize }

/// XPBD drape. Units: metres. Phase 1 sews (seams pulled shut, no gravity); phase 2 settles under gravity.
pub fn drape(g: &mut Garment, body: &Collider, thickness: f32, steps: usize) -> DrapeStats {
    let n = g.pos.len(); let dt = 1.0 / 60.0; let sub = 8; let hdt = dt / sub as f32;
    let mut edges: HashMap<(u32, u32), f32> = HashMap::new(); let mut tri_of_edge: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for t in g.idx.chunks(3) { for k in 0..3 { let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]); let key = (a.min(b), a.max(b));
        edges.insert(key, g.rest[a as usize].distance(g.rest[b as usize])); tri_of_edge.entry(key).or_default().push(c); } }
    // bending: distance between the two opposite vertices of adjacent triangles (soft)
    let bends: Vec<(u32, u32, f32)> = tri_of_edge.values().filter(|v| v.len() == 2).map(|v| (v[0], v[1], g.rest[v[0] as usize].distance(g.rest[v[1] as usize]))).collect();
    let stretch: Vec<(u32, u32, f32)> = edges.iter().map(|(k, l)| (k.0, k.1, *l)).collect();
    let mut prev = g.pos.clone(); let mut vel = vec![Vec3::ZERO; n];
    let sew_steps = steps * 3 / 4;
    let mut self_hits = 0usize;
    // panel adjacency for self-collision exclusion of direct neighbours
    let mut nbr: Vec<Vec<u32>> = vec![vec![]; n]; for (a, b, _) in &stretch { nbr[*a as usize].push(*b); nbr[*b as usize].push(*a); }
    let max_step = thickness * 0.45; // no particle moves more than half the cloth thickness per substep: no tunnelling through thin limbs
    let bend_c: f32 = std::env::var("SAILOR_CLOTH_BEND").ok().and_then(|s| s.parse().ok()).unwrap_or(5e-4);
    let self_coll = std::env::var("SAILOR_CLOTH_SELF").is_ok();
    let mut seam_partner = vec![false; n]; for (a, b) in &g.seams { seam_partner[*a as usize] = true; seam_partner[*b as usize] = true; }
    for step in 0..steps {
        let sewing = step < sew_steps; let grav = if sewing { 0.0 } else { -9.81 };
        for _ in 0..sub {
            for i in 0..n { vel[i].y += grav * hdt; vel[i] *= if sewing { 0.9 } else { 0.99 }; prev[i] = g.pos[i]; g.pos[i] += vel[i] * hdt; }
            let solve = |p: &mut Vec<Vec3>, a: u32, b: u32, l: f32, comp: f32| { let (pa, pb) = (p[a as usize], p[b as usize]); let d = pb - pa; let len = d.length(); if len < 1e-9 { return; }
                let c = len - l; let alpha = comp / (hdt * hdt); let dl = -c / (2.0 + alpha); let corr = d / len * dl; p[a as usize] -= corr; p[b as usize] += corr; };
            for _ in 0..2 {
                for &(a, b, l) in &stretch { solve(&mut g.pos, a, b, l, 1e-7); }
                for &(a, b, l) in &bends { solve(&mut g.pos, a, b, l, bend_c); }
                for &(a, b) in &g.seams { let (pa, pb) = (g.pos[a as usize], g.pos[b as usize]); let d = pb - pa; let len = d.length(); if len < 1e-7 { continue; }
                    let pull = if sewing { d * 0.5 } else { d * 0.5 }; g.pos[a as usize] += pull; g.pos[b as usize] -= pull; }
            }
            for i in 0..n { let d = g.pos[i] - prev[i]; if d.length() > max_step { g.pos[i] = prev[i] + d.clamp_length_max(max_step); } }
            { use rayon::prelude::*; let fixes: Vec<Option<Vec3>> = g.pos.par_iter().enumerate().map(|(i, p)| if sewing && seam_partner[i] && std::env::var("SAILOR_SEAM_FREE").is_ok() { None } else { body.query(*p, thickness * 2.5).and_then(|(q, nn, sd)| if sd < thickness { Some(q + nn * thickness) } else { None }) }).collect();
              for (i, f) in fixes.into_iter().enumerate() { if let Some(q) = f { let disp = g.pos[i] - prev[i]; let nrm = (q - g.pos[i]).normalize_or_zero(); let tang = disp - nrm * disp.dot(nrm); g.pos[i] = q - tang * 0.8; } } }
            for i in 0..n { vel[i] = (g.pos[i] - prev[i]) / hdt; }
        }
        if self_coll && step % 2 == 0 { let cell = thickness * 2.0; let key = |p: Vec3| ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32);
            let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new(); for i in 0..n { grid.entry(key(g.pos[i])).or_default().push(i as u32); }
            for i in 0..n { if seam_partner[i] { continue; } let k = key(g.pos[i]); for dx in -1..=1 { for dy in -1..=1 { for dz in -1..=1 { if let Some(l) = grid.get(&(k.0 + dx, k.1 + dy, k.2 + dz)) { for &j in l { let j = j as usize; if j <= i || seam_partner[j] || nbr[i].contains(&(j as u32)) { continue; }
                if g.panel_of[i] == g.panel_of[j] && g.rest[i].distance(g.rest[j]) < thickness * 3.0 { continue; }
                let d = g.pos[j] - g.pos[i]; let len = d.length(); if len < thickness && len > 1e-9 { let c = (d / len) * (thickness - len) * 0.5; g.pos[i] -= c; g.pos[j] += c; self_hits += 1; } } } } } } } }
    }
    // every panel faces outward (away from the body): flip panels whose triangles mostly face the body
    let np = g.panel_names.len(); let mut vote = vec![0i64; np];
    for t in g.idx.chunks(3) { let (a, b, c) = (g.pos[t[0] as usize], g.pos[t[1] as usize], g.pos[t[2] as usize]); let m = (a + b + c) / 3.0; let nn = (b - a).cross(c - a);
        if let Some((q, _, _)) = body.query(m, 0.25) { vote[g.panel_of[t[0] as usize] as usize] += if nn.dot(m - q) > 0.0 { 1 } else { -1 }; } }
    for t in g.idx.chunks_mut(3) { if vote[g.panel_of[t[0] as usize] as usize] < 0 { t.swap(1, 2); } }
    let gaps: Vec<f32> = g.seams.iter().map(|(a, b)| g.pos[*a as usize].distance(g.pos[*b as usize])).collect();
    let pen = (0..n).filter(|&i| body.query(g.pos[i], thickness * 4.0).map_or(false, |(_, _, sd)| sd < -thickness * 0.5)).count();
    if pen > 0 { let mut by: std::collections::BTreeMap<String, (usize, Vec3, f32)> = Default::default();
        for i in 0..n { if let Some((_, _, sd)) = body.query(g.pos[i], thickness * 4.0) { if sd < -thickness * 0.5 { let e = by.entry(g.panel_names[g.panel_of[i] as usize].clone()).or_insert((0, Vec3::ZERO, 0.0)); e.0 += 1; e.1 += g.pos[i]; e.2 = e.2.min(sd); } } }
        eprintln!("penetrations by panel: {}", by.iter().map(|(k, v)| format!("{k} x{} at ({:.2},{:.2},{:.2}) deepest {:.1} mm", v.0, v.1.x / v.0 as f32, v.1.y / v.0 as f32, v.1.z / v.0 as f32, -v.2 * 1000.0)).collect::<Vec<_>>().join("; ")); }
    let max_st = edges.iter().map(|(k, l)| g.pos[k.0 as usize].distance(g.pos[k.1 as usize]) / l.max(1e-9)).fold(0.0, f32::max);
    DrapeStats { steps, max_seam_gap_mm: gaps.iter().cloned().fold(0.0, f32::max) * 1000.0, mean_seam_gap_mm: gaps.iter().sum::<f32>() / gaps.len().max(1) as f32 * 1000.0, body_penetration: pen, max_stretch: max_st, self_hits }
}


/// Folded hems: every free edge (not sewn to another panel) gets a visible fabric thickness and a folded-back double layer on the
/// inside, so edges never read as cut paper. Returns (positions, uvs, triangles, number of free edges).
pub fn hem_strips(g: &Garment, width: f32, thick: f32) -> (Vec<Vec3>, Vec<[f32; 2]>, Vec<u32>, usize) {
    let mut sewn = vec![false; g.pos.len()]; for (a, b) in &g.seams { sewn[*a as usize] = true; sewn[*b as usize] = true; }
    let mut partners: HashMap<u32, Vec<u32>> = HashMap::new(); for (a, b) in &g.seams { partners.entry(*a).or_default().push(*b); partners.entry(*b).or_default().push(*a); }
    // directed edge -> (third vertex); an edge is free when its reverse never appears
    let mut dir: HashMap<(u32, u32), u32> = HashMap::new();
    for t in g.idx.chunks(3) { for k in 0..3 { dir.insert((t[k], t[(k + 1) % 3]), t[(k + 2) % 3]); } }
    let (mut pos, mut uv, mut idx) = (vec![], vec![], vec![]); let mut free = 0usize;
    let mut quad = |pos: &mut Vec<Vec3>, uv: &mut Vec<[f32; 2]>, idx: &mut Vec<u32>, q: [(Vec3, [f32; 2]); 4], want: Vec3| {
        let n = (q[1].0 - q[0].0).cross(q[2].0 - q[0].0); let base = pos.len() as u32;
        for (p, u) in q { pos.push(p); uv.push(u); }
        if n.dot(want) >= 0.0 { idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]); } else { idx.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]); } };
    // only long free-edge chains are hems: short ones (dart tips, seam ends) are not, and a hem strip there shows up as a dark speck
    let mut par: Vec<usize> = (0..g.pos.len()).collect();
    fn find(p: &mut Vec<usize>, a: usize) -> usize { let mut r = a; while p[r] != r { r = p[r]; } let mut x = a; while p[x] != r { let nx = p[x]; p[x] = r; x = nx; } r }
    let mut chain_len: HashMap<usize, f32> = HashMap::new();
    for &(u, v) in dir.keys() { if !dir.contains_key(&(v, u)) { let (a, b) = (find(&mut par, u as usize), find(&mut par, v as usize)); if a != b { par[a] = b; } } }
    for &(u, v) in dir.keys() { if !dir.contains_key(&(v, u)) { let r = find(&mut par, u as usize); *chain_len.entry(r).or_default() += g.pos[u as usize].distance(g.pos[v as usize]); } }
    for (&(u, v), &w) in &dir {
        if dir.contains_key(&(v, u)) { continue; }
        if chain_len.get(&find(&mut par, u as usize)).copied().unwrap_or(0.0) < 0.15 { continue; }
        if sewn[u as usize] && sewn[v as usize] { // a free edge ending in a seam corner still gets a hem; only a real seam edge (its partners also form an edge) does not
            let is_seam = partners.get(&u).map_or(false, |pu| pu.iter().any(|&a| partners.get(&v).map_or(false, |pv| pv.iter().any(|&b| a == b || dir.contains_key(&(a, b)) || dir.contains_key(&(b, a))))));
            if is_seam { continue; } }
        free += 1;
        let (pu, pv, pw) = (g.pos[u as usize], g.pos[v as usize], g.pos[w as usize]);
        let n = (pv - pu).cross(pw - pu).normalize_or_zero(); let e = (pv - pu).normalize_or_zero();
        let inward = ((pw - pu) - e * (pw - pu).dot(e)).normalize_or_zero();
        let (uu, uvv) = (g.uv[u as usize], g.uv[v as usize]);
        let (pu_u, pv_u) = (pu - n * thick, pv - n * thick);
        let (pu_2, pv_2) = (pu_u + inward * width, pv_u + inward * width);
        quad(&mut pos, &mut uv, &mut idx, [(pu, uu), (pv, uvv), (pv_u, uvv), (pu_u, uu)], -inward); // edge thickness, faces away from the cloth
        quad(&mut pos, &mut uv, &mut idx, [(pu_u, uu), (pv_u, uvv), (pv_2, uvv), (pu_2, uu)], -n);   // folded-back layer, faces the body
        quad(&mut pos, &mut uv, &mut idx, [(pu_2, uu), (pv_2, uvv), (pv_2 + n * thick * 0.9, uvv), (pu_2 + n * thick * 0.9, uu)], inward); // stitched fold edge
    }
    (pos, uv, idx, free)
}


/// Last-mile fix for a handful of vertices that ended deep inside the layer below (e.g. an armpit seam corner): push them out to half the
/// clearance, then relax their neighbourhood so the cloth does not tear or kink. Returns how many vertices were pushed.
pub fn resolve_penetrations(g: &mut Garment, col: &Collider, thickness: f32) -> usize {
    let n = g.pos.len(); let mut nb: Vec<Vec<u32>> = vec![vec![]; n];
    for t in g.idx.chunks(3) { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); nb[a as usize].push(b); nb[b as usize].push(a); } }
    let inside = |p: Vec3| col.query(p, thickness * 6.0).and_then(|(q, nn, sd)| if sd < -thickness * 0.5 { Some(q + nn * thickness * 0.5) } else { None });
    let mut pushed = vec![false; n]; let mut count = 0;
    for i in 0..n { if let Some(t) = inside(g.pos[i]) { g.pos[i] = t; pushed[i] = true; count += 1; } }
    if count == 0 { return 0; }
    let mut zone = pushed.clone(); for _ in 0..12 { let z0 = zone.clone(); for i in 0..n { if z0[i] { for &j in &nb[i] { zone[j as usize] = true; } } } }
    for _ in 0..40 { let old = g.pos.clone();
        for i in 0..n { if zone[i] && !pushed[i] && !nb[i].is_empty() { let avg = nb[i].iter().map(|&j| old[j as usize]).fold(Vec3::ZERO, |a, b| a + b) / nb[i].len() as f32;
            let np = old[i].lerp(avg, 0.5); g.pos[i] = inside(np).unwrap_or(np); } } }
    // a seam pair is one fold of cloth: both sides take the same position, so pushing one side never tears the seam open
    for _ in 0..3 { for &(a, b) in &g.seams { let (a, b) = (a as usize, b as usize); if zone[a] || zone[b] { let m = (g.pos[a] + g.pos[b]) * 0.5; let m = inside(m).unwrap_or(m); g.pos[a] = m; g.pos[b] = m; zone[a] = true; zone[b] = true; } } }
    count
}

/// FNV-1a 64 of a garment spec, as listed in tools/garments/catalog.json.
pub fn spec_hash(json: &str) -> String { let mut h: u64 = 0xcbf29ce484222325; for c in json.as_bytes() { h = (h ^ *c as u64).wrapping_mul(0x100000001b3); } format!("{h:016x}") }

#[cfg(test)]
mod catalog_tests {
    #[test]
    fn catalogued_specs_match_their_hashes_and_jacket_is_absent() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/garments/");
        let cat: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{root}catalog.json")).unwrap()).unwrap();
        let list = cat["garments"].as_array().unwrap(); assert!(list.len() >= 4);
        for g in list { let spec = std::fs::read_to_string(format!("{root}specs/{}", g["spec"].as_str().unwrap())).unwrap();
            assert_eq!(super::spec_hash(&spec), g["spec_fnv64"].as_str().unwrap(), "{} changed after it was gated", g["garment"]); }
        let jacket = std::fs::read_to_string(format!("{root}specs/jacket_open_specification.json")).unwrap();
        assert!(!list.iter().any(|g| g["spec_fnv64"] == super::spec_hash(&jacket).as_str()), "ungated jacket must not be catalogued");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SPEC: &str = r#"{"pattern":{"panels":{"f":{"translation":[0,0,10],"rotation":[0,0,0],"vertices":[[0,0],[0,20],[20,20],[20,0]],"edges":[{"endpoints":[0,1]},{"endpoints":[1,2],"curvature":{"type":"quadratic","params":[[0.5,0.2]]}},{"endpoints":[2,3]},{"endpoints":[3,0]}]},
      "b":{"translation":[20,0,-10],"rotation":[0,180,0],"vertices":[[0,0],[0,20],[20,20],[20,0]],"edges":[{"endpoints":[0,1]},{"endpoints":[1,2]},{"endpoints":[2,3]},{"endpoints":[3,0]}]}},
      "stitches":[[{"panel":"f","edge":0},{"panel":"b","edge":2}],[{"panel":"f","edge":2},{"panel":"b","edge":0}]],"panel_order":["f","b"]},"properties":{"units_in_meter":100}}"#;
    #[test] fn panels_mesh_and_seams_match() { let g = build(SPEC, 2.0, &|p| p).unwrap(); assert!(g.idx.len() / 3 > 100); assert!(g.seams.len() >= 20); assert!(g.pos.iter().all(|p| p.is_finite())); }
    #[test] fn sewing_closes_seams() { let mut g = build(SPEC, 2.0, &|p| p).unwrap();
        // a box collider well inside the tube
        let bp = vec![Vec3::new(0.02, -0.05, -0.03), Vec3::new(0.18, -0.05, -0.03), Vec3::new(0.18, 0.25, -0.03), Vec3::new(0.02, 0.25, -0.03)]; let col = Collider::new(&bp, &[0, 1, 2, 0, 2, 3], 0.05);
        let s = drape(&mut g, &col, 0.003, 120); assert!(s.max_seam_gap_mm < 2.0, "gap {}", s.max_seam_gap_mm); }
}
