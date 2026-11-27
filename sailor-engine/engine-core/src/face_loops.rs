//! Anatomical edge-loop head topology. A latitude/longitude quad shell is cut open around each feature and the hole is
//! filled with a polar loop patch: closed concentric quad loops (orbicularis oculi / oris) that end in an opening which
//! folds inward into a socket (eyes) or mouth bag, sealed with a quad strip. Loops are real topology (each ring is a
//! closed edge loop), not radially warped grid lines. Works on any head SDF; landmarks only place the patches.
use crate::character_topology::QuadMesh;
use glam::Vec3;

#[derive(Clone, Copy)]
pub struct Opening { pub at: Vec3, pub rx: f32, pub ry: f32, pub depth: f32, pub span: (usize, usize) } // radii in radians, span = (cols, rows) half-extent
pub struct LoopSpec { pub centre: Vec3, pub openings: Vec<Opening>, pub rings: usize, pub sides: usize, pub loops: usize, pub levels: u32, pub far: f32,
    /// Nasolabial and mandibular guide curves. Paths use actual connected cage edges.
    pub support: Vec<Vec<Vec3>> }

fn march(sdf: &dyn Fn(Vec3) -> f32, c: Vec3, d: Vec3, far: f32) -> f32 {
    let (mut t, mut prev) = (far, far);
    if sdf(c) > 0.0 { return 0.0; }
    for _ in 0..600 { let v = sdf(c + d * t); if v < 0.0 { break; } prev = t; t -= (v * 0.8).max(0.0003); if t <= 0.0 { return 0.0; } }
    let (mut lo, mut hi) = (t, prev);
    for _ in 0..30 { let m = (lo + hi) * 0.5; if sdf(c + d * m) < 0.0 { lo = m } else { hi = m } }
    (lo + hi) * 0.5
}
fn dir(rings: usize, sides: usize, r: usize, k: usize) -> Vec3 {
    let phi = std::f32::consts::PI * (0.1 + 0.8 * r as f32 / (rings - 1) as f32);
    let th = k as f32 * std::f32::consts::TAU / sides as f32;
    Vec3::new(phi.sin() * th.sin(), phi.cos(), phi.sin() * th.cos())
}
fn grid_index(rings: usize, sides: usize, d: Vec3) -> (usize, usize) {
    let phi = d.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI;
    let r = (((phi - 0.1) / 0.8) * (rings - 1) as f32).round().clamp(0.0, (rings - 1) as f32) as usize;
    let th = d.x.atan2(d.z).rem_euclid(std::f32::consts::TAU);
    (r, ((th / std::f32::consts::TAU * sides as f32).round() as usize) % sides)
}
/// Tangent-frame ellipse metric of direction `d` around opening `o` (1.0 = on the opening rim).
fn metric(c: Vec3, o: &Opening, d: Vec3) -> f32 {
    let f = (o.at - c).normalize(); let x = Vec3::Y.cross(f).normalize(); let y = f.cross(x);
    if d.dot(f) <= 0.0 { return f32::INFINITY; }
    let p = d / d.dot(f); ((p.dot(x) / o.rx).powi(2) + (p.dot(y) / o.ry).powi(2)).sqrt()
}

pub struct LoopHead {
    /// Final subdivided surface mesh.
    pub mesh: QuadMesh,
    /// Base quad cage. loops and support_paths index this cage, not the subdivided mesh.
    pub cage: QuadMesh,
    /// Per opening: vertex rings of the base cage, outer to inner.
    pub loops: Vec<Vec<Vec<u32>>>,
    /// Connected support paths on the base cage.
    pub support_paths: Vec<Vec<u32>>,
}

