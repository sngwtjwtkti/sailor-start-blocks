//! FACS action units as anatomical blendshapes. Each unit is a falloff region anchored to face landmarks with a
//! displacement field; units bake to per-vertex deltas on any face mesh and mix linearly with a jaw/lip corrective.
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Au { InnerBrowRaise = 1, OuterBrowRaise = 2, BrowLower = 4, UpperLidRaise = 5, CheekRaise = 6, NoseWrinkle = 9,
    LipCornerPull = 12, LipCornerDepress = 15, LipsPart = 25, JawDrop = 26, EyesClosed = 43 }
pub const ALL: [Au; 11] = [Au::InnerBrowRaise, Au::OuterBrowRaise, Au::BrowLower, Au::UpperLidRaise, Au::CheekRaise, Au::NoseWrinkle,
    Au::LipCornerPull, Au::LipCornerDepress, Au::LipsPart, Au::JawDrop, Au::EyesClosed];

#[derive(Clone, Copy, Debug)]
pub struct Landmarks { pub eyes: [Vec3; 2], pub eye_radius: f32, pub nose_tip: Vec3, pub mouth: Vec3, pub mouth_half_width: f32, pub chin: Vec3 }

/// Side: -1 character's left (-X), +1 right, 0 both.
#[derive(Clone, Copy, Debug, PartialEq)] pub struct Unit { pub au: Au, pub side: i8 }

fn fall(q: Vec3, c: Vec3, r: Vec3) -> f32 { let d = (q - c) / r; (-d.length_squared() * 2.0).exp() }
fn side_mask(q: Vec3, side: i8) -> f32 { if side == 0 { 1.0 } else { (0.5 + 0.5 * (q.x * side as f32 / 0.004).tanh()).clamp(0.0, 1.0) } }

/// Displacement of one unit at full weight for a vertex at `q`.
pub fn delta(l: &Landmarks, u: Unit, q: Vec3) -> Vec3 {
    let er = l.eye_radius; let mut d = Vec3::ZERO;
    for (i, e) in l.eyes.iter().enumerate() {
        let s = if e.x < 0.0 { -1.0 } else { 1.0 }; let _ = i;
        let brow = *e + Vec3::new(0.0, er * 1.6, er * 0.2);
        d += match u.au {
            Au::InnerBrowRaise => Vec3::Y * 0.004 * fall(q, brow - Vec3::X * s * er * 0.6, Vec3::new(er * 1.0, er * 0.9, er * 1.5)),
            Au::OuterBrowRaise => Vec3::Y * 0.004 * fall(q, brow + Vec3::X * s * er * 0.8, Vec3::new(er * 1.0, er * 0.9, er * 1.5)),
            Au::BrowLower => (Vec3::new(-s * 0.0015, -0.003, 0.0006)) * fall(q, brow - Vec3::X * s * er * 0.3, Vec3::new(er * 1.4, er * 0.8, er * 1.5)),
            Au::UpperLidRaise => Vec3::Y * 0.0015 * fall(q, *e + Vec3::new(0.0, er * 0.7, er * 0.6), Vec3::new(er * 1.1, er * 0.35, er * 0.8)),
            Au::EyesClosed => { let top = *e + Vec3::new(0.0, er * 0.55, er * 0.7);
                Vec3::new(0.0, -er * 0.9, er * 0.12) * fall(q, top, Vec3::new(er * 1.15, er * 0.4, er * 0.9)) }
            Au::CheekRaise => Vec3::new(0.0, 0.003, 0.0012) * fall(q, *e + Vec3::new(s * er * 0.3, -er * 2.0, 0.0), Vec3::new(er * 1.8, er * 1.3, er * 2.0)),
            _ => Vec3::ZERO,
        } * side_mask(q, u.side) * if u.side != 0 && (s as i8) != u.side { 0.0 } else { 1.0 };
    }
    let m = l.mouth; let w = l.mouth_half_width;
    for s in [-1.0f32, 1.0] {
        let corner = m + Vec3::X * s * w; let r = Vec3::new(w * 0.9, w * 0.8, w * 1.2);
        let k = side_mask(q, u.side) * if u.side != 0 && s as i8 != u.side { 0.0 } else { 1.0 };
        d += k * match u.au {
            Au::LipCornerPull => Vec3::new(s * 0.0035, 0.0040, -0.0010) * fall(q, corner, r),
            Au::LipCornerDepress => Vec3::new(s * 0.0005, -0.0035, 0.0) * fall(q, corner, r),
            _ => Vec3::ZERO,
        };
    }
    let lips = Vec3::new(w * 1.4, w * 0.5, w * 1.2);
    d += side_mask(q, u.side) * match u.au {
        Au::LipsPart => Vec3::Y * 0.0022 * (q.y - m.y).signum() * fall(q, m, lips),
        Au::NoseWrinkle => Vec3::new(0.0, 0.0025, -0.0008) * fall(q, l.nose_tip + Vec3::new(0.0, w * 0.9, -w * 0.3), Vec3::new(w * 1.2, w * 0.9, w)),
        // Jaw drop rotates everything below the mouth line about the jaw hinge, faded smoothly into the cheeks.
        Au::JawDrop => { let hinge = Vec3::new(0.0, m.y + w * 0.6, m.z - w * 6.0); let below = (0.5 + 0.5 * ((m.y - q.y) / (w * 0.25)).tanh()).clamp(0.0, 1.0);
            let a = 0.22 * below * (-((q.x / (w * 4.5)).powi(2))).exp(); let r = q - hinge;
            Vec3::new(0.0, r.y * a.cos() - r.z * a.sin() - r.y, r.y * a.sin() + r.z * a.cos() - r.z) }
        _ => Vec3::ZERO,
    };
    d
}

