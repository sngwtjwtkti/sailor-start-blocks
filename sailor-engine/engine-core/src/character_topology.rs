//! Deterministic quad cages and Catmull-Clark refinement for generated character parts.
//! This is geometry infrastructure, not a completed anatomical full-face retopologizer.
use glam::Vec3;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct QuadMesh { pub positions: Vec<Vec3>, pub faces: Vec<[u32; 4]> }
impl QuadMesh {
    /// Reject malformed cages rather than silently emitting cracks or invalid subdivision.
    pub fn validate(&self) -> Result<(), String> {
        if self.positions.is_empty() || self.faces.is_empty() { return Err("empty cage".into()); }
        if self.positions.iter().any(|p| !p.is_finite()) { return Err("non-finite cage position".into()); }
        let mut edges = BTreeMap::<(u32,u32), (usize,i32)>::new();
        for f in &self.faces {
            for k in 0..4 {
                if f[k] as usize >= self.positions.len() { return Err("cage index out of bounds".into()); }
                if f.iter().filter(|v| **v == f[k]).count() != 1 { return Err("repeated vertex in quad".into()); }
                let (a,b) = (f[k],f[(k+1)%4]); let e = edges.entry((a.min(b),a.max(b))).or_default();
                e.0 += 1; e.1 += if a < b { 1 } else { -1 };
            }
        }
        if edges.values().any(|(n,w)| *n > 2 || (*n == 2 && *w != 0)) { return Err("non-manifold or inconsistent edge winding".into()); }
        Ok(())
    }

    pub fn subdivide(&self) -> Result<Self, String> {
        self.validate()?;
        let count = self.positions.len();
        let centers: Vec<Vec3> = self.faces.iter().map(|f| f.iter().map(|i| self.positions[*i as usize]).sum::<Vec3>() / 4.0).collect();
        let mut edges = BTreeMap::<(u32,u32), Vec<usize>>::new();
        let mut incident = vec![Vec::new(); count];
        for (fi,f) in self.faces.iter().enumerate() { for k in 0..4 {
            incident[f[k] as usize].push(fi);
            let (a,b) = (f[k],f[(k+1)%4]); edges.entry((a.min(b),a.max(b))).or_default().push(fi);
        } }
        let mut neighbors = vec![Vec::new(); count]; let mut boundary = vec![Vec::new(); count];
        for (&(a,b), faces) in &edges {
            neighbors[a as usize].push(b); neighbors[b as usize].push(a);
            if faces.len() == 1 { boundary[a as usize].push(b); boundary[b as usize].push(a); }
        }
        let mut positions = Vec::with_capacity(count + edges.len() + self.faces.len());
        for i in 0..count {
            let p = self.positions[i]; let b = &boundary[i];
            let q = if b.len() == 2 { p * 0.75 + (self.positions[b[0] as usize]+self.positions[b[1] as usize]) * 0.125 }
            else if !b.is_empty() { return Err("non-manifold boundary vertex".into()); }
            else if incident[i].is_empty() { return Err("isolated cage vertex".into()); }
            else {
                let n = incident[i].len() as f32;
                let f = incident[i].iter().map(|j| centers[*j]).sum::<Vec3>() / n;
                let r = neighbors[i].iter().map(|j| (p+self.positions[*j as usize])*0.5).sum::<Vec3>() / neighbors[i].len() as f32;
                (f + r * 2.0 + p * (n - 3.0)) / n
            };
            positions.push(q);
        }
        let mut edge_ids = BTreeMap::new();
        for (&(a,b), fs) in &edges {
            edge_ids.insert((a,b),positions.len() as u32);
            let mut q = self.positions[a as usize]+self.positions[b as usize];
            if fs.len() == 2 { q += centers[fs[0]]+centers[fs[1]]; q *= 0.25; } else { q *= 0.5; }
            positions.push(q);
        }
        let first_center = positions.len() as u32; positions.extend(centers);
        let edge = |a:u32,b:u32| edge_ids[&(a.min(b),a.max(b))];
        let mut faces = Vec::with_capacity(self.faces.len()*4);
        for (fi,f) in self.faces.iter().enumerate() { for k in 0..4 {
            faces.push([f[k],edge(f[k],f[(k+1)%4]),first_center+fi as u32,edge(f[(k+3)%4],f[k])]);
        } }
        Ok(Self { positions, faces })
    }

