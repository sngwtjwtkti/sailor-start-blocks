//! The four generation routes behind one trait. C (organic composer), D (hard
//! surface assembler) and B (silhouette turnaround reconstruction) run inside
//! the engine. A (direct text-to-3D model) is an adapter slot: it reports
//! `Unavailable` until a model is connected and never fakes a result.
use super::mesher::{gradient, polygonize, Grid, IsoMesh};
use super::plan::{BodyPlan, ChainKind};
use super::sdf;
use super::spec::{CharacterSpec, RouteId, Surface};
use glam::Vec3;

#[derive(Debug, Clone, PartialEq)]
pub enum Availability { Ready, Unavailable(String) }

#[derive(Debug, Clone, Copy)]
pub struct Quality { pub cells: u32, pub cage_cells: u32 }
impl Default for Quality { fn default() -> Self { Quality { cells: 96, cage_cells: 20 } } }

/// Extra non-mesh geometry a route contributes (facial landmarks, hair roots).
#[derive(Debug, Clone)]
pub struct ExtraCloud { pub part: String, pub tags: Vec<String>, pub names: Vec<String>, pub positions: Vec<[f32; 3]>, pub normals: Vec<[f32; 3]> }

pub struct RouteOutput {
    pub route: RouteId,
    pub grid: Grid,
    pub mesh: IsoMesh,
    pub normals: Vec<[f32; 3]>,
    /// Owning plan segment per triangle.
    pub triangle_segments: Vec<u32>,
    pub materials: Vec<String>,
    pub triangle_materials: Vec<u32>,
    pub cage: IsoMesh,
    pub cage_segments: Vec<u32>,
    pub extras: Vec<ExtraCloud>,
    pub notes: Vec<String>,
}

pub trait GeometryRoute {
    fn id(&self) -> RouteId;
    fn availability(&self, spec: &CharacterSpec) -> Availability;
    fn generate(&self, spec: &CharacterSpec, plan: &BodyPlan, q: Quality) -> Result<RouteOutput, String>;
}

fn label_and_normals(plan: &BodyPlan, f: &dyn Fn(Vec3) -> f32, m: &IsoMesh, e: f32) -> (Vec<[f32; 3]>, Vec<u32>) {
    let normals = m.positions.iter().map(|p| gradient(f, Vec3::from(*p), e).into()).collect();
    let segs = m.indices.chunks(3).map(|t| {
        let c = t.iter().map(|&i| Vec3::from(m.positions[i as usize])).sum::<Vec3>() / 3.0;
        sdf::eval(plan, c).1 as u32
    }).collect();
    (normals, segs)
}

fn from_field(route: RouteId, plan: &BodyPlan, q: Quality, f: &dyn Fn(Vec3) -> f32) -> RouteOutput {
    let (lo, hi) = sdf::bounds(plan);
    let grid = Grid::sample(lo, hi, adaptive_cells(plan, q.cells, lo, hi), f);
    let mesh = polygonize(&grid);
    let (normals, triangle_segments) = label_and_normals(plan, f, &mesh, grid.h * 0.5);
    let cg = Grid::sample(lo, hi, q.cage_cells, f);
    let cage = polygonize(&cg);
    let (_, cage_segments) = label_and_normals(plan, f, &cage, cg.h * 0.5);
    let n = triangle_segments.len();
    RouteOutput { route, grid, mesh, normals, triangle_segments, materials: vec![], triangle_materials: vec![0; n], cage, cage_segments, extras: vec![], notes: vec![] }
}

/// Raises resolution until the thinnest part spans at least ~2.5 voxels (capped at 2x).
pub fn adaptive_cells(plan: &BodyPlan, cells: u32, lo: Vec3, hi: Vec3) -> u32 {
    let thin = plan.segments.iter().map(|s| s.r0.min(s.r1)).fold(f32::INFINITY, f32::min);
    let need = ((hi - lo).max_element() / (thin * 2.0 / 2.5)).ceil() as u32;
    need.clamp(cells, cells * 2)
}