pub fn build(sdf: &dyn Fn(Vec3) -> f32, s: &LoopSpec) -> Result<LoopHead, String> {
    let (rings, sides) = (s.rings, s.sides);
    let shell: Vec<Vec<Vec3>> = (0..rings).map(|r| (0..sides).map(|k| dir(rings, sides, r, k)).collect()).collect();
    let mut m = QuadMesh::ring_shell(&shell)?;
    let surf = |d: Vec3| s.centre + d * march(sdf, s.centre, d, s.far);
    // Cut rectangles and collect their boundary loops.
    let mut cut = vec![false; (rings - 1) * sides];
    let mut rects = Vec::new();
    for o in &s.openings {
        let (r, k) = grid_index(rings, sides, (o.at - s.centre).normalize());
        let (r0, r1, k0, k1) = (r.saturating_sub(o.span.1), (r + o.span.1).min(rings - 2), k - o.span.0, k + o.span.0);
        for rr in r0..r1 { for kk in k0..k1 { let i = rr * sides + kk; if cut[i] { return Err("feature patches overlap".into()); } cut[i] = true; } }
        // Boundary vertices, consistently ordered around the rectangle.
        let v = |rr: usize, kk: usize| (rr * sides + kk) as u32; let mut b = Vec::new();
        for kk in k0..k1 { b.push(v(r0, kk)); } for rr in r0..r1 { b.push(v(rr, k1)); }
        for kk in (k0 + 1..=k1).rev() { b.push(v(r1, kk)); } for rr in (r0 + 1..=r1).rev() { b.push(v(rr, k0)); }
        rects.push(b);
    }
    let grid_faces = (rings - 1) * sides;
    let mut faces: Vec<[u32; 4]> = m.faces[..grid_faces].iter().enumerate().filter(|(i, _)| !cut[*i]).map(|(_, f)| *f).collect();
    faces.extend_from_slice(&m.faces[grid_faces..]);
    for q in &mut m.positions { *q = surf(*q); }
    let mut all_loops = Vec::new();
    for (o, b) in s.openings.iter().zip(&rects) {
        let f = (o.at - s.centre).normalize(); let x = Vec3::Y.cross(f).normalize(); let y = f.cross(x);
        let n = b.len();
        // Rim direction matched to each boundary vertex by its angle around the feature.
        let rim: Vec<Vec3> = b.iter().map(|i| { let d = (m.positions[*i as usize] - s.centre).normalize(); let p = d / d.dot(f);
            let a = p.dot(y).atan2(p.dot(x)); (f + x * (o.rx * a.cos()) + y * (o.ry * a.sin())).normalize() }).collect();
        let mut prev = b.clone(); let mut loops = vec![b.clone()];
        let rim_pts: Vec<Vec3> = rim.iter().map(|d| surf(*d)).collect();
        let total = s.loops + 3;
        for j in 1..=total {
            let pts: Vec<Vec3> = if j <= s.loops {
                // Loops tighten toward the rim (denser near the lid/lip edge, like a real orbicularis fan).
                let t = 1.0 - (1.0 - j as f32 / s.loops as f32).powf(1.6);
                (0..n).map(|k| { let d0 = (m.positions[b[k] as usize] - s.centre).normalize(); surf(d0.lerp(rim[k], t).normalize()) }).collect()
            } else {
                // Fold inward: lid/lip thickness turning into the socket or mouth bag.
                let t = (j - s.loops) as f32 / 3.0;
                (0..n).map(|k| { let into = (s.centre - rim_pts[k]).normalize(); let c = surf(f);
                    rim_pts[k].lerp(c, 0.25 * t) + into * (o.depth * t) }).collect()
            };
            let first = m.positions.len() as u32; m.positions.extend(pts);
            let cur: Vec<u32> = (0..n as u32).map(|k| first + k).collect();
            for k in 0..n { let k2 = (k + 1) % n; faces.push([prev[k], prev[k2], cur[k2], cur[k]]); }
            loops.push(cur.clone()); prev = cur;
        }
        // Seal with a quad strip across the innermost loop (n is even for rectangles).
        let h = n / 2;
        for k in 0..h - 1 { faces.push([prev[k], prev[k + 1], prev[n - k - 2], prev[(n - k - 1) % n]]); }
        all_loops.push(loops);
    }
    let mut mesh = QuadMesh { positions: m.positions, faces };
    if mesh.validate().is_err() {
        // Patch winding chosen against the grid's: flip patch faces only.
        let keep = grid_faces - cut.iter().filter(|c| **c).count() + (m.faces.len() - grid_faces);
        for f in &mut mesh.faces[keep..] { f.reverse(); }
        mesh.validate()?;
    }
    // Drop grid vertices that were interior to a cut patch, remapping faces and loops.
    let mut map = vec![u32::MAX; mesh.positions.len()]; let mut pos = Vec::new();
    for f in &mesh.faces { for v in f { if map[*v as usize] == u32::MAX { map[*v as usize] = pos.len() as u32; pos.push(mesh.positions[*v as usize]); } } }
    for f in &mut mesh.faces { for v in f.iter_mut() { *v = map[*v as usize]; } }
    for l in &mut all_loops { for r in l.iter_mut() { for v in r.iter_mut() { *v = map[*v as usize]; } } }
    mesh.positions = pos;
    let support_paths = redirect_support(&mut mesh, &s.support, s.centre, &surf)?;
    let cage = mesh.clone();
    for _ in 0..s.levels { mesh = mesh.subdivide()?; }
    // Re-project the outer skin onto the SDF; keep the folded socket/bag interior as smoothed.
    for q in &mut mesh.positions { let d = (*q - s.centre).normalize_or(Vec3::Y);
        if s.openings.iter().all(|o| metric(s.centre, o, d) > 1.15) { *q = surf(d); } }
    mesh.validate()?;
    cage.validate()?;
    Ok(LoopHead { mesh, cage, loops: all_loops, support_paths })
}

