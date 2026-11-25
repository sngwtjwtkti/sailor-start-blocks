//! Deterministic character assembly: continuous anatomical head, sealed spline lofts,
//! independent optical eyes and garments. No facial vertex is quantized to the body grid.
use crate::{animation::Rig, mesh::Vertex, mesh_gen::vert};
use glam::Vec3;
use std::f32::consts::{PI, TAU};

pub const CORNEA_MESH: u32 = 17;
pub const SCLERA: f32 = 4.0;
pub const IRIS: f32 = 5.0;
pub const PUPIL: f32 = 6.0;
pub const CORNEA: f32 = 7.0;
pub const TRIM: f32 = 8.0;
pub const MOUTH: f32 = 9.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CharacterStyle { Stylized, Realistic }
impl CharacterStyle {
    pub fn parse(s: &str) -> Option<Self> { match s { "stylized" => Some(Self::Stylized), "realistic" => Some(Self::Realistic), _ => None } }
    pub fn selected() -> Self { std::env::var("SAILOR_CHARACTER_STYLE").ok().and_then(|s| Self::parse(&s)).unwrap_or(Self::Stylized) }
    pub fn eye_radius(self) -> f32 { match self { Self::Stylized => 0.024, Self::Realistic => 0.0185 } }
    fn width(self) -> f32 { match self { Self::Stylized => 1.06, Self::Realistic => 0.97 } }
}

