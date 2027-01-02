//! Grid navigation: obstacle rasterization, deterministic 8-way A* without corner cutting, line-of-sight smoothing, separation steering.
use glam::{Vec2, Vec3};
use std::{cmp::Reverse, collections::BinaryHeap};

#[derive(Clone, Debug)]
pub struct NavGrid { pub w: i32, pub h: i32, pub cell: f32, pub origin: Vec2, blocked: Vec<bool> }
impl NavGrid {
    pub fn new(w: i32, h: i32, cell: f32, origin: Vec2) -> Self { Self { w, h, cell, origin, blocked: vec![false; (w * h) as usize] } }
    fn idx(&self, x: i32, y: i32) -> usize { (y * self.w + x) as usize }
    pub fn in_bounds(&self, x: i32, y: i32) -> bool { x >= 0 && y >= 0 && x < self.w && y < self.h }
    pub fn is_blocked(&self, x: i32, y: i32) -> bool { !self.in_bounds(x, y) || self.blocked[self.idx(x, y)] }
    pub fn set_blocked(&mut self, x: i32, y: i32, b: bool) { if self.in_bounds(x, y) { let i = self.idx(x, y); self.blocked[i] = b; } }
    pub fn cell_of(&self, p: Vec2) -> (i32, i32) { let q = (p - self.origin) / self.cell; (q.x.floor() as i32, q.y.floor() as i32) }
    pub fn center(&self, x: i32, y: i32) -> Vec2 { self.origin + Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * self.cell }
    /// Block every cell touched by a box (XZ footprint), grown by `margin` for agent radius.
    pub fn add_box(&mut self, pos: Vec3, half: Vec3, margin: f32) {
        let (lo, hi) = (Vec2::new(pos.x - half.x - margin, pos.z - half.z - margin), Vec2::new(pos.x + half.x + margin, pos.z + half.z + margin));
        let (x0, y0) = self.cell_of(lo); let (x1, y1) = self.cell_of(hi);
        for y in y0..=y1 { for x in x0..=x1 { self.set_blocked(x, y, true); } }
    }
    fn walkable_step(&self, x: i32, y: i32, dx: i32, dy: i32) -> bool {
        if self.is_blocked(x + dx, y + dy) { return false; }
        dx == 0 || dy == 0 || (!self.is_blocked(x + dx, y) && !self.is_blocked(x, y + dy))
    }
    fn line_clear(&self, a: (i32, i32), b: (i32, i32)) -> bool {
        let (mut x, mut y) = a; let (dx, dy) = ((b.0 - a.0).abs(), -(b.1 - a.1).abs());
        let (sx, sy) = (if a.0 < b.0 { 1 } else { -1 }, if a.1 < b.1 { 1 } else { -1 });
        let mut err = dx + dy;
        loop {
            if self.is_blocked(x, y) { return false; }
            if (x, y) == b { return true; }
            let e2 = 2 * err; let (mut mx, mut my) = (0, 0);
            if e2 >= dy { err += dy; x += sx; mx = sx; }
            if e2 <= dx { err += dx; y += sy; my = sy; }
            if mx != 0 && my != 0 && (self.is_blocked(x - mx, y) || self.is_blocked(x, y - my)) { return false; }
        }
    }
    /// Shortest path in world space (cell centers, start and goal exact), smoothed. None when unreachable.
    /// The free spot nearest to `p`, at most `reach` metres away: how you get to something that stands on a table or against a wall.
    pub fn beside(&self, p: Vec2, reach: f32) -> Vec2 { let (x, y) = self.cell_of(p); if !self.is_blocked(x, y) { return p; } let r = (reach / self.cell).ceil() as i32; (-r..=r).flat_map(|i| (-r..=r).map(move |j| (x + i, y + j))).filter(|(i, j)| !self.is_blocked(*i, *j)).map(|(i, j)| self.center(i, j)).filter(|q| q.distance(p) <= reach).min_by(|a, b| a.distance(p).total_cmp(&b.distance(p))).unwrap_or(p) }
    pub fn path(&self, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
        let (s, g) = (self.cell_of(from), self.cell_of(to));
        if self.is_blocked(s.0, s.1) || self.is_blocked(g.0, g.1) { return None; }
        let n = (self.w * self.h) as usize;
        let mut cost = vec![u32::MAX; n]; let mut prev = vec![usize::MAX; n];
        let h = |x: i32, y: i32| { let (dx, dy) = ((x - g.0).abs() as u32, (y - g.1).abs() as u32); 10 * dx.max(dy) + 4 * dx.min(dy) };
        let mut open = BinaryHeap::new();
        cost[self.idx(s.0, s.1)] = 0; open.push(Reverse((h(s.0, s.1), self.idx(s.0, s.1))));
        while let Some(Reverse((_, i))) = open.pop() {
            let (x, y) = ((i as i32) % self.w, (i as i32) / self.w);
            if (x, y) == g { break; }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                if !self.walkable_step(x, y, dx, dy) { continue; }
                let j = self.idx(x + dx, y + dy);
                let c = cost[i] + if dx != 0 && dy != 0 { 14 } else { 10 };
                if c < cost[j] { cost[j] = c; prev[j] = i; open.push(Reverse((c + h(x + dx, y + dy), j))); }
            }
        }
        let gi = self.idx(g.0, g.1);
        if cost[gi] == u32::MAX { return None; }
        let mut cells = vec![]; let mut i = gi;
        while i != usize::MAX { cells.push(((i as i32) % self.w, (i as i32) / self.w)); i = prev[i]; }
        cells.reverse();
        let mut out = vec![from]; let mut anchor = 0;
        while anchor < cells.len() - 1 {
            let mut far = anchor + 1;
            for k in (anchor + 1..cells.len()).rev() { if self.line_clear(cells[anchor], cells[k]) { far = k; break; } }
            out.push(if far == cells.len() - 1 { to } else { self.center(cells[far].0, cells[far].1) });
            anchor = far;
        }
        Some(out)
    }
}