/// Route feature guides along a connected edge chain, then fit that chain to the sculpt.
/// This retains the shared cage and subdivision adjacency; it does not import a template.
fn redirect_support(m: &mut QuadMesh, guides: &[Vec<Vec3>], centre: Vec3, surf: &dyn Fn(Vec3)->Vec3) -> Result<Vec<Vec<u32>>,String> {
    use std::collections::BinaryHeap;
    #[derive(Clone,Copy)] struct Node(f32,usize);
    impl PartialEq for Node { fn eq(&self,o:&Self)->bool {self.0==o.0&&self.1==o.1} }
    impl Eq for Node {}
    impl PartialOrd for Node {fn partial_cmp(&self,o:&Self)->Option<std::cmp::Ordering>{Some(self.cmp(o))}}
    impl Ord for Node {fn cmp(&self,o:&Self)->std::cmp::Ordering{o.0.total_cmp(&self.0).then_with(||o.1.cmp(&self.1))}}
    let mut adjacent=vec![Vec::new();m.positions.len()];
    for f in &m.faces { for i in 0..4 {let(a,b)=(f[i] as usize,f[(i+1)%4] as usize);adjacent[a].push(b);adjacent[b].push(a);} }
    let mut paths=Vec::new();
    for guide in guides {
        if guide.len()<2 {continue;}
        let nearest=|p:Vec3| (0..m.positions.len()).min_by(|a,b|m.positions[*a].distance_squared(p).total_cmp(&m.positions[*b].distance_squared(p))).unwrap_or(0);
        let start=nearest(guide[0]);let end=nearest(*guide.last().unwrap_or(&guide[0]));
        let mut cost=vec![f32::INFINITY;m.positions.len()];let mut prev=vec![usize::MAX;m.positions.len()];let mut heap=BinaryHeap::new();
        cost[start]=0.0;heap.push(Node(0.0,start));
        while let Some(Node(d,a))=heap.pop() {if a==end {break;}if d>cost[a] {continue;}
            for &b in &adjacent[a] {let p=m.positions[b]; let distance=guide.windows(2).map(|g|{let v=g[1]-g[0];let t=((p-g[0]).dot(v)/v.length_squared().max(1e-10)).clamp(0.0,1.0);p.distance(g[0]+v*t)}).fold(f32::INFINITY,f32::min);
                let next=d+m.positions[a].distance(p)*(1.0+distance*150.0);
                if next<cost[b] {cost[b]=next;prev[b]=a;heap.push(Node(next,b));}}
        }
        let mut path=vec![end];let mut at=end;while at!=start {at=prev[at];if at==usize::MAX{return Err("anatomical support path disconnected".into());}path.push(at);}path.reverse();
        // Fit gently, preserving quads beside the support chain rather than collapsing a row onto a line.
        for &i in &path {let p=m.positions[i]; let target=guide.windows(2).map(|g|{let v=g[1]-g[0];let t=((p-g[0]).dot(v)/v.length_squared().max(1e-10)).clamp(0.0,1.0);g[0]+v*t}).min_by(|a,b|a.distance_squared(p).total_cmp(&b.distance_squared(p))).unwrap_or(p);
            let direction=(p.lerp(target,0.35)-centre).normalize_or(Vec3::Y);m.positions[i]=surf(direction);}
        paths.push(path.into_iter().map(|i|i as u32).collect());
    }
    m.validate()?;Ok(paths)
}

