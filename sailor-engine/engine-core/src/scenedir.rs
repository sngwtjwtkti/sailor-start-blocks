//! Scene director: composes the landscape around a game's arena the way an environment artist would, from rules instead of luck.
//! Three depth bands (framing clutter, clustered mid-ground, dense treeline), a vista cone kept open toward a focal point, a leading
//! line of rocks and bushes into that vista, and one landmark at the focal point. Deterministic from the seed; everything is CPU data
//! (`terrain::Plant`), so it can be scored by `art_director` and thinned by device budget before any pixel is drawn.
use crate::environment::{Biome, EnvSpec};
use crate::terrain::{self, Plant, EXTENT, WATER_LEVEL};
use glam::{Vec2, Vec3};
use std::f32::consts::TAU;

/// Clear space kept around the play floor, metres.
pub const KEEPOUT_MARGIN: f32 = 4.0;
/// Half-angle of the open view toward the focal point.
pub const VISTA_HALF: f32 = 14.0 * std::f32::consts::PI / 180.0;
pub const SECTORS: usize = 24;
const CELL: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band { Near, Mid, Far }

/// Where things go: the arena, the depth of the landscape around it and the focal axis.
#[derive(Clone, Copy, Debug)]
pub struct Layout { pub half: [f32; 2], pub reach: f32, pub depth: f32, pub focal: Vec3, pub axis: Vec2 }

fn ang_diff(a: f32, b: f32) -> f32 { let d = (a - b).rem_euclid(TAU); d.min(TAU - d) }

impl Layout {
    pub fn new(half: [f32; 2], focal_xz: Option<[f32; 2]>) -> Self {
        let reach = EXTENT * 0.92; let hmax = half[0].max(half[1]);
        let depth = (reach - hmax - KEEPOUT_MARGIN).max(10.0);
        let f = focal_xz.map(Vec2::from).unwrap_or(Vec2::new(0.0, -(half[1] + KEEPOUT_MARGIN + 0.55 * depth)));
        let axis = if f.length() > 1e-3 { f.normalize() } else { Vec2::NEG_Y };
        Self { half, reach, depth, focal: Vec3::new(f.x, terrain::height(f.x, f.y), f.y), axis }
    }
    pub fn in_arena(&self, x: f32, z: f32) -> bool { x.abs() < self.half[0] + KEEPOUT_MARGIN && z.abs() < self.half[1] + KEEPOUT_MARGIN }
    /// Distance from the keep-out rectangle.
    pub fn edge_dist(&self, x: f32, z: f32) -> f32 { let dx = (x.abs() - (self.half[0] + KEEPOUT_MARGIN)).max(0.0); let dz = (z.abs() - (self.half[1] + KEEPOUT_MARGIN)).max(0.0); (dx * dx + dz * dz).sqrt() }
    pub fn band(&self, x: f32, z: f32) -> Band { let t = self.edge_dist(x, z) / self.depth; if t < 0.2 { Band::Near } else if t < 0.6 { Band::Mid } else { Band::Far } }
    pub fn angle(x: f32, z: f32) -> f32 { x.atan2(z) }
    pub fn in_vista(&self, x: f32, z: f32) -> bool { ang_diff(Self::angle(x, z), Self::angle(self.axis.x, self.axis.y)) < VISTA_HALF }
    pub fn sector(x: f32, z: f32) -> usize { (((Self::angle(x, z) + std::f32::consts::PI) / TAU * SECTORS as f32) as usize).min(SECTORS - 1) }
    pub fn vista_sector(&self, s: usize) -> bool { let c = (s as f32 + 0.5) / SECTORS as f32 * TAU - std::f32::consts::PI; ang_diff(c, Self::angle(self.axis.x, self.axis.y)) < VISTA_HALF + TAU / SECTORS as f32 * 0.5 }
}