/// Push away from neighbours closer than `radius`; add this to the path-following velocity for crowds.
pub fn separation(positions: &[Vec2], i: usize, radius: f32) -> Vec2 {
    let mut push = Vec2::ZERO;
    for (j, p) in positions.iter().enumerate() {
        if j == i { continue; }
        let d = positions[i] - *p; let len = d.length();
        if len < radius { push += if len > 1e-4 { d / len } else { Vec2::new(1.0, 0.0) * (1.0 + (i as f32 - j as f32).signum() * 0.0) } * (radius - len) / radius; }
    }
    push
}

#[cfg(test)]
mod tests {
    use super::*;
    fn walled() -> NavGrid {
        let mut g = NavGrid::new(20, 20, 1.0, Vec2::ZERO);
        for y in 0..16 { g.set_blocked(10, y, true); } // wall with a gap at y 16..20
        g
    }
    #[test]
    fn path_goes_around_the_wall_through_the_gap() {
        let g = walled();
        let p = g.path(Vec2::new(2.5, 2.5), Vec2::new(17.5, 2.5)).unwrap();
        assert!(p.iter().any(|q| q.y >= 15.5), "must pass through the gap: {p:?}");
        for w in p.windows(2) { let (a, b) = (g.cell_of(w[0]), g.cell_of(w[1])); assert!(g.line_clear(a, b), "segment crosses wall: {w:?}"); }
        assert_eq!(*p.first().unwrap(), Vec2::new(2.5, 2.5)); assert_eq!(*p.last().unwrap(), Vec2::new(17.5, 2.5));
    }
    #[test]
    fn smoothing_collapses_open_ground_to_two_points() {
        let g = NavGrid::new(20, 20, 1.0, Vec2::ZERO);
        assert_eq!(g.path(Vec2::new(1.5, 1.5), Vec2::new(18.5, 12.5)).unwrap().len(), 2);
    }
    #[test]
    fn sealed_goal_is_unreachable_and_blocked_goal_is_rejected() {
        let mut g = walled(); for y in 16..20 { g.set_blocked(10, y, true); }
        assert!(g.path(Vec2::new(2.5, 2.5), Vec2::new(17.5, 2.5)).is_none());
        assert!(g.path(Vec2::new(2.5, 2.5), Vec2::new(10.5, 3.5)).is_none());
    }
    #[test]
    fn paths_are_deterministic_and_boxes_rasterize() {
        let mut g = NavGrid::new(20, 20, 1.0, Vec2::ZERO);
        g.add_box(Vec3::new(10.0, 0.0, 10.0), Vec3::new(1.0, 1.0, 1.0), 0.0);
        assert!(g.is_blocked(10, 10) && g.is_blocked(9, 9) && !g.is_blocked(5, 5));
        let (a, b) = (g.path(Vec2::new(1.5, 10.5), Vec2::new(18.5, 10.5)), g.path(Vec2::new(1.5, 10.5), Vec2::new(18.5, 10.5)));
        assert_eq!(a, b); assert!(a.unwrap().len() >= 3);
    }
    #[test]
    fn no_diagonal_corner_cutting() {
        let mut g = NavGrid::new(5, 5, 1.0, Vec2::ZERO); g.set_blocked(2, 1, true); g.set_blocked(1, 2, true);
        assert!(!g.walkable_step(1, 1, 1, 1));
    }
    #[test]
    fn crowd_separation_pushes_apart() {
        let p = [Vec2::new(0.0, 0.0), Vec2::new(0.5, 0.0), Vec2::new(10.0, 0.0)];
        assert!(separation(&p, 0, 1.0).x < 0.0 && separation(&p, 1, 1.0).x > 0.0 && separation(&p, 2, 1.0) == Vec2::ZERO);
    }
}