/// Projects a point onto the isosurface with a few Newton steps.
fn project(f: &dyn Fn(Vec3) -> f32, mut p: Vec3, e: f32) -> Vec3 {
    for _ in 0..8 { let d = f(p); let g = gradient(f, p, e); p -= g * d; }
    p
}

pub struct OrganicComposer;
impl GeometryRoute for OrganicComposer {
    fn id(&self) -> RouteId { RouteId::C }
    fn availability(&self, spec: &CharacterSpec) -> Availability {
        if spec.surface == Surface::Organic { Availability::Ready } else { Availability::Unavailable("hard-surface specs go to the parametric assembler".into()) }
    }
    fn generate(&self, spec: &CharacterSpec, plan: &BodyPlan, q: Quality) -> Result<RouteOutput, String> {
        let f = |p: Vec3| sdf::distance(plan, p);
        let mut out = from_field(RouteId::C, plan, q, &f);
        out.materials = vec!["skin".into()];
        let e = out.grid.h * 0.5;
        if let Some(h) = plan.head {
            let s = &plan.segments[h];
            let c = Vec3::from(s.a); let r = s.r0;
            // Facial bed landmarks (front = −Z), projected onto the real surface.
            let marks: [(&str, Vec3); 9] = [
                ("eye.l", Vec3::new(0.38, 0.12, -0.92)), ("eye.r", Vec3::new(-0.38, 0.12, -0.92)),
                ("brow.l", Vec3::new(0.38, 0.38, -0.85)), ("brow.r", Vec3::new(-0.38, 0.38, -0.85)),
                ("nose_tip", Vec3::new(0.0, -0.08, -1.0)), ("mouth.l", Vec3::new(0.25, -0.42, -0.87)),
                ("mouth.r", Vec3::new(-0.25, -0.42, -0.87)), ("chin", Vec3::new(0.0, -0.75, -0.66)), ("forehead", Vec3::new(0.0, 0.65, -0.76)),
            ];
            let pos: Vec<[f32; 3]> = marks.iter().map(|(_, d)| project(&f, c + d.normalize() * r, e).into()).collect();
            let nrm: Vec<[f32; 3]> = pos.iter().map(|p| gradient(&f, Vec3::from(*p), e).into()).collect();
            out.extras.push(ExtraCloud { part: "face_bed".into(), tags: vec!["landmarks".into()], names: marks.iter().map(|m| m.0.to_string()).collect(), positions: pos, normals: nrm });
            // Scalp hair roots: Fibonacci points on the upper/back cap, behind the hairline.
            let mut roots = vec![]; let mut rn = vec![];
            let n = 256; let ga = std::f32::consts::PI * (3.0 - 5f32.sqrt());
            for i in 0..n {
                let y = 1.0 - (i as f32 + 0.5) / n as f32 * 2.0; let rad = (1.0 - y * y).sqrt(); let th = ga * i as f32;
                let d = Vec3::new(rad * th.cos(), y, rad * th.sin());
                if d.y < 0.05 || (d.z < -0.55 && d.y < 0.6) { continue; }
                let p = project(&f, c + d * r, e); roots.push(p.into()); rn.push(gradient(&f, p, e).into());
            }
            let k = roots.len();
            out.extras.push(ExtraCloud { part: "hair_root".into(), tags: vec!["groom_guides".into()], names: (0..k).map(|i| format!("root{i}")).collect(), positions: roots, normals: rn });
        }
        out.notes.push(format!("organic composer: {} segments, smooth blend {:.3} m", plan.segments.len(), plan.blend));
        let _ = spec;
        Ok(out)
    }
}

pub struct HardSurfaceAssembler;
impl GeometryRoute for HardSurfaceAssembler {
    fn id(&self) -> RouteId { RouteId::D }
    fn availability(&self, _: &CharacterSpec) -> Availability { Availability::Ready }
    fn generate(&self, _spec: &CharacterSpec, plan: &BodyPlan, q: Quality) -> Result<RouteOutput, String> {
        let f = |p: Vec3| sdf::distance(plan, p);
        let mut out = from_field(RouteId::D, plan, q, &f);
        out.materials = vec!["armor".into(), "joint".into()];
        // Limb segments are armour plates; torso/head/neck read as housings with joint trim.
        out.triangle_materials = out.triangle_segments.iter().map(|&s| if matches!(plan.segments[s as usize].part.as_str(), "neck" | "hand" | "foot") { 1 } else { 0 }).collect();
        out.notes.push("parametric assembler: hard union of rounded boxes".into());
        Ok(out)
    }
}