/// Is `ring` a closed edge loop of the mesh (every consecutive pair is an edge)?
pub fn is_edge_loop(m: &QuadMesh, ring: &[u32]) -> bool {
    let mut e = std::collections::BTreeSet::new();
    for f in &m.faces { for k in 0..4 { let (a, b) = (f[k], f[(k + 1) % 4]); e.insert((a.min(b), a.max(b))); } }
    (0..ring.len()).all(|k| { let (a, b) = (ring[k], ring[(k + 1) % ring.len()]); e.contains(&(a.min(b), a.max(b))) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::{CharacterParams, Head};
    pub fn spec(h: &Head) -> LoopSpec {
        crate::character::loop_spec(h, 2)
    }
    #[test] fn head_has_closed_concentric_loops_around_eyes_and_mouth() {
        let h = Head::new(CharacterParams::STYLIZED); let s = spec(&h);
        let sdf = |q| h.sdf(q); let cage_spec = LoopSpec { levels: 0, ..s };
        let lh = build(&sdf, &cage_spec).unwrap();
        assert_eq!(lh.loops.len(), 3);
        for loops in &lh.loops { assert!(loops.len() >= 6); for r in loops { assert!(is_edge_loop(&lh.mesh, r)); } }
    }
    #[test] fn loop_indices_remain_bound_to_the_base_cage_after_subdivision() {
        let h = Head::new(CharacterParams::STYLIZED);
        let spec = spec(&h);
        let built = build(&|q| h.sdf(q), &spec).unwrap();
        assert!(built.mesh.faces.len() > built.cage.faces.len());
        assert_eq!(built.loops.len(), 3);
        for feature in &built.loops {
            for ring in feature {
                assert!(is_edge_loop(&built.cage, ring));
            }
        }
        for path in &built.support_paths {
            let edges: std::collections::BTreeSet<_> = built.cage.faces.iter()
                .flat_map(|f| (0..4).map(move |i| {
                    let (a, b) = (f[i], f[(i + 1) % 4]);
                    (a.min(b), a.max(b))
                })).collect();
            assert!(path.windows(2).all(|w| edges.contains(&(w[0].min(w[1]), w[0].max(w[1])))));
        }
    }

    #[test] fn subdivided_loop_head_is_closed_and_on_skin() {
        let h = Head::new(CharacterParams::STYLIZED); let s = spec(&h); let sdf = |q| h.sdf(q);
        let lh = build(&sdf, &s).unwrap();
        lh.mesh.validate().unwrap(); assert!(lh.mesh.faces.len() > 20_000);
        let on = lh.mesh.positions.iter().filter(|q| h.sdf(**q).abs() < 0.002).count();
        assert!(on as f32 > lh.mesh.positions.len() as f32 * 0.85, "{on} of {}", lh.mesh.positions.len());
    }
    #[test] fn loop_head_works_for_other_heads() {
        for seed in [3u32, 11, 29] { let h = Head::new(CharacterParams::from_seed(seed)); let sdf = |q| h.sdf(q);
            build(&sdf, &spec(&h)).unwrap().mesh.validate().unwrap(); }
    }
    #[test] fn nasolabial_and_jaw_support_follow_connected_cage_edges() {
        let h=Head::new(CharacterParams::STYLIZED);let s=LoopSpec{levels:0,..spec(&h)};
        let lh=build(&|q|h.sdf(q),&s).unwrap();assert_eq!(lh.support_paths.len(),4);
        let edges:std::collections::BTreeSet<_>=lh.mesh.faces.iter().flat_map(|f|(0..4).map(move|i|{let(a,b)=(f[i],f[(i+1)%4]);(a.min(b),a.max(b))})).collect();
        for path in lh.support_paths {assert!(path.len()>3);for p in path.windows(2){assert!(edges.contains(&(p[0].min(p[1]),p[0].max(p[1]))));}}
    }
}