    /// Closed quad cage with explicit rings and square-grid caps, no collapsed polar triangles.
    /// The ring count and shape are arbitrary; used by the actual iris generator below.
    pub fn ring_shell(rings: &[Vec<Vec3>]) -> Result<Self, String> {
        let sides = rings.first().map(Vec::len).unwrap_or(0);
        if rings.len() < 2 || sides < 4 || sides % 4 != 0 || rings.iter().any(|r|r.len()!=sides) { return Err("rings must share a multiple-of-four side count".into()); }
        let mut positions: Vec<Vec3> = rings.iter().flatten().copied().collect(); let mut faces = Vec::new();
        for r in 0..rings.len()-1 { for k in 0..sides {
            let (a,b) = ((r*sides+k) as u32,(r*sides+(k+1)%sides) as u32);
            faces.push([a,b,b+sides as u32,a+sides as u32]);
        } }
        // Coons-style bilinear cap grid. Its boundary shares the exact ring vertices.
        let n = sides/4;
        for (ri,reverse) in [(0usize,true),(rings.len()-1,false)] {
            let ring = &rings[ri]; let mut grid = vec![0u32;(n+1)*(n+1)];
            let id = |k:usize| (ri*sides+k%sides) as u32;
            for y in 0..=n { for x in 0..=n {
                let i = y*(n+1)+x;
                grid[i] = if y==0 { id(x) } else if x==n { id(n+y) } else if y==n { id(3*n-x) } else if x==0 { id(4*n-y) }
                else {
                    let u=x as f32/n as f32; let v=y as f32/n as f32;
                    let top=ring[x]; let bottom=ring[3*n-x]; let left=ring[(4*n-y)%sides]; let right=ring[n+y];
                    let corners=ring[0]*(1.0-u)*(1.0-v)+ring[n]*u*(1.0-v)+ring[2*n]*u*v+ring[3*n]*(1.0-u)*v;
                    let q=top*(1.0-v)+bottom*v+left*(1.0-u)+right*u-corners;
                    let next=positions.len() as u32; positions.push(q); next
                };
            } }
            for y in 0..n { for x in 0..n {
                let i=y*(n+1)+x; let mut f=[grid[i],grid[i+1],grid[i+n+2],grid[i+n+1]];
                if reverse { f.reverse(); } faces.push(f);
            } }
        }
        let mesh=Self { positions, faces }; mesh.validate()?; Ok(mesh)
    }
    pub fn triangles(&self) -> Vec<[u32;3]> { self.faces.iter().flat_map(|f| [[f[0],f[1],f[2]],[f[0],f[2],f[3]]]).collect() }
}

/// Recessed iris dish, generated from a concentric quad cage. The central stroma is deeper
/// than the limbus; subdivision preserves shared boundaries and eye-bone ownership.
pub fn iris_dish(radius:f32, globe:f32, depth:f32) -> Result<QuadMesh,String> {
    if !radius.is_finite() || !globe.is_finite() || !depth.is_finite() || radius<=0.0 || globe<=radius || depth<=0.0 { return Err("invalid optical dimensions".into()); }
    let rings: Vec<Vec<Vec3>> = [(radius,0.0),(radius*1.008,0.001),(radius,0.002)].into_iter().map(|(r,dz)| (0..32).map(|k| {
        let a=k as f32*std::f32::consts::TAU/32.0;
        Vec3::new(r*a.cos(),r*a.sin(),-(globe*globe-radius*radius).sqrt()+dz)
    }).collect()).collect();
    let mut cage=QuadMesh::ring_shell(&rings)?;
    for _ in 0..2 { cage=cage.subdivide()?; }
    // Both caps get the same dish curvature while retaining their 2 mm separation.
    for q in &mut cage.positions {
        let radial=(q.truncate().length()/radius).clamp(0.0,1.0);
        q.z += depth*(1.0-radial*radial);
    }
    cage.validate()?; Ok(cage)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn optical_quad_shell_remains_closed_after_subdivision() {
        let m=iris_dish(0.009,0.015,0.001).unwrap();
        let mut edges=BTreeMap::<(u32,u32),usize>::new();
        for f in &m.faces { for k in 0..4 { let(a,b)=(f[k],f[(k+1)%4]); *edges.entry((a.min(b),a.max(b))).or_default()+=1; } }
        assert!(edges.values().all(|n|*n==2)); assert!(m.positions.len()>2000);
        for t in m.triangles() { let(a,b,c)=(m.positions[t[0] as usize],m.positions[t[1] as usize],m.positions[t[2] as usize]); assert!((b-a).cross(c-a).length_squared()>1e-20); }
    }
    #[test] fn iris_has_optical_depth_not_a_convex_painted_globe() {
        let m=iris_dish(0.009,0.015,0.0015).unwrap();
        let center=m.positions.iter().filter(|q|q.truncate().length()<0.001).map(|q|q.z).fold(f32::INFINITY,f32::min);
        let rim=m.positions.iter().filter(|q|q.truncate().length()>0.0085).map(|q|q.z).fold(f32::INFINITY,f32::min);
        assert!(center>rim+0.001,"center recess {}",center-rim);
    }
    #[test] fn refinement_is_deterministic_and_rejects_bad_cages() {
        assert_eq!(iris_dish(0.01,0.02,0.001),iris_dish(0.01,0.02,0.001));
        assert!(iris_dish(0.03,0.02,0.001).is_err());
        assert!(QuadMesh { positions:vec![Vec3::ZERO],faces:vec![[0,0,0,0]] }.subdivide().is_err());
    }
}