#[derive(Default)]
pub struct Assembly { pub vertices: Vec<Vertex>, pub indices: Vec<u32> }
impl Assembly {
    fn vertex(&mut self, p: Vec3, region: f32, mark: f32, joint: u32) -> u32 {
        let mut v = vert(p, Vec3::Y, [region, mark]); v.joints[0] = joint;
        self.vertices.push(v); (self.vertices.len() - 1) as u32
    }
    fn tri(&mut self, a: u32, b: u32, c: u32) { self.indices.extend([a, b, c]); }
    /// Closed latitude surface: unique poles, periodic rings, no duplicate seam vertices.
    fn sphere(&mut self, surface: impl Fn(f32, f32) -> Vec3, rings: u32, sides: u32, region: f32, mark: f32, joint: u32) {
        let first = self.vertex(surface(0.0, 0.0), region, mark, joint);
        for y in 1..rings { for x in 0..sides { self.vertex(surface(PI * y as f32 / rings as f32, TAU * x as f32 / sides as f32), region, mark, joint); } }
        let end = self.vertex(surface(PI, 0.0), region, mark, joint);
        for x in 0..sides { self.tri(first, first + 1 + x, first + 1 + (x + 1) % sides); }
        for y in 0..rings - 2 { for x in 0..sides {
            let a = first + 1 + y * sides + x; let b = first + 1 + y * sides + (x + 1) % sides;
            self.tri(a, a + sides, b); self.tri(b, a + sides, b + sides);
        } }
        let last = end - sides;
        for x in 0..sides { self.tri(last + x, end, last + (x + 1) % sides); }
    }
    fn ellipsoid(&mut self, c: Vec3, r: Vec3, region: f32, mark: f32, joint: u32) {
        self.sphere(|p, a| c + r * Vec3::new(p.sin() * a.sin(), p.cos(), p.sin() * a.cos()), 32, 48, region, mark, joint);
    }
    /// Sealed swept oval spline. Frame is parallel transported to avoid twist discontinuities.
    fn lock(&mut self, curve: impl Fn(f32) -> Vec3, width: f32, depth: f32, region: f32, joint: u32, steps: u32) {
        let sides = 12; let start = self.vertices.len() as u32;
        let mut axis = Vec3::X;
        for k in 0..=steps {
            let t = k as f32 / steps as f32; let p = curve(t);
            let tangent = (curve((t + 0.001).min(1.0)) - curve((t - 0.001).max(0.0))).normalize_or(Vec3::Y);
            axis = (axis - tangent * axis.dot(tangent)).normalize_or(Vec3::Z);
            let bitangent = tangent.cross(axis).normalize();
            let taper = (1.0 - t).powf(0.45) * 0.9 + 0.10;
            for x in 0..sides { let a = TAU * x as f32 / sides as f32;
                let id = self.vertex(p + (axis * width * a.cos() + bitangent * depth * a.sin()) * taper, region, 0.0, joint);
                self.vertices[id as usize].tangent = tangent.extend(1.0).into();
            }
        }
        let a = self.vertex(curve(0.0), region, 0.0, joint); let b = self.vertex(curve(1.0), region, 0.0, joint);
        for k in 0..steps { for x in 0..sides {
            let i = start + k * sides + x; let j = start + k * sides + (x + 1) % sides;
            self.tri(i, j, i + sides); self.tri(j, j + sides, i + sides);
        } }
        for x in 0..sides { self.tri(a, start + (x + 1) % sides, start + x); self.tri(b, start + steps * sides + x, start + steps * sides + (x + 1) % sides); }
    }
    fn finish(mut self) -> Self {
        // Fix each component's orientation using signed volume, then derive smooth area-weighted normals.
        // Closed parametric components are emitted sequentially; edge adjacency identifies their ranges.
        let mut parent: Vec<usize> = (0..self.vertices.len()).collect();
        fn root(p: &mut [usize], mut x: usize) -> usize { while p[x] != x { p[x] = p[p[x]]; x = p[x]; } x }
        for t in self.indices.chunks_exact(3) { let a = root(&mut parent, t[0] as usize); for &b in &t[1..] { let b = root(&mut parent, b as usize); parent[b] = a; } }
        let mut volume = vec![0.0f64; self.vertices.len()];
        for t in self.indices.chunks_exact(3) { let r = root(&mut parent, t[0] as usize); let p = |i: u32| Vec3::from(self.vertices[i as usize].pos); volume[r] += p(t[0]).dot(p(t[1]).cross(p(t[2]))) as f64; }
        let mut normals = vec![Vec3::ZERO; self.vertices.len()];
        for t in self.indices.chunks_exact_mut(3) {
            if volume[root(&mut parent, t[0] as usize)] < 0.0 { t.swap(1, 2); }
            let p = |i: u32| Vec3::from(self.vertices[i as usize].pos);
            let n = (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]));
            for &i in t.iter() { normals[i as usize] += n; }
        }
        for (v, n) in self.vertices.iter_mut().zip(normals) { v.normal = n.normalize_or(Vec3::Y).into(); }
        self
    }
}
fn gaussian(x: f32, y: f32, wx: f32, wy: f32) -> f32 { (-(x / wx).powi(2) - (y / wy).powi(2)).exp() }
pub fn head_origin(rig: &Rig) -> Vec3 { rig.bind_world[2].w_axis.truncate()-Vec3::Y*0.09 }
/// Smooth continuous anatomical face; relief is independent of any extraction grid.
pub fn head_point(style: CharacterStyle, theta: f32, phi: f32) -> Vec3 {
    let y = 0.0475 + theta.cos() * 0.2075;
    // Anatomical neck/jaw/skull profile: smooth Hermite interpolation, never a head balanced on a point.
    let profile = [(-0.16,0.0,0.0),(-0.13,0.050,0.049),(-0.06,0.051,0.050),(0.01,0.061,0.066),
        (0.045,0.085,0.078),(0.11,0.104,0.103),(0.16,0.101,0.100),(0.22,0.073,0.081),(0.255,0.0,0.0)];
    let k = profile.windows(2).position(|p|y<=p[1].0).unwrap_or(profile.len()-2);
    let (a,b)=(profile[k],profile[k+1]); let t=((y-a.0)/(b.0-a.0)).clamp(0.0,1.0);
    let channel = |c: usize| { let v=|i: usize|if c==1 {profile[i].1} else {profile[i].2};
        let prev=k.saturating_sub(1); let next=(k+2).min(profile.len()-1);
        let m0=(v(k+1)-v(prev))/(profile[k+1].0-profile[prev].0); let m1=(v(next)-v(k))/(profile[next].0-profile[k].0);
        ((2.0*t*t*t-3.0*t*t+1.0)*v(k)+(t*t*t-2.0*t*t+t)*m0*(b.0-a.0)+(-2.0*t*t*t+3.0*t*t)*v(k+1)+(t*t*t-t*t)*m1*(b.0-a.0)).max(0.0)
    };
    let x = phi.sin()*channel(1)*style.width();
    let mut z = phi.cos()*channel(2)+0.007;
    let front = (-phi.cos()).max(0.0).powi(8);
    let nose = 0.030 * gaussian(x, y - 0.087, 0.018, 0.016) + 0.015 * gaussian(x, y - 0.12, 0.012, 0.038);
    let lips = 0.008 * gaussian(x, y - 0.047, 0.027, 0.007) + 0.010 * gaussian(x, y - 0.035, 0.024, 0.007);
    let mouth = 0.004 * gaussian(x, y - 0.041, 0.026, 0.0015);
    let philtrum = 0.002 * gaussian(x, y - 0.063, 0.004, 0.012);
    let chin = 0.010 * gaussian(x, y - 0.019, 0.035, 0.020);
    let mut socket = 0.0; let mut cheek = 0.0;
    for s in [-1.0, 1.0] { socket += 0.012 * gaussian(x - s * 0.038, y - 0.126, style.eye_radius() * 1.1, 0.015); cheek += 0.004 * gaussian(x - s * 0.052, y - 0.085, 0.029, 0.026); }
    z -= front * (nose + lips + chin + cheek - socket - mouth - philtrum);
    Vec3::new(x, y, z)
}
fn face_surface(style: CharacterStyle,x: f32,y: f32) -> Vec3 {
    let theta=((y-0.0475)/0.2075).clamp(-1.0,1.0).acos();
    let width=head_point(style,theta,PI*0.5).x;
    head_point(style,theta,PI-(x/width.max(0.001)).clamp(-1.0,1.0).asin())
}
fn bezier(a: Vec3, b: Vec3, c: Vec3, d: Vec3, t: f32) -> Vec3 { let u = 1.0 - t; a*u*u*u + b*3.0*u*u*t + c*3.0*u*t*t + d*t*t*t }
fn eyes(out: &mut Assembly, glass: &mut Assembly, head: Vec3, style: CharacterStyle) {
    let r = style.eye_radius();
    for s in [-1.0, 1.0] {
        let e = head + Vec3::new(s * 0.038, 0.126, -0.081);
        // Visible eye is a natural flattened globe with a separate iris and pupil embedded at its anterior surface.
        out.ellipsoid(e, Vec3::new(r, r*0.53, r*0.75), SCLERA, -0.4, 2);
        let front = e - Vec3::Z * (r*0.75);
        out.ellipsoid(front + Vec3::Z*0.0005, Vec3::new(r*0.40, r*0.40, 0.0022), IRIS, -1.0, 2);
        out.ellipsoid(front - Vec3::Z*0.0016, Vec3::new(r*0.17, r*0.17, 0.0008), PUPIL, -1.0, 2);
        glass.ellipsoid(front - Vec3::Z*0.001, Vec3::new(r*0.46, r*0.46, 0.0038), CORNEA, 0.0, 2);
        for upper in [false, true] {
            let sign = if upper { 1.0 } else { -1.0 };
            let lid = |t: f32| { let a = PI*t; e + Vec3::new(-r*a.cos(), sign*r*0.52*a.sin() + s*0.001*(t-0.5), -r*0.69*a.sin() - 0.002) };
            out.lock(lid, 0.0017, 0.0015, 0.0, 2, 48);
            if upper {
                out.lock(|t| lid(t) + Vec3::new(0.0, 0.0007, -0.001), 0.00065, 0.00045, -1.0, 2, 48);
                for k in 0..12 { let t = 0.1 + k as f32*0.07; let a = lid(t); out.lock(|u| a + Vec3::new(s*0.002*u, 0.0025*u, -0.003*u*u), 0.0003, 0.00025, -1.0, 2, 6); }
            }
        }
        out.ellipsoid(e + Vec3::new(-s*r*0.93, -0.0006, -0.003), Vec3::new(0.0025, 0.0018, 0.002), 0.0, 0.4, 2); // tear duct
        out.lock(|t| head + Vec3::new(s*(0.017 + t*0.045), 0.156 + (PI*t).sin()*0.005, -0.092), 0.002, 0.0012, -1.0, 2, 32);
    }
}
fn hair(out: &mut Assembly, head: Vec3, style: CharacterStyle) {
    // Close-fitting sealed cap; front hairline rises above the brows, back reaches the nape.
    out.sphere(|p, a| { let front = (-a.cos()).max(0.0); let y = 0.137 + p.cos()*0.125; let cut = 0.045 + front*0.144;
        head + Vec3::new(p.sin()*a.sin()*0.108*style.width(), y.max(cut), p.sin()*a.cos()*0.116 + 0.018) }, 40, 64, -1.0, 0.0, 2);
    for k in 0..22 {
        let a = -1.25 + k as f32*0.112; let x = a.sin()*0.082;
        let root = head + Vec3::new(x, 0.238 + a.cos()*0.011, 0.013);
        let tip = head + Vec3::new(x + 0.028, 0.177 + (k as f32*0.7).sin()*0.009, -0.100);
        out.lock(|t| bezier(root, root + Vec3::new(0.025, 0.032, -0.035), tip + Vec3::new(-0.024, 0.025, -0.030), tip, t), 0.008, 0.004, -1.0, 2, 32);
    }
    for s in [-1.0, 1.0] { for k in 0..10 {
        let z = -0.040 + k as f32*0.014; let root = head + Vec3::new(s*0.072, 0.232, z);
        let tip = head + Vec3::new(s*0.108, 0.12 + k as f32*0.004, z+0.035);
        out.lock(|t| bezier(root, root + Vec3::new(s*0.050, 0.020, 0.0), tip + Vec3::Y*0.040, tip, t), 0.008, 0.004, -1.0, 2, 28);
    } }
    if style == CharacterStyle::Realistic {
        let root = head + Vec3::new(0.0, 0.16, 0.11);
        for k in 0..20 { let dx = (k as f32*2.4).sin()*0.020; let dz = (k as f32*2.4).cos()*0.012;
            out.lock(|t| bezier(root + Vec3::new(dx, 0.0, dz), root + Vec3::new(dx, -0.04, 0.085), root + Vec3::new(dx+0.020, -0.16, 0.09), root + Vec3::new(dx+0.04, -0.23, 0.04), t), 0.004, 0.003, -1.0, 2, 36);
        }
        for k in 0..36 { let a = k as f32*2.399; let root = head + Vec3::new(a.sin()*0.085, 0.22, a.cos()*0.080);
            out.lock(|t| root + Vec3::new(a.sin()*0.027*t, 0.019*(PI*t).sin()-0.032*t, a.cos()*0.030*t), 0.0004, 0.0003, -1.0, 2, 16); }
    }
}
fn garments(out: &mut Assembly, rig: &Rig) {
    let j = |i: usize| rig.bind_world[i].w_axis.truncate(); let chest = j(1); let hip = j(0);
    // Folded collar sides and their actual stitched piping, not painted colour discontinuities.
    for s in [-1.0, 1.0] {
        let a = chest + Vec3::new(s*0.034, 0.064, -0.052); let b = chest + Vec3::new(s*0.079, -0.022, -0.126);
        out.lock(|t| a.lerp(b,t) + Vec3::new(0.0, 0.006*(PI*t).sin(), -0.008*(PI*t).sin()), 0.014, 0.004, 1.0, 1, 24);
        out.lock(|t| a.lerp(b,t) - Vec3::Z*0.006, 0.0011, 0.0008, TRIM, 1, 24);
        for k in 0..16 { let p = a.lerp(b, k as f32/16.0) - Vec3::Z*0.007;
            out.lock(|t| p + Vec3::new(s*0.003*(t-0.5), 0.0, -0.0005), 0.0004, 0.0003, TRIM, 1, 3); }
    }
    // Shirt placket and buttons, following the ribcage silhouette.
    for k in 0..4 { out.ellipsoid(chest + Vec3::new(0.0, -0.07-k as f32*0.035, -0.152), Vec3::new(0.003, 0.003, 0.0018), TRIM, 0.0, 1); }
    for (el, sh) in [(4,3),(7,6)] { let a = j(el); let axis = (a-j(sh)).normalize(); let x = Vec3::Z; let z = axis.cross(x).normalize();
        out.lock(|t| a + (x*(TAU*t).cos()+z*(TAU*t).sin())*0.048, 0.0016, 0.0014, TRIM, sh as u32, 64); }
    // Tailored waistband piping and front seam stitches.
    out.lock(|t| hip + Vec3::new((TAU*t).sin()*0.174, 0.085, (TAU*t).cos()*0.133), 0.0018, 0.0013, TRIM, 0, 64);
    for s in [-1.0, 1.0] { out.lock(|t| hip + Vec3::new(s*(0.082+t*0.025), 0.058-t*0.08, -0.128+t*0.010), 0.0009, 0.0007, TRIM, 0, 20); }
}
pub fn cornea_mesh(style: CharacterStyle) -> Assembly {
    let rig = Rig::humanoid(); let mut unused = Assembly::default(); let mut glass = Assembly::default();
    eyes(&mut unused, &mut glass, head_origin(&rig), style); glass.finish()
}
/// Shader eye centre height/radius and micro-detail style, derived from the same bind skeleton as geometry.
pub fn eye_parameters(style: CharacterStyle) -> [f32; 3] {
    [head_origin(&Rig::humanoid()).y + 0.126, style.eye_radius(), if style == CharacterStyle::Realistic { 1.0 } else { 0.0 }]
}
pub fn generate(style: CharacterStyle) -> (Assembly, Assembly) {
    let rig = Rig::humanoid(); let head = head_origin(&rig);
    let (v, i) = crate::mesh_gen::body_mesh(); let mut out = Assembly { vertices: v, indices: i }; let mut glass = Assembly::default();
    out.sphere(|p,a| head + head_point(style,p,a), 384, 256, 0.0, 0.0, 2);
    // Continuous lip tint and cheek warmth coordinates; optical eye parts never interpolate into skin codes.
    for v in &mut out.vertices { if v.joints[0] == 2 { let q = Vec3::from(v.pos)-head;
        if q.y<0.0 { let blend=((q.y+0.13)/0.13).clamp(0.0,1.0); v.joints=[2,1,0,0]; v.weights=[blend,1.0-blend,0.0,0.0]; }
        if q.z < -0.050 && q.x.abs() < 0.030 && (q.y-0.041).abs() < 0.014 {
            v.uv[1] = 0.6*((0.014-(q.y-0.041).abs())/0.007).clamp(0.0,1.0)*((0.030-q.x.abs())/0.012).clamp(0.0,1.0);
        }
    } }
    for s in [-1.0,1.0] {
        out.ellipsoid(head + Vec3::new(s*0.105,0.110,0.008), Vec3::new(0.016,0.034,0.021), 0.0,0.0,2);
        out.ellipsoid(head + Vec3::new(s*0.112,0.110,-0.007), Vec3::new(0.006,0.019,0.003), 0.0,0.28,2);
        out.ellipsoid(head + face_surface(style,s*0.013,0.079)-Vec3::Z*0.0004, Vec3::new(0.0038,0.0018,0.001), MOUTH,0.0,2);
    }
    // Sealed mouth slit, teeth and tongue behind it (ready for future facial deformation).
    out.lock(|t| { let x=(t-0.5)*0.044; head+face_surface(style,x,0.041+0.002*(x/0.022).powi(2))-Vec3::Z*0.0008 },0.00085,0.00065,MOUTH,2,64);
    let inside=head+face_surface(style,0.0,0.041)+Vec3::Z*0.009;
    out.ellipsoid(inside+Vec3::Y*0.002,Vec3::new(0.017,0.003,0.002),SCLERA,-0.4,2);
    out.ellipsoid(inside-Vec3::Y*0.003+Vec3::Z*0.004,Vec3::new(0.013,0.002,0.003),0.0,0.6,2);
    eyes(&mut out,&mut glass,head,style); hair(&mut out,head,style); garments(&mut out,&rig);
    (out.finish(), glass.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn manifold(a: &Assembly) {
        use std::collections::HashMap;
        let mut edges = HashMap::new();
        for t in a.indices.chunks_exact(3) { let p = |i: u32| Vec3::from(a.vertices[i as usize].pos);
            assert!((p(t[1])-p(t[0])).cross(p(t[2])-p(t[0])).length_squared() > 1e-24, "no collapsed triangles");
            for k in 0..3 { let (x,y)=(t[k],t[(k+1)%3]); let e=edges.entry((x.min(y),x.max(y))).or_insert((0,0i32)); e.0+=1; e.1+=if x<y {1} else {-1}; }
        }
        assert!(edges.values().all(|&(n,w)| n==2 && w==0), "every component is sealed and consistently wound");
        for v in &a.vertices { assert!(v.pos.iter().chain(&v.normal).all(|x|x.is_finite())); assert!((Vec3::from(v.normal).length()-1.0).abs()<1e-4); assert!((v.weights.iter().sum::<f32>()-1.0).abs()<1e-5); }
    }
    #[test] fn both_character_styles_have_sealed_face_eyes_hair_and_garments() {
        for style in [CharacterStyle::Stylized,CharacterStyle::Realistic] { let (a,g)=generate(style); manifold(&a); manifold(&g);
            for r in [-1.0,0.0,1.0,2.0,3.0,SCLERA,IRIS,PUPIL,TRIM,MOUTH] { assert!(a.vertices.iter().filter(|v|v.uv[0]==r).count()>20,"region {r}"); }
            assert!(g.vertices.iter().all(|v|v.uv[0]==CORNEA && v.joints[0]==2));
        }
    }
    #[test] fn style_changes_proportions_and_realistic_hair_without_changing_bone_ownership() {
        let (a,_) = generate(CharacterStyle::Stylized); let (b,_) = generate(CharacterStyle::Realistic);
        assert!(CharacterStyle::Stylized.eye_radius()>CharacterStyle::Realistic.eye_radius()*1.2);
        assert_ne!(head_point(CharacterStyle::Stylized,PI*0.4,PI*0.5),head_point(CharacterStyle::Realistic,PI*0.4,PI*0.5));
        assert!(b.vertices.iter().filter(|v|v.uv[0]==-1.0).count()>a.vertices.iter().filter(|v|v.uv[0]==-1.0).count());
        assert!(a.vertices.iter().chain(&b.vertices).all(|v|v.joints.iter().all(|j|*j<17)));
    }
    #[test] fn character_geometry_is_byte_repeatable_for_each_style() {
        for style in [CharacterStyle::Stylized,CharacterStyle::Realistic] { let (a,g)=generate(style); let (b,h)=generate(style);
            assert_eq!(a.indices,b.indices); assert_eq!(g.indices,h.indices); assert_eq!(bytemuck::cast_slice::<Vertex,u8>(&a.vertices),bytemuck::cast_slice::<Vertex,u8>(&b.vertices));
            assert_eq!(bytemuck::cast_slice::<Vertex,u8>(&g.vertices),bytemuck::cast_slice::<Vertex,u8>(&h.vertices)); }
    }
    #[test] fn facial_relief_is_continuous_below_the_old_six_mm_grid() {
        let a=face_surface(CharacterStyle::Stylized,0.0,0.1300); let b=face_surface(CharacterStyle::Stylized,0.0,0.1301);
        assert!(a.distance(b)>0.0 && a.distance(b)<0.0003);
        assert!(face_surface(CharacterStyle::Realistic,0.0,0.087).z < face_surface(CharacterStyle::Realistic,0.0,0.200).z-0.02);
    }
}
