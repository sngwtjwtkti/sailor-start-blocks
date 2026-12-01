//! Animation judge: measures the faults that make motion look wrong (skating, floating, penetration, pops, bad loops).
use crate::mocap::*;
use glam::Vec3;

#[derive(Clone, Debug)]
pub struct MotionReport { pub skate: f32, pub penetration: f32, pub hover: f32, pub pop: f32, pub seam: f32, pub contact_frames: usize,
    pub checks: Vec<(&'static str, bool, f32)> }
impl MotionReport { pub fn pass(&self) -> bool { self.checks.iter().all(|c| c.1) } }

pub fn contact_thr(p: &Proportions) -> f32 { 0.02 * p.hip_height() }
fn foot_h(s: &Skel, f: &Frame, foot: usize, p: &Proportions) -> (Vec3, f32) { let q = fk(s, f).pos[foot]; (q, q.y - p.foot_h) }

/// `ground_contact`: walking/running clips must keep a foot near the ground; jumps and flips opt out.
pub fn analyze(s: &Skel, p: &Proportions, m: &Motion, ground_contact: bool) -> MotionReport {
    let h = p.hip_height(); let thr = contact_thr(p);
    let fks: Vec<Fk> = m.frames.iter().map(|f| fk(s, f)).collect();
    let (mut sk_sum, mut sk_n, mut pen, mut hover, mut contacts) = (0.0f32, 0usize, 0.0f32, 0.0f32, 0usize);
    for foot in [L_FOOT, R_FOOT] {
        for i in 0..fks.len() {
            let ht = fks[i].pos[foot].y - p.foot_h; pen = pen.max(-ht);
            if ht < thr { contacts += 1; if i + 1 < fks.len() && fks[i + 1].pos[foot].y - p.foot_h < thr {
                let (a, b) = (fks[i].pos[foot], fks[i + 1].pos[foot]); sk_sum += Vec3::new(b.x - a.x, 0.0, b.z - a.z).length() * m.fps; sk_n += 1; } }
        }
    }
    for k in &fks { hover = hover.max((k.pos[L_FOOT].y.min(k.pos[R_FOOT].y) - p.foot_h).max(0.0)); }
    let skate = if sk_n > 0 { sk_sum / sk_n as f32 / h } else { 0.0 };
    // Pop: a joint that jumps away from the midpoint of its neighbours in one frame.
    let mut pop = 0.0f32;
    for i in 1..fks.len().saturating_sub(1) { for j in 0..s.len() {
        let rel = |k: usize| fks[k].pos[j] - Vec3::new(m.frames[k].root.x, 0.0, m.frames[k].root.z);
        pop = pop.max((rel(i) - (rel(i - 1) + rel(i + 1)) * 0.5).length() / h);
    } }
    // Loop seam: pose distance first→last compared with a typical frame step (root travel on X/Z removed).
    let dist = |a: usize, b: usize| (0..s.len()).map(|j| { let r = |k: usize| fks[k].pos[j] - Vec3::new(m.frames[k].root.x, 0.0, m.frames[k].root.z); (r(a) - r(b)).length() }).sum::<f32>();
    let step = if fks.len() > 1 { (1..fks.len()).map(|i| dist(i - 1, i)).sum::<f32>() / (fks.len() - 1) as f32 } else { 1.0 };
    let seam = if fks.len() > 1 { dist(fks.len() - 1, 0) / step.max(1e-6) } else { 0.0 };
    let mut checks = vec![("no foot skating (<= 2% of hip height per second)", skate <= 0.02, skate), ("no ground penetration (< 1 cm)", pen < 0.01 * h, pen),
        ("no single-frame pops (< 10% of hip height)", pop < 0.1, pop), ("loop seam is no worse than a normal step (<= 2x)", seam <= 2.0, seam)];
    if ground_contact { checks.push(("a foot is always near the ground", hover < 0.03 * h, hover)); }
    MotionReport { skate, penetration: pen, hover, pop, seam, contact_frames: contacts, checks }
}