fn band_index(b: Band) -> usize { match b { Band::Near => 0, Band::Mid => 1, Band::Far => 2 } }
fn smooth(e0: f32, e1: f32, x: f32) -> f32 { let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// The landmark placed at the focal point: a great tree where trees grow, a standing boulder elsewhere.
pub fn is_landmark(p: &Plant, lay: &Layout) -> bool { p.scale >= 1.5 && (p.pos.x - lay.focal.x).hypot(p.pos.z - lay.focal.z) < 1.0 }

/// Compose one landscape. `variant` shifts the seed so the director can try several and keep the best.
pub fn compose(env: &EnvSpec, half: [f32; 2], variant: u32) -> (Vec<Plant>, Layout) {
    let lay = Layout::new(half, env.focal); let prof = env.biome.profile(); let seed = env.seed.wrapping_add(variant.wrapping_mul(7919));
    let mut out: Vec<Plant> = vec![]; let n = (lay.reach / CELL) as i32;
    for j in -n..=n { for i in -n..=n {
        let (jx, jz) = (terrain::hash(i, j, seed ^ 41), terrain::hash(i, j, seed ^ 43));
        let (x, z) = ((i as f32 + jx) * CELL, (j as f32 + jz) * CELL);
        if x.abs().max(z.abs()) > lay.reach || lay.in_arena(x, z) { continue; }
        let h = terrain::height(x, z); if h < WATER_LEVEL + 0.35 { continue; }
        if (x - lay.focal.x).hypot(z - lay.focal.z) < 6.0 { continue; }
        let band = lay.band(x, z); let vista = lay.in_vista(x, z) && band != Band::Far;
        // Natural clumping: dense groves separated by thin ground, never an even sprinkle.
        let clump = 0.15 + 1.7 * smooth(0.35, 0.65, terrain::noise(x * 0.045, z * 0.045, seed ^ 5));
        let p = (prof.density[band_index(band)] * env.density * CELL * CELL / 100.0 * clump).min(0.95);
        if terrain::hash(i, j, seed ^ 47) > p { continue; }
        let w = terrain::splat_weights(h, 1.0 - terrain::normal(x, z).y, terrain::moisture(x, z)); let roll = terrain::hash(i, j, seed ^ 53);
        let mut kind = if roll < prof.mix[0] { 0u8 } else if roll < prof.mix[0] + prof.mix[1] { 1 } else { 2 };
        if w[2] > 0.5 || w[3] > 0.5 { kind = 2; } else if kind == 0 && w[0] < 0.35 { kind = 1; }
        if kind == 1 { if terrain::hash(i, j, seed ^ 71) < prof.under[0] { kind = 3; } else if terrain::hash(i, j, seed ^ 73) < prof.under[1] / (1.0 - prof.under[0]).max(0.1) { kind = 4; } } // understory: ferns, fallen logs
        if vista && kind == 0 { continue; } // the view toward the focal point stays open
        if vista && terrain::hash(i, j, seed ^ 59) > 0.3 { continue; }
        let band_scale = match band { Band::Near => 0.85, Band::Mid => 1.0, Band::Far => 1.2 };
        out.push(Plant { pos: Vec3::new(x, h, z), scale: (0.75 + terrain::hash(i, j, seed ^ 61) * 0.6) * band_scale, kind, tint: terrain::hash(i, j, seed ^ 67) });
    } }
    // Leading line: rocks and low bushes stepping toward the focal point, alternating sides.
    let (start, end) = (half[0].max(half[1]) + KEEPOUT_MARGIN + 2.0, lay.focal.x.hypot(lay.focal.z) - 6.0);
    let perp = Vec2::new(-lay.axis.y, lay.axis.x); let mut s = start; let mut k = 0u32;
    while s < end {
        let side = if k % 2 == 0 { 1.0 } else { -1.0 }; let r = terrain::hash(k as i32, 7, seed ^ 71); let q = lay.axis * s + perp * side * (3.5 + 1.5 * terrain::hash(k as i32, 9, seed ^ 73));
        let h = terrain::height(q.x, q.y);
        if h > WATER_LEVEL + 0.35 && q.x.abs().max(q.y.abs()) <= lay.reach { out.push(Plant { pos: Vec3::new(q.x, h, q.y), scale: 0.6 + 0.35 * terrain::hash(k as i32, 11, seed ^ 79), kind: if r < 0.55 { 2 } else { 1 }, tint: r }); }
        s += 5.0 + 2.0 * terrain::hash(k as i32, 13, seed ^ 83); k += 1;
    }
    // Landmark.
    if lay.focal.y > WATER_LEVEL + 0.35 { out.push(Plant { pos: lay.focal, scale: if prof.mix[0] >= 0.3 { 1.75 } else { 2.2 }, kind: if prof.mix[0] >= 0.3 { 0 } else { 2 }, tint: 0.85 }); }
    (out, lay)
}

/// Try several variants and keep the one the art director likes best (ties keep the earliest, so the result is deterministic).
pub fn compose_best(env: &EnvSpec, half: [f32; 2]) -> (Vec<Plant>, Layout, crate::art_director::Report) {
    let mut best: Option<(Vec<Plant>, Layout, crate::art_director::Report)> = None;
    for v in 0..6 {
        let (p, lay) = compose(env, half, v); let rep = crate::art_director::review(&p, &lay, env.biome);
        if best.as_ref().is_none_or(|b| rep.score > b.2.score) { best = Some((p, lay, rep)); }
    }
    best.expect("six variants were tried")
}

/// The landscape a game should be drawn with, thinned to fit `class`; None for games without an `environment` (they keep the default).
pub fn for_project(p: &crate::game::Project, class: DeviceClass) -> Option<Vec<Plant>> {
    let env = p.environment.as_ref()?; if !env.plants { return Some(vec![]); } let (plants, lay, _) = compose_best(env, p.world.half); Some(fit(&plants, &lay, class))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceClass { Phone, Laptop, Desktop }
impl DeviceClass {
    /// Draw items the landscape may use. Starting points, to be tuned on real devices.
    pub fn max_items(self) -> usize { match self { Self::Phone => 1200, Self::Laptop => 3000, Self::Desktop => 8000 } }
    pub fn from_env() -> Self { match std::env::var("SAILOR_DEVICE").as_deref() { Ok("phone") => Self::Phone, Ok("desktop") => Self::Desktop, _ => Self::Laptop } }
}
/// A tree draws two items (trunk + canopy), everything else one.
pub fn cost(p: &Plant) -> usize { if p.kind == 0 { 2 } else { 1 } }
pub fn total_cost(ps: &[Plant]) -> usize { ps.iter().map(cost).sum() }

/// Fit the landscape to a device budget without changing its shape: the landmark and one big plant per horizon sector are kept first,
/// then the rest thin out evenly (a stable hash order), so small clutter goes before the silhouette and the look stays the same.
pub fn fit(plants: &[Plant], lay: &Layout, class: DeviceClass) -> Vec<Plant> { fit_to(plants, lay, class.max_items()) }
/// `fit` with an explicit draw-item budget.
pub fn fit_to(plants: &[Plant], lay: &Layout, max: usize) -> Vec<Plant> {
    if total_cost(plants) <= max { return plants.to_vec(); }
    let mut pri: Vec<f32> = plants.iter().enumerate().map(|(i, p)| 1.0 + terrain::hash(i as i32, (p.pos.x * 7.0) as i32 ^ (p.pos.z * 13.0) as i32, 0x51) * 0.99).collect();
    let mut best: Vec<Option<usize>> = vec![None; SECTORS];
    for (i, p) in plants.iter().enumerate() {
        if lay.band(p.pos.x, p.pos.z) != Band::Far { continue; }
        let s = Layout::sector(p.pos.x, p.pos.z); if best[s].is_none_or(|b| p.scale > plants[b].scale) { best[s] = Some(i); }
    }
    for b in best.into_iter().flatten() { pri[b] = 2.5; }
    for (i, p) in plants.iter().enumerate() { if is_landmark(p, lay) { pri[i] = 3.5; } }
    let mut order: Vec<usize> = (0..plants.len()).collect(); order.sort_by(|a, b| pri[*b].total_cmp(&pri[*a]).then(a.cmp(b)));
    let (mut used, mut keep) = (0usize, vec![false; plants.len()]);
    for i in order { let c = cost(&plants[i]); if used + c <= max { used += c; keep[i] = true; } }
    plants.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn env(b: Biome) -> EnvSpec { EnvSpec { biome: b, ..Default::default() } }

    #[test]
    fn composition_is_deterministic_and_seed_sensitive() {
        let a = compose(&env(Biome::Forest), [20.0, 20.0], 0).0; let b = compose(&env(Biome::Forest), [20.0, 20.0], 0).0;
        assert_eq!(a.len(), b.len()); assert!(a.iter().zip(&b).all(|(p, q)| p.pos == q.pos && p.kind == q.kind && p.scale == q.scale));
        let c = compose(&EnvSpec { seed: 99, ..env(Biome::Forest) }, [20.0, 20.0], 0).0; assert!(a.len() != c.len() || a.iter().zip(&c).any(|(p, q)| p.pos != q.pos));
    }
    #[test]
    fn nothing_stands_on_the_play_floor_in_the_lake_or_outside_the_landscape() {
        for b in [Biome::Forest, Biome::Meadow, Biome::Rocky, Biome::Grove] { for half in [[12.0, 12.0], [20.0, 20.0], [40.0, 25.0]] {
            let (ps, lay) = compose(&env(b), half, 0); assert!(ps.len() > 60, "{b:?} {half:?}: {}", ps.len());
            for p in &ps { assert!(!lay.in_arena(p.pos.x, p.pos.z), "{b:?} inside the arena"); assert!(p.pos.y > WATER_LEVEL + 0.3 && p.pos.is_finite(), "underwater or non-finite"); assert!(p.pos.x.abs().max(p.pos.z.abs()) <= lay.reach + 1e-3); }
        } }
    }
    #[test]
    fn the_view_to_the_focal_point_stays_open_and_has_a_landmark_and_leading_line() {
        let (ps, lay) = compose(&env(Biome::Forest), [20.0, 20.0], 0);
        assert!(!ps.iter().any(|p| p.kind == 0 && lay.in_vista(p.pos.x, p.pos.z) && lay.band(p.pos.x, p.pos.z) != Band::Far && !is_landmark(p, &lay)), "no tree blocks the vista");
        assert!(ps.iter().any(|p| is_landmark(p, &lay)), "a landmark sits at the focal point");
        let on_line = ps.iter().filter(|p| p.kind != 0 && p.scale < 1.0 && ((p.pos.x * lay.axis.y - p.pos.z * lay.axis.x).abs() < 6.5) && p.pos.x * lay.axis.x + p.pos.z * lay.axis.y > 20.0).count();
        assert!(on_line >= 4, "rocks and bushes lead the eye: {on_line}");
    }
    #[test]
    fn biomes_differ_and_density_scales_the_scene() {
        let count = |b, k: u8| compose(&env(b), [20.0, 20.0], 0).0.iter().filter(|p| p.kind == k).count();
        assert!(count(Biome::Forest, 0) > count(Biome::Meadow, 0) * 2 && count(Biome::Rocky, 2) > count(Biome::Forest, 2) * 2);
        let n = |d| compose(&EnvSpec { density: d, ..env(Biome::Forest) }, [20.0, 20.0], 0).0.len(); assert!(n(2.0) > n(1.0) && n(1.0) > n(0.5));
    }
    #[test]
    fn forests_have_understory_ferns_and_logs_but_rock_country_barely() {
        let count = |b, k: u8| compose(&env(b), [20.0, 20.0], 0).0.iter().filter(|p| p.kind == k).count();
        assert!(count(Biome::Forest, 3) >= 5 && count(Biome::Forest, 4) >= 2, "ferns {} logs {}", count(Biome::Forest, 3), count(Biome::Forest, 4));
        assert!(count(Biome::Forest, 3) > count(Biome::Rocky, 3));
    }
    #[test]
    fn fitting_a_phone_budget_keeps_the_landmark_and_the_whole_horizon() {
        let (ps, lay) = compose(&EnvSpec { density: 2.0, ..env(Biome::Forest) }, [20.0, 20.0], 0); let budget = total_cost(&ps) / 2;
        let f = fit_to(&ps, &lay, budget); assert!(total_cost(&f) <= budget && f.len() < ps.len());
        assert!(f.iter().any(|p| is_landmark(p, &lay)));
        let sectors = |v: &[Plant]| (0..SECTORS).filter(|s| v.iter().any(|p| lay.band(p.pos.x, p.pos.z) == Band::Far && Layout::sector(p.pos.x, p.pos.z) == *s)).count();
        assert_eq!(sectors(&f), sectors(&ps), "no gap opens in the treeline");
        let g = fit_to(&ps, &lay, budget); assert!(f.iter().zip(&g).all(|(a, b)| a.pos == b.pos), "deterministic");
        assert_eq!(fit(&ps, &lay, DeviceClass::Desktop).len(), ps.len(), "a big budget changes nothing"); assert!(total_cost(&ps) < DeviceClass::Laptop.max_items(), "a dense forest fits a laptop: {}", total_cost(&ps));
    }
    #[test]
    fn best_of_several_is_never_worse_than_the_first() {
        let e = env(Biome::Forest); let (_, lay0) = compose(&e, [20.0, 20.0], 0); let first = crate::art_director::review(&compose(&e, [20.0, 20.0], 0).0, &lay0, Biome::Forest);
        assert!(compose_best(&e, [20.0, 20.0]).2.score >= first.score);
    }
}
