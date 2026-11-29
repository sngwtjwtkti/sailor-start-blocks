//! Bake a walkable grid from arbitrary triangle geometry: slope limit, headroom, step height, cliff edges, agent radius.
//! One walkable layer per cell (the highest floor with enough headroom); multi-floor buildings need one bake per floor.
use crate::nav::NavGrid;
use glam::{Vec2, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct NavParams { pub cell: f32, pub max_slope_deg: f32, pub agent_height: f32, pub agent_radius: f32, pub step_height: f32 }
impl Default for NavParams { fn default() -> Self { Self { cell: 0.5, max_slope_deg: 45.0, agent_height: 1.8, agent_radius: 0.4, step_height: 0.45 } } }

pub struct NavBake { pub grid: NavGrid, pub heights: Vec<Option<f32>> }
impl NavBake {
    pub fn height_at(&self, x: i32, y: i32) -> Option<f32> { if self.grid.in_bounds(x, y) { self.heights[(y * self.grid.w + x) as usize] } else { None } }
}

fn bary(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> Option<(f32, f32, f32)> {
    let d = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
    if d.abs() < 1e-9 { return None; }
    let w0 = ((b.y - c.y) * (p.x - c.x) + (c.x - b.x) * (p.y - c.y)) / d;
    let w1 = ((c.y - a.y) * (p.x - c.x) + (a.x - c.x) * (p.y - c.y)) / d;
    let w2 = 1.0 - w0 - w1; let e = -1e-5;
    (w0 >= e && w1 >= e && w2 >= e).then_some((w0, w1, w2))
}

pub fn bake(tris: &[[Vec3; 3]], min: Vec2, max: Vec2, p: &NavParams) -> NavBake {
    let (w, h) = (((max.x - min.x) / p.cell).ceil() as i32, ((max.y - min.y) / p.cell).ceil() as i32);
    let mut hits: Vec<Vec<(f32, bool)>> = vec![vec![]; (w * h) as usize];
    let min_ny = p.max_slope_deg.to_radians().cos();
    for t in tris {
        let n = (t[1] - t[0]).cross(t[2] - t[0]); let nl = n.length(); if nl < 1e-9 { continue; }
        let walkable = n.y / nl >= min_ny;
        let (lo, hi) = (t.iter().fold(Vec2::splat(f32::MAX), |m, v| m.min(Vec2::new(v.x, v.z))), t.iter().fold(Vec2::splat(f32::MIN), |m, v| m.max(Vec2::new(v.x, v.z))));
        let (x0, y0) = (((lo.x - min.x) / p.cell).floor() as i32, ((lo.y - min.y) / p.cell).floor() as i32);
        let (x1, y1) = (((hi.x - min.x) / p.cell).floor() as i32, ((hi.y - min.y) / p.cell).floor() as i32);
        for cy in y0.max(0)..=y1.min(h - 1) { for cx in x0.max(0)..=x1.min(w - 1) {
            let c = min + Vec2::new(cx as f32 + 0.5, cy as f32 + 0.5) * p.cell;
            if let Some((a, b, d)) = bary(c, Vec2::new(t[0].x, t[0].z), Vec2::new(t[1].x, t[1].z), Vec2::new(t[2].x, t[2].z)) {
                hits[(cy * w + cx) as usize].push((a * t[0].y + b * t[1].y + d * t[2].y, walkable));
            }
        } }
    }
    let mut heights: Vec<Option<f32>> = hits.iter().map(|hs| {
        let mut hs = hs.clone(); hs.sort_by(|a, b| a.0.total_cmp(&b.0));
        (0..hs.len()).rev().find(|&i| hs[i].1 && hs.get(i + 1..).map_or(true, |above| above.iter().all(|a| a.0 - hs[i].0 < 0.02 || a.0 - hs[i].0 >= p.agent_height))).map(|i| hs[i].0)
    }).collect();
    let at = |hv: &Vec<Option<f32>>, x: i32, y: i32| if x < 0 || y < 0 || x >= w || y >= h { None } else { hv[(y * w + x) as usize] };
    let mut blocked: Vec<bool> = heights.iter().map(|v| v.is_none()).collect();
    for y in 0..h { for x in 0..w {
        let Some(hc) = at(&heights, x, y) else { continue };
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if let Some(hn) = at(&heights, x + dx, y + dy) { if (hn - hc).abs() > p.step_height { blocked[(y * w + x) as usize] = true; } }
        }
    } }
    let r = (p.agent_radius / p.cell).ceil() as i32; let base = blocked.clone();
    for y in 0..h { for x in 0..w { if base[(y * w + x) as usize] {
        for dy in -r..=r { for dx in -r..=r { if ((dx * dx + dy * dy) as f32).sqrt() <= r as f32 + 1e-3 && x + dx >= 0 && y + dy >= 0 && x + dx < w && y + dy < h { blocked[((y + dy) * w + x + dx) as usize] = true; } } }
    } } }
    let mut grid = NavGrid::new(w, h, p.cell, min);
    for y in 0..h { for x in 0..w { if blocked[(y * w + x) as usize] { grid.set_blocked(x, y, true); } } }
    for (i, b) in blocked.iter().enumerate() { if *b { heights[i] = heights[i]; } }
    NavBake { grid, heights }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn quad(a: Vec3, b: Vec3, c: Vec3, d: Vec3, up: bool) -> Vec<[Vec3; 3]> {
        let mut t = vec![[a, b, c], [a, c, d]];
        for tri in &mut t { let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]); if (n.y > 0.0) != up { tri.swap(1, 2); } } t
    }
    fn floor(w: f32, d: f32, y: f32) -> Vec<[Vec3; 3]> { quad(Vec3::new(0.0, y, 0.0), Vec3::new(w, y, 0.0), Vec3::new(w, y, d), Vec3::new(0.0, y, d), true) }
    fn boxy(x0: f32, z0: f32, x1: f32, z1: f32, top: f32) -> Vec<[Vec3; 3]> {
        let mut t = quad(Vec3::new(x0, top, z0), Vec3::new(x1, top, z0), Vec3::new(x1, top, z1), Vec3::new(x0, top, z1), true);
        t.extend(quad(Vec3::new(x0, 0.0, z0), Vec3::new(x1, 0.0, z0), Vec3::new(x1, top, z0), Vec3::new(x0, top, z0), true)); t
    }
    fn p() -> NavParams { NavParams { cell: 1.0, agent_radius: 0.0, ..Default::default() } }
    fn bake_it(t: &[[Vec3; 3]], p: &NavParams) -> NavBake { bake(t, Vec2::ZERO, Vec2::new(20.0, 20.0), p) }
    #[test]
    fn flat_ground_is_fully_walkable_and_pathable() {
        let b = bake_it(&floor(20.0, 20.0, 0.0), &p());
        assert!((0..20).all(|x| (0..20).all(|y| !b.grid.is_blocked(x, y))));
        assert!(b.grid.path(Vec2::new(1.0, 1.0), Vec2::new(18.0, 18.0)).is_some());
    }
    #[test]
    fn tall_obstacle_is_blocked_and_paths_go_around() {
        let mut t = floor(20.0, 20.0, 0.0); t.extend(boxy(8.0, 0.0, 12.0, 15.0, 2.0));
        let b = bake_it(&t, &p());
        assert!(b.grid.is_blocked(8, 5) && b.grid.is_blocked(11, 5), "platform rim is a cliff"); assert!(!b.grid.is_blocked(2, 5) && !b.grid.is_blocked(16, 5));
        let path = b.grid.path(Vec2::new(2.5, 5.5), Vec2::new(17.5, 5.5)).unwrap(); assert!(path.iter().any(|q| q.y > 14.0), "{path:?}");
    }
    #[test]
    fn slope_limit_separates_ramps_from_walls() {
        let ramp = |rise: f32| { let mut t = floor(5.0, 20.0, 0.0); t.extend(quad(Vec3::new(15.0, 0.0, 0.0), Vec3::new(20.0, 0.0, 0.0), Vec3::new(20.0, 0.0, 20.0), Vec3::new(15.0, 0.0, 20.0), true)); t.extend(quad(Vec3::new(5.0, 0.0, 0.0), Vec3::new(15.0, rise, 0.0), Vec3::new(15.0, rise, 20.0), Vec3::new(5.0, 0.0, 20.0), true)); bake_it(&t, &NavParams { step_height: 2.0, ..p() }) };
        assert!(!ramp(3.0).grid.is_blocked(10, 10), "about 17 degrees is fine"); assert!(ramp(25.0).grid.is_blocked(10, 10), "about 68 degrees is a wall");
    }
    #[test]
    fn stairs_pass_when_each_step_is_small_and_fail_when_tall() {
        let stairs = |rise: f32| { let mut t = vec![]; for i in 0..6 { t.extend(quad(Vec3::new(i as f32 * 3.0, rise * i as f32, 0.0), Vec3::new(i as f32 * 3.0 + 3.0, rise * i as f32, 0.0), Vec3::new(i as f32 * 3.0 + 3.0, rise * i as f32, 20.0), Vec3::new(i as f32 * 3.0, rise * i as f32, 20.0), true)); } bake(&t, Vec2::ZERO, Vec2::new(18.0, 20.0), &p()) };
        let ok = stairs(0.3); assert!(ok.grid.path(Vec2::new(1.5, 10.5), Vec2::new(16.5, 10.5)).is_some());
        let bad = stairs(1.0); assert!(bad.grid.path(Vec2::new(1.5, 10.5), Vec2::new(16.5, 10.5)).is_none());
    }
    #[test]
    fn low_ceiling_blocks_but_tall_enough_does_not() {
        let with_ceiling = |y: f32| { let mut t = floor(20.0, 20.0, 0.0); t.extend(quad(Vec3::new(6.0, y, 0.0), Vec3::new(14.0, y, 0.0), Vec3::new(14.0, y, 20.0), Vec3::new(6.0, y, 20.0), false)); bake_it(&t, &p()) };
        assert!(with_ceiling(1.2).grid.is_blocked(10, 10)); assert!(!with_ceiling(2.5).grid.is_blocked(10, 10));
    }
    #[test]
    fn agent_radius_keeps_distance_from_walls() {
        let mut t = floor(20.0, 20.0, 0.0); t.extend(boxy(10.0, 0.0, 11.0, 20.0, 2.0));
        let thin = bake_it(&t, &p()); let fat = bake_it(&t, &NavParams { agent_radius: 1.0, ..p() });
        assert!(!thin.grid.is_blocked(8, 5) && fat.grid.is_blocked(8, 5), "erosion adds a safety margin");
        assert!(thin.height_at(2, 2) == Some(0.0));
    }
}
