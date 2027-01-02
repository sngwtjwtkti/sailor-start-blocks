//! Houses from a floor plan drawn in characters. Somebody who writes a game draws the rooms; the engine builds walls with real thickness, door and window
//! openings with frames, sills and panes, skirting, panelling, floors, ceilings and beams, makes it solid, and darkens the inside.
//!
//! `#` wall, `W` window, `D` doorway, a space = outside, anything else = floor.
use crate::game::{Project, Surface};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HouseSpec {
    /// Centre of the plan on the ground (`y` lifts the floor).
    pub at: [f32; 3],
    /// Rows from back (-z) to front (+z), columns from left (-x) to right.
    pub plan: Vec<String>,
    /// Metres per character, 0.8 to 3. Doorways are one character wide.
    #[serde(default = "d_cell")] pub cell: f32,
    /// Floor to ceiling.
    #[serde(default = "d_height")] pub height: f32,
    #[serde(default = "d_wall")] pub wall: Surface,
    #[serde(default = "d_wall_colour")] pub color: [f32; 3],
    /// What the outer side of outer walls is made of.
    #[serde(default = "d_outside")] pub outside: Surface,
    #[serde(default = "d_outside_colour")] pub outside_color: [f32; 3],
    #[serde(default = "d_floor")] pub floor: Surface,
    #[serde(default = "d_floor_colour")] pub floor_color: [f32; 3],
    /// Skirting, frames, panelling and beams.
    #[serde(default = "d_trim")] pub trim: [f32; 3],
    /// Wooden panelling on the lower metre of every inner wall.
    #[serde(default)] pub panels: bool,
    /// Beams under the ceiling.
    #[serde(default)] pub beams: bool,
    /// Without a roof the sky, the sun and the rain come in.
    #[serde(default = "d_true")] pub roof: bool,
    /// Timber framing on the outside: posts, rails and braces with the wall filled in between.
    #[serde(default)] pub timber: bool,
    /// What the pitched roof is covered with (`slate`, `clay`, `shingle`, `thatch`), or `flat`.
    #[serde(default)] pub covering: crate::roof::RoofStyle,
}
fn d_cell() -> f32 { 1.25 } fn d_height() -> f32 { 3.0 } fn d_wall() -> Surface { Surface::Plaster } fn d_wall_colour() -> [f32; 3] { [0.86, 0.82, 0.74] } fn d_outside() -> Surface { Surface::Brick } fn d_outside_colour() -> [f32; 3] { [0.95, 0.9, 0.86] }
fn d_floor() -> Surface { Surface::Planks } fn d_floor_colour() -> [f32; 3] { [0.80, 0.72, 0.62] } fn d_trim() -> [f32; 3] { [0.34, 0.22, 0.14] } fn d_true() -> bool { true }

/// One box of a house: where, how big (half), what it looks like, and whether it stops you.
#[derive(Clone, Debug)]
pub struct Piece { pub at: Vec3, pub half: Vec3, pub surface: Surface, pub color: [f32; 4], pub solid: bool }
const THICK: f32 = 0.11;
const DOOR: f32 = 2.15;
const SILL: f32 = 0.85;
const LINTEL: f32 = 2.20;