/// Orthographic silhouette: `axis` is the dropped axis (0 = side view, 2 = front view, 1 = top).
#[derive(Debug, Clone)]
pub struct Silhouette { pub axis: usize, pub origin: [f32; 2], pub pixel: f32, pub w: u32, pub h: u32, pub mask: Vec<bool> }
impl Silhouette {
    pub fn contains(&self, p: Vec3) -> bool {
        let (u, v) = match self.axis { 0 => (p.z, p.y), 1 => (p.x, p.z), _ => (p.x, p.y) };
        let i = ((u - self.origin[0]) / self.pixel).floor(); let j = ((v - self.origin[1]) / self.pixel).floor();
        if i < 0.0 || j < 0.0 || i >= self.w as f32 || j >= self.h as f32 { return false; }
        self.mask[(j as u32 * self.w + i as u32) as usize]
    }
}

/// Renders the three orthographic silhouettes of a plan (used to self-check Route B
/// and as the hand-off format for concept turnaround images).
pub fn render_silhouettes(plan: &BodyPlan, res: u32) -> Vec<Silhouette> {
    let (lo, hi) = sdf::bounds(plan);
    [0usize, 1, 2].iter().map(|&axis| {
        let (u0, v0, u1, v1, d0, d1) = match axis { 0 => (lo.z, lo.y, hi.z, hi.y, lo.x, hi.x), 1 => (lo.x, lo.z, hi.x, hi.z, lo.y, hi.y), _ => (lo.x, lo.y, hi.x, hi.y, lo.z, hi.z) };
        let pixel = (u1 - u0).max(v1 - v0) / res as f32;
        let w = ((u1 - u0) / pixel).ceil() as u32; let h = ((v1 - v0) / pixel).ceil() as u32;
        let steps = (res * 2).max(16);
        let mut mask = vec![false; (w * h) as usize];
        for j in 0..h { for i in 0..w {
            let (u, v) = (u0 + (i as f32 + 0.5) * pixel, v0 + (j as f32 + 0.5) * pixel);
            mask[(j * w + i) as usize] = (0..steps).any(|k| {
                let d = d0 + (d1 - d0) * (k as f32 + 0.5) / steps as f32;
                let p = match axis { 0 => Vec3::new(d, v, u), 1 => Vec3::new(u, d, v), _ => Vec3::new(u, v, d) };
                sdf::distance(plan, p) < 0.0
            });
        } }
        Silhouette { axis, origin: [u0, v0], pixel, w, h, mask }
    }).collect()
}

/// Route B: carve a visual hull from turnaround silhouettes, then smooth it into a field.
pub struct TurnaroundReconstructor { pub views: Vec<Silhouette> }
impl GeometryRoute for TurnaroundReconstructor {
    fn id(&self) -> RouteId { RouteId::B }
    fn availability(&self, _: &CharacterSpec) -> Availability {
        if self.views.len() >= 2 { Availability::Ready } else { Availability::Unavailable("needs at least two turnaround silhouettes; no concept image generator is connected".into()) }
    }
    fn generate(&self, _spec: &CharacterSpec, plan: &BodyPlan, q: Quality) -> Result<RouteOutput, String> {
        if self.views.len() < 2 { return Err("not enough views".into()); }
        let views = &self.views;
        let (lo, hi) = sdf::bounds(plan);
        let hull = |p: Vec3| if views.iter().all(|v| v.contains(p)) { -1.0f32 } else { 1.0 };
        let mut grid = Grid::sample(lo, hi, q.cells, &hull);
        // Two box-blur passes turn the binary hull into a smooth zero crossing.
        for _ in 0..2 { grid.values = blur(&grid); }
        grid.values.iter_mut().for_each(|v| if *v == 0.0 { *v = 1e-7 });
        grid.seal();
        let mesh = polygonize(&grid);
        let g2 = grid.clone();
        let f = move |p: Vec3| trilinear(&g2, p);
        let (normals, triangle_segments) = label_and_normals(plan, &f, &mesh, grid.h);
        let mut cg = Grid::sample(lo, hi, q.cage_cells, &hull); cg.values = blur(&cg); cg.values.iter_mut().for_each(|v| if *v == 0.0 { *v = 1e-7 }); cg.seal();
        let cage = polygonize(&cg);
        let (_, cage_segments) = label_and_normals(plan, &f, &cage, grid.h);
        let n = triangle_segments.len();
        Ok(RouteOutput { route: RouteId::B, grid, mesh, normals, triangle_segments, materials: vec!["skin".into()], triangle_materials: vec![0; n], cage, cage_segments, extras: vec![],
            notes: vec![format!("visual hull from {} silhouettes; semantic labels from the spec's body plan", views.len())] })
    }
}