pub struct Blendshapes { pub units: Vec<(Unit, Vec<Vec3>)> }
impl Blendshapes {
    pub fn bake(l: &Landmarks, base: &[Vec3]) -> Self {
        let mut units = Vec::new();
        for au in ALL { for side in [-1i8, 1] { let u = Unit { au, side }; units.push((u, base.iter().map(|q| delta(l, u, *q)).collect())); } }
        Self { units }
    }
    /// Linear mix plus corrective: with the jaw open, lip corner pulls widen less (prevents tearing the corners).
    pub fn apply(&self, base: &[Vec3], weights: &[(Unit, f32)]) -> Vec<Vec3> {
        let jaw = weights.iter().filter(|(u, _)| u.au == Au::JawDrop).map(|(_, w)| *w).fold(0.0, f32::max);
        let mut out = base.to_vec();
        for (u, w) in weights { let w = w.clamp(0.0, 1.0) * if u.au == Au::LipCornerPull { 1.0 - 0.4 * jaw } else { 1.0 };
            let side = if u.side == 0 { vec![-1i8, 1] } else { vec![u.side] };
            for s in side { if let Some((_, d)) = self.units.iter().find(|(x, _)| x.au == u.au && x.side == s) {
                for (o, dv) in out.iter_mut().zip(d) { *o += *dv * w; } } } }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lm() -> Landmarks { Landmarks { eyes: [Vec3::new(-0.04, 0.11, 0.07), Vec3::new(0.04, 0.11, 0.07)], eye_radius: 0.024,
        nose_tip: Vec3::new(0.0, 0.08, 0.10), mouth: Vec3::new(0.0, 0.05, 0.085), mouth_half_width: 0.016, chin: Vec3::new(0.0, 0.01, 0.07) } }
    fn grid() -> Vec<Vec3> { let mut v = vec![]; for y in 0..60 { for x in -30..30 { v.push(Vec3::new(x as f32 * 0.003, y as f32 * 0.003, 0.085)); } } v }
    #[test] fn smile_lifts_both_corners_up_and_out() {
        let l = lm(); let b = Blendshapes::bake(&l, &grid()); let base = grid();
        let o = b.apply(&base, &[(Unit { au: Au::LipCornerPull, side: 0 }, 1.0)]);
        for s in [-1.0f32, 1.0] { let i = base.iter().position(|q| (*q - (l.mouth + Vec3::X * s * 0.015)).length() < 0.002).unwrap();
            assert!(o[i].y - base[i].y > 0.002 && (o[i].x - base[i].x) * s > 0.001); }
    }
    #[test] fn one_sided_unit_leaves_the_other_side_still() {
        let l = lm(); let base = grid(); let b = Blendshapes::bake(&l, &base);
        let o = b.apply(&base, &[(Unit { au: Au::EyesClosed, side: -1 }, 1.0)]);
        let moved = |x: f32| base.iter().zip(&o).filter(|(q, _)| q.x * x > 0.02).map(|(q, p)| (*p - *q).length()).fold(0.0, f32::max);
        assert!(moved(-1.0) > 0.005 && moved(1.0) < 1e-4);
    }
    #[test] fn jaw_drop_moves_chin_not_forehead_and_zero_is_identity() {
        let l = lm(); let base = vec![l.chin, Vec3::new(0.0, 0.17, 0.08)]; let b = Blendshapes::bake(&l, &base);
        let o = b.apply(&base, &[(Unit { au: Au::JawDrop, side: 0 }, 1.0)]);
        assert!(base[0].y - o[0].y > 0.005); assert!((o[1] - base[1]).length() < 1e-5);
        assert_eq!(b.apply(&base, &[]), base);
    }
}