impl HouseSpec {
    fn grid(&self) -> Vec<Vec<char>> { let w = self.plan.iter().map(|r| r.chars().count()).max().unwrap_or(0); self.plan.iter().map(|r| { let mut v: Vec<char> = r.chars().collect(); v.resize(w, ' '); v }).collect() }
    pub fn issues(&self) -> Vec<String> {
        let g = self.grid(); let mut v = vec![]; let (h, w) = (g.len(), g.first().map_or(0, |r| r.len()));
        if !(3..=40).contains(&h) || !(3..=40).contains(&w) { v.push("a plan is 3 to 40 rows of 3 to 40 characters".into()); return v; }
        if !(0.8..=3.0).contains(&self.cell) { v.push("cell must be 0.8 to 3 metres".into()); } if !(2.4..=8.0).contains(&self.height) { v.push("height must be 2.4 to 8 metres".into()); } if self.at.iter().any(|x| !x.is_finite()) { v.push("at must be numbers".into()); }
        let wall = |r: i32, c: i32| r >= 0 && c >= 0 && (r as usize) < h && (c as usize) < w && matches!(g[r as usize][c as usize], '#' | 'W' | 'D'); let out = |r: i32, c: i32| r < 0 || c < 0 || r as usize >= h || c as usize >= w || g[r as usize][c as usize] == ' ';
        for r in 0..h as i32 { for c in 0..w as i32 { let k = g[r as usize][c as usize];
            if matches!(k, 'W' | 'D') && !((wall(r, c - 1) && wall(r, c + 1)) || (wall(r - 1, c) && wall(r + 1, c))) { v.push(format!("row {} column {}: `{k}` needs wall on both sides of it", r + 1, c + 1)); }
            if matches!(k, 'W' | 'D') && wall(r, c - 1) as u8 + wall(r, c + 1) as u8 + wall(r - 1, c) as u8 + wall(r + 1, c) as u8 > 2 { v.push(format!("row {} column {}: `{k}` stands where another wall joins; move it one step along", r + 1, c + 1)); }
            if !matches!(k, ' ' | '#' | 'W' | 'D') && [(0, 1), (1, 0), (0, -1), (-1, 0)].iter().any(|(a, b)| out(r + a, c + b)) { v.push(format!("row {} column {}: the floor is open to the outside; close it with `#`, `W` or `D`", r + 1, c + 1)); } } }
        if !g.iter().flatten().any(|k| !matches!(k, ' ' | '#' | 'W' | 'D')) { v.push("the plan has no floor (use `.`)".into()); } v.truncate(6); v
    }
    fn centre(&self, r: f32, c: f32, g: &[Vec<char>]) -> Vec3 { Vec3::new(self.at[0] + (c - (g[0].len() as f32 - 1.0) * 0.5) * self.cell, self.at[1], self.at[2] + (r - (g.len() as f32 - 1.0) * 0.5) * self.cell) }
    /// Floor areas as few rectangles as possible: (lowest corner, highest corner) on the ground, wall centre to wall centre.
    pub fn rooms(&self) -> Vec<(Vec3, Vec3)> {
        let g = self.grid(); let (h, w) = (g.len(), g[0].len()); let mut done = vec![vec![false; w]; h]; let mut v = vec![]; let inside = |r: usize, c: usize| g[r][c] != ' ';
        for r in 0..h { for c in 0..w { if done[r][c] || !inside(r, c) { continue; }
            let mut c1 = c; while c1 + 1 < w && inside(r, c1 + 1) && !done[r][c1 + 1] { c1 += 1; } let mut r1 = r; while r1 + 1 < h && (c..=c1).all(|x| inside(r1 + 1, x) && !done[r1 + 1][x]) { r1 += 1; }
            for row in done.iter_mut().take(r1 + 1).skip(r) { for x in row.iter_mut().take(c1 + 1).skip(c) { *x = true; } }
            let grow = |far: bool, k: usize, n: usize| if far { if k + 1 == n { 0.0 } else { 0.5 } } else if k == 0 { 0.0 } else { -0.5 }; // neighbours share the edge; the outermost edge is the middle of the outer wall
            if c1 > c && r1 > r { v.push((self.centre(r as f32 + grow(false, r, h), c as f32 + grow(false, c, w), &g), self.centre(r1 as f32 + grow(true, r1, h), c1 as f32 + grow(true, c1, w), &g))); } } }
        v
    }
    pub fn pieces(&self) -> Vec<Piece> {
        let g = self.grid(); let (h, w) = (g.len(), g[0].len()); let mut v: Vec<Piece> = vec![]; let y0 = self.at[1]; let top = self.height; let c4 = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
        let wallish = |r: i32, c: i32| r >= 0 && c >= 0 && (r as usize) < h && (c as usize) < w && matches!(g[r as usize][c as usize], '#' | 'W' | 'D'); let out = |r: i32, c: i32| r < 0 || c < 0 || r as usize >= h || c as usize >= w || g[r as usize][c as usize] == ' ';
        for along_x in [true, false] { let (lines, len) = if along_x { (h, w) } else { (w, h) };
            for line in 0..lines { let at = |k: i32| if along_x { (line as i32, k) } else { (k, line as i32) }; let is = |k: i32| { let (r, c) = at(k); wallish(r, c) }; let mut k = 0i32;
                while (k as usize) < len { if !is(k) { k += 1; continue; } let a = k; while is(k) { k += 1; } let b = k - 1; if a == b { let (r, c) = at(a); if along_x && !wallish(r - 1, c) && !wallish(r + 1, c) { let p = self.centre(r as f32, c as f32, &g); v.push(Piece { at: p + Vec3::Y * top * 0.5, half: Vec3::new(0.18, top * 0.5, 0.18), surface: self.wall, color: c4(self.color), solid: true }); } continue; }
                    // Split the run into solid stretches and openings. Positions run along the wall, in cells.
                    let kind = |q: i32| { let (r, c) = at(q); let k = g[r as usize][c as usize]; let here = if along_x { wallish(r, c - 1) && wallish(r, c + 1) } else { wallish(r - 1, c) && wallish(r + 1, c) }; if here && k != '#' { k } else { '#' } };
                    let side = |q: i32, s: i32| { let (r, c) = at(q); if along_x { out(r + s, c) } else { out(r, c + s) } };
                    let end = THICK / self.cell; let mut q = a; while q <= b { let t = kind(q); let s = q; while q < b && t == '#' && kind(q + 1) == '#' { q += 1; } let (x0, x1) = (if s == a { s as f32 - end } else { s as f32 - 0.5 }, if q == b { q as f32 + end } else { q as f32 + 0.5 }); let mid = (s + q) / 2;
                        let outer = [-1, 1].map(|d| side(mid, d) && (side(s, d) || s == a) && (side(q, d) || q == b)); let (m, half) = ((x0 + x1) * 0.5, (x1 - x0) * 0.5 * self.cell); let centre = if along_x { self.centre(line as f32, m, &g) } else { self.centre(m, line as f32, &g) };
                        let bx = |half_len: f32, off: f32, lo: f32, hi: f32, across: f32, thick: f32, surface: Surface, color: [f32; 3], solid: bool| { let (d, hf) = if along_x { (Vec3::new(off, 0.0, across), Vec3::new(half_len, (hi - lo) * 0.5, thick)) } else { (Vec3::new(across, 0.0, off), Vec3::new(thick, (hi - lo) * 0.5, half_len)) }; Piece { at: centre + d + Vec3::Y * (lo + hi) * 0.5, half: hf, surface, color: c4(color), solid } };
                        let bands: &[(f32, f32)] = match t { 'D' => &[(DOOR, f32::MAX)], 'W' => &[(0.0, SILL), (LINTEL, f32::MAX)], _ => &[(0.0, f32::MAX)] };
                        for (lo, hi) in bands { let hi = hi.min(top); if hi <= *lo { continue; } v.push(bx(half, 0.0, *lo, hi, 0.0, THICK, self.wall, self.color, true)); for (d, o) in [-1.0f32, 1.0].iter().zip(outer) { if o { let more = if s == a && q == b { 0.05 } else { 0.0 }; v.push(bx(half + more, 0.0, lo - if *lo == 0.0 { 0.3 } else { 0.0 }, hi + if hi >= top { if self.roof && self.covering != crate::roof::RoofStyle::Flat { 0.14 } else { 0.35 } } else { 0.0 }, d * (THICK + 0.045), 0.045, self.outside, self.outside_color, false)); } } }
                        // Joinery: inner sides only where there is a room.
                        let both = THICK + 0.014; if t != 'D' { v.push(bx(half - 0.002, 0.0, 0.0, 0.13, 0.0, both + 0.004, Surface::Wood, self.trim, false)); if self.panels { v.push(bx(half - 0.004, 0.0, 0.13, if t == 'W' { SILL } else { 1.02 }, 0.0, both, Surface::Planks, self.trim, false)); if t != 'W' { v.push(bx(half - 0.003, 0.0, 1.02, 1.08, 0.0, both + 0.018, Surface::Wood, self.trim, false)); } } }
                        v.push(bx(half - 0.002, 0.0, top - 0.09, top, 0.0, both + 0.03, Surface::Wood, if self.panels { self.trim } else { [0.9, 0.88, 0.84] }, false));
                        if t != '#' { let (lo, hi) = if t == 'D' { (0.0, DOOR) } else { (SILL, LINTEL) }; let f = THICK + 0.035; for s in [-1.0, 1.0] { v.push(bx(0.045, s * (half - 0.03), lo, hi, 0.0, f, Surface::Wood, self.trim, false)); } v.push(bx(half + 0.05, 0.0, hi - 0.03, hi + 0.07, 0.0, f + 0.005, Surface::Wood, self.trim, false));
                            if t == 'W' { v.push(bx(half + 0.06, 0.0, lo - 0.02, lo + 0.03, 0.0, f + 0.05, Surface::Wood, self.trim, false)); v.push(bx(0.02, 0.0, lo, hi, 0.0, 0.025, Surface::Wood, self.trim, false)); for y in [0.36, 0.70] { let y = lo + (hi - lo) * y; v.push(bx(half - 0.04, 0.0, y - 0.018, y + 0.018, 0.0, 0.022, Surface::Wood, self.trim, false)); } v.push(Piece { color: [0.55, 0.62, 0.66, 0.22], solid: true, ..bx(half - 0.04, 0.0, lo, hi, 0.0, 0.008, Surface::Glossy, [1.0; 3], true) }); } }
                        q += 1; } } } }
        for (a, b) in self.rooms() { let (c, hf) = ((a + b) * 0.5, (b - a) * 0.5); v.push(Piece { at: Vec3::new(c.x, y0 - 0.02, c.z), half: Vec3::new(hf.x, 0.05, hf.z), surface: self.floor, color: c4(self.floor_color), solid: true });
            if self.roof { v.push(Piece { at: Vec3::new(c.x, y0 + top + 0.10, c.z), half: Vec3::new(hf.x + 0.02, 0.10, hf.z + 0.02), surface: if self.beams { Surface::Planks } else { Surface::Plaster }, color: if self.beams { c4(self.trim) } else { [0.88, 0.86, 0.82, 1.0] }, solid: true });
                if self.beams { let n = ((b.x - a.x) / 2.2).floor().max(1.0) as i32; for i in 1..=n { let x = a.x + (b.x - a.x) * i as f32 / (n + 1) as f32; v.push(Piece { at: Vec3::new(x, y0 + top - 0.10, c.z), half: Vec3::new(0.09, 0.11, hf.z), surface: Surface::Wood, color: c4(self.trim), solid: false }); } } } }
        v
    }
}
/// Every box of every house in this game, standing on the land.
pub fn pieces(p: &Project) -> Vec<Piece> { p.world.houses.iter().flat_map(|h| { let lift = if p.world.open { crate::terrain::height(h.at[0], h.at[2]) } else { 0.0 }; h.pieces().into_iter().map(move |mut x| { x.at.y += lift; x }) }).collect() }
/// Roofed space, as boxes: no rain, no wet, and only what daylight the windows let in.
pub fn indoors(p: &Project) -> Vec<(Vec3, Vec3)> { let mut v: Vec<(Vec3, Vec3)> = p.world.houses.iter().filter(|h| h.roof).flat_map(|h| { let lift = if p.world.open { crate::terrain::height(h.at[0], h.at[2]) } else { 0.0 }; h.rooms().into_iter().map(move |(a, b)| (a + Vec3::Y * (lift - 0.15), b + Vec3::Y * (lift + h.height + 0.12))) }).collect(); v.sort_by(|a, b| { let s = |x: &(Vec3, Vec3)| (x.1 - x.0).x * (x.1 - x.0).z; s(b).total_cmp(&s(a)) }); v.truncate(MAX_INDOORS); v }
pub const MAX_INDOORS: usize = 6;