fn blur(g: &Grid) -> Vec<f32> {
    let [nx, ny, nz] = g.dims.map(|d| d as i32);
    let mut out = g.values.clone();
    for z in 0..nz { for y in 0..ny { for x in 0..nx {
        let mut s = 0.0; let mut c = 0.0;
        for dz in -1..=1 { for dy in -1..=1 { for dx in -1..=1 {
            let (a, b, cc) = (x + dx, y + dy, z + dz);
            if a < 0 || b < 0 || cc < 0 || a >= nx || b >= ny || cc >= nz { continue; }
            s += g.values[g.idx(a as u32, b as u32, cc as u32)]; c += 1.0;
        } } }
        out[g.idx(x as u32, y as u32, z as u32)] = s / c;
    } } }
    out
}

pub fn trilinear(g: &Grid, p: Vec3) -> f32 {
    let q = (p - g.origin) / g.h;
    let mx = |k: usize| (g.dims[k] - 2) as f32;
    let (x, y, z) = (q.x.clamp(0.0, mx(0)), q.y.clamp(0.0, mx(1)), q.z.clamp(0.0, mx(2)));
    let (ix, iy, iz) = (x.floor() as u32, y.floor() as u32, z.floor() as u32);
    let (fx, fy, fz) = (x - ix as f32, y - iy as f32, z - iz as f32);
    let v = |a: u32, b: u32, c: u32| g.values[g.idx(ix + a, iy + b, iz + c)];
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    l(l(l(v(0, 0, 0), v(1, 0, 0), fx), l(v(0, 1, 0), v(1, 1, 0), fx), fy), l(l(v(0, 0, 1), v(1, 0, 1), fx), l(v(0, 1, 1), v(1, 1, 1), fx), fy), fz)
}

/// Route A slot: a direct text-to-3D model. No model is bundled or connected, so it
/// reports why and the router falls back; a connected adapter replaces this.
pub struct DirectGenerative { pub endpoint: Option<String> }
impl GeometryRoute for DirectGenerative {
    fn id(&self) -> RouteId { RouteId::A }
    fn availability(&self, _: &CharacterSpec) -> Availability {
        match &self.endpoint { None => Availability::Unavailable("no text-to-3D model is connected".into()), Some(_) => Availability::Unavailable("text-to-3D adapter transport is not implemented in the engine yet".into()) }
    }
    fn generate(&self, _: &CharacterSpec, _: &BodyPlan, _: Quality) -> Result<RouteOutput, String> { Err("route A unavailable".into()) }
}

/// Picks the first ready route in the spec's preference order.
pub fn route(spec: &CharacterSpec, routes: &[&dyn GeometryRoute]) -> (Option<usize>, Vec<String>) {
    let mut log = vec![];
    for want in &spec.routes {
        if let Some(i) = routes.iter().position(|r| r.id() == *want) {
            match routes[i].availability(spec) { Availability::Ready => { log.push(format!("route {want:?}: ready")); return (Some(i), log); }
                Availability::Unavailable(why) => log.push(format!("route {want:?}: skipped ({why})")) }
        }
    }
    (None, log)
}

pub fn has_kind(plan: &BodyPlan, k: ChainKind) -> bool { plan.count(k) > 0 }