#[cfg(test)]
mod tests {
    use super::*;
    fn house() -> HouseSpec { serde_json::from_value(serde_json::json!({ "at": [0, 0, 0], "cell": 1.0, "plan": ["##W####", "#..#..#", "W..D..W", "#..#..#", "#D#####"] })).unwrap() }
    fn blocked(v: &[Piece], p: Vec3) -> bool { v.iter().filter(|x| x.solid).any(|x| (p - x.at).abs().cmple(x.half).all()) }
    #[test] fn walls_stop_you_and_doorways_let_you_through() { let h = house(); assert!(h.issues().is_empty(), "{:?}", h.issues()); let v = h.pieces(); for z in [-1.0, 1.0] { assert!(blocked(&v, Vec3::new(0.0, 1.0, z)), "the wall between the rooms at z {z}"); } assert!(!blocked(&v, Vec3::new(0.0, 1.0, 0.0)), "the doorway between the rooms"); assert!(!blocked(&v, Vec3::new(-2.0, 1.0, 2.0)), "the front door"); assert!(blocked(&v, Vec3::new(-2.0, 2.5, 2.0)), "above the front door"); assert!(blocked(&v, Vec3::new(-3.0, 0.4, 0.0)) && blocked(&v, Vec3::new(-3.0, 1.5, 0.0)), "a window stops you, sill and pane"); assert!(!blocked(&v, Vec3::new(-1.5, 1.0, 0.0))); }
    #[test] fn the_shell_is_closed() { let v = house().pieces(); for k in 0..=120 { let t = k as f32 / 20.0 - 3.0; for y in [0.5, 2.5] { assert!(blocked(&v, Vec3::new(t, y, -2.0)), "gap in the back wall at {t}, {y}"); } assert!(blocked(&v, Vec3::new(t.clamp(-2.9, 2.9), 3.1, 0.5)), "gap in the ceiling at {t}"); } for k in 0..=80 { let t = k as f32 / 20.0 - 2.0; for x in [-3.0, 3.0] { assert!(blocked(&v, Vec3::new(x, 0.5, t)) && blocked(&v, Vec3::new(x, 2.6, t)), "gap in a side wall at {x}, {t}"); } } }
    #[test] fn bad_plans_are_explained() { let bad = |p: &[&str]| HouseSpec { plan: p.iter().map(|s| s.to_string()).collect(), ..house() }.issues(); assert!(bad(&["###", "#..", "###"])[0].contains("open to the outside")); assert!(bad(&["W##", "#.#", "###"])[0].contains("needs wall on both sides")); assert!(bad(&["#####", "#.#.#", "##D##"]).iter().any(|m| m.contains("another wall joins"))); assert!(bad(&["###", "###", "###"])[0].contains("no floor")); assert!(bad(&["#"])[0].contains("3 to 40")); }
    #[test] fn rooms_cover_the_whole_plan_once() { let r = house().rooms(); assert_eq!(r.len(), 1); assert_eq!((r[0].0.x, r[0].1.z), (-3.0, 2.0)); let l = HouseSpec { plan: ["####  ", "#..#  ", "#..###", "#....#", "######"].iter().map(|s| s.to_string()).collect(), ..house() }; assert!(l.issues().is_empty(), "{:?}", l.issues()); assert_eq!(l.rooms().len(), 2); }
}
