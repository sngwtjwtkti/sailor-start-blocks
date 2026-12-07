//! Motion data core: a plain FK skeleton, motion clips, forward kinematics, leg IK, and a procedural walk generator.
//! Conventions: Y up, character faces +Z, left is +X. Every motion tool (QA, fixers, retargeting) works on these types.
use crate::rigging::{two_bone_ik_limited, KNEE_BEND};
use glam::{Quat, Vec3};

pub const HIPS: usize = 0; pub const SPINE: usize = 1; pub const HEAD: usize = 2;
pub const L_THIGH: usize = 3; pub const L_KNEE: usize = 4; pub const L_FOOT: usize = 5;
pub const R_THIGH: usize = 6; pub const R_KNEE: usize = 7; pub const R_FOOT: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Proportions { pub thigh: f32, pub shin: f32, pub foot_h: f32, pub torso: f32, pub head: f32, pub hip_w: f32, pub shoulder_w: f32, pub upper_arm: f32, pub fore_arm: f32 }
impl Default for Proportions {
    fn default() -> Self { Self { thigh: 0.45, shin: 0.45, foot_h: 0.05, torso: 0.55, head: 0.25, hip_w: 0.1, shoulder_w: 0.2, upper_arm: 0.3, fore_arm: 0.3 } }
}
impl Proportions {
    pub fn scaled(&self, s: f32) -> Self { Self { thigh: self.thigh * s, shin: self.shin * s, foot_h: self.foot_h * s, torso: self.torso * s, head: self.head * s, hip_w: self.hip_w * s, shoulder_w: self.shoulder_w * s, upper_arm: self.upper_arm * s, fore_arm: self.fore_arm * s } }
    pub fn leg(&self) -> f32 { self.thigh + self.shin }
    pub fn hip_height(&self) -> f32 { self.leg() + self.foot_h }
}

#[derive(Clone, Debug)]
pub struct Skel { pub names: Vec<&'static str>, pub parent: Vec<Option<usize>>, pub rest: Vec<Vec3> }
impl Skel {
    pub fn index(&self, n: &str) -> Option<usize> { self.names.iter().position(|x| *x == n) }
    pub fn humanoid(p: &Proportions) -> Self {
        let j = [("hips", None, Vec3::new(0.0, p.hip_height(), 0.0)), ("spine", Some(0), Vec3::new(0.0, p.torso, 0.0)), ("head", Some(1), Vec3::new(0.0, p.head, 0.0)),
            ("l_thigh", Some(0), Vec3::new(p.hip_w, 0.0, 0.0)), ("l_knee", Some(3), Vec3::new(0.0, -p.thigh, 0.0)), ("l_foot", Some(4), Vec3::new(0.0, -p.shin, 0.0)),
            ("r_thigh", Some(0), Vec3::new(-p.hip_w, 0.0, 0.0)), ("r_knee", Some(6), Vec3::new(0.0, -p.thigh, 0.0)), ("r_foot", Some(7), Vec3::new(0.0, -p.shin, 0.0)),
            ("l_shoulder", Some(1), Vec3::new(p.shoulder_w, 0.0, 0.0)), ("l_elbow", Some(9), Vec3::new(p.upper_arm, 0.0, 0.0)), ("l_hand", Some(10), Vec3::new(p.fore_arm, 0.0, 0.0)),
            ("r_shoulder", Some(1), Vec3::new(-p.shoulder_w, 0.0, 0.0)), ("r_elbow", Some(12), Vec3::new(-p.upper_arm, 0.0, 0.0)), ("r_hand", Some(13), Vec3::new(-p.fore_arm, 0.0, 0.0))];
        Self { names: j.iter().map(|x| x.0).collect(), parent: j.iter().map(|x| x.1).collect(), rest: j.iter().map(|x| x.2).collect() }
    }
    pub fn len(&self) -> usize { self.names.len() }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame { pub root: Vec3, pub rots: Vec<Quat> }
#[derive(Clone, Debug)]
pub struct Motion { pub fps: f32, pub frames: Vec<Frame> }

pub struct Fk { pub pos: Vec<Vec3>, pub rot: Vec<Quat> }
pub fn fk(s: &Skel, f: &Frame) -> Fk {
    let n = s.len(); let (mut pos, mut rot) = (vec![Vec3::ZERO; n], vec![Quat::IDENTITY; n]);
    for i in 0..n {
        match s.parent[i] {
            None => { pos[i] = f.root; rot[i] = f.rots[i]; }
            Some(p) => { rot[i] = (rot[p] * f.rots[i]).normalize(); pos[i] = pos[p] + rot[p] * s.rest[i]; }
        }
    }
    Fk { pos, rot }
}
pub fn rest_frame(s: &Skel) -> Frame { Frame { root: s.rest[0], rots: vec![Quat::IDENTITY; s.len()] } }

/// Move the foot of a leg chain (thigh, knee, foot are consecutive joints) to `target`, keeping segment lengths and the bend side.
pub fn solve_leg(s: &Skel, f: &mut Frame, thigh: usize, target: Vec3, pole: Option<Vec3>) {
    let (knee, foot) = (thigh + 1, thigh + 2); let k = fk(s, f);
    let (root, mid, end) = (k.pos[thigh], k.pos[knee], k.pos[foot]);
    let (nm, ne) = two_bone_ik_limited(root, mid, end, target, pole.unwrap_or(mid), KNEE_BEND);
    let (od, nd) = ((mid - root).normalize_or_zero(), (nm - root).normalize_or_zero());
    if od == Vec3::ZERO || nd == Vec3::ZERO { return; }
    let dq = Quat::from_rotation_arc(od, nd); let wr_t = (dq * k.rot[thigh]).normalize();
    let parent_rot = k.rot[s.parent[thigh].unwrap()];
    f.rots[thigh] = (parent_rot.inverse() * wr_t).normalize();
    let pre = dq * (end - mid).normalize_or_zero(); let nd2 = (ne - nm).normalize_or_zero();
    if pre == Vec3::ZERO || nd2 == Vec3::ZERO { return; }
    let wr_k = (Quat::from_rotation_arc(pre, nd2) * dq * k.rot[knee]).normalize();
    f.rots[knee] = (wr_t.inverse() * wr_k).normalize();
    f.rots[foot] = (wr_k.inverse() * k.rot[foot]).normalize();
}

/// Procedural walk: hips travel at `speed` m/s along +Z; the planted foot slides back relative to the hips at `k * speed`
/// (k = 1 plants perfectly, k < 1 makes the feet skate). One leg cycle takes 1 s.
pub fn gen_walk(s: &Skel, p: &Proportions, secs: f32, fps: f32, speed: f32, k: f32) -> Motion {
    let n = (secs * fps).round() as usize + 1; let mut frames = Vec::with_capacity(n);
    let l = 0.6 * k * speed; let h = p.hip_height() - 0.09;
    for i in 0..n {
        let t = i as f32 / fps;
        let hips = Vec3::new(0.0, h + 0.01 * (std::f32::consts::TAU * 2.0 * t).cos(), speed * t);
        let mut f = Frame { root: hips, rots: vec![Quat::IDENTITY; s.len()] };
        for (thigh, side, off) in [(L_THIGH, 1.0f32, 0.0f32), (R_THIGH, -1.0, 0.5)] {
            let ph = (t + off).rem_euclid(1.0);
            let (rel, lift) = if ph < 0.6 { (l / 2.0 - l * ph / 0.6, 0.0) } else {
                let u = (ph - 0.6) / 0.4; (-l / 2.0 + l * (1.0 - (std::f32::consts::PI * u).cos()) / 2.0, 0.1 * (std::f32::consts::PI * u).sin()) };
            let target = Vec3::new(side * p.hip_w, p.foot_h + lift, hips.z + rel);
            let thigh_pos = hips + Vec3::new(side * p.hip_w, 0.0, 0.0);
            solve_leg(s, &mut f, thigh, target, Some(thigh_pos + Vec3::Z));
        }
        frames.push(f);
    }
    Motion { fps, frames }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rest_pose_stands_on_the_ground() {
        let p = Proportions::default(); let s = Skel::humanoid(&p); let k = fk(&s, &rest_frame(&s));
        assert!((k.pos[L_FOOT].y - p.foot_h).abs() < 1e-5 && (k.pos[HEAD].y - (p.hip_height() + p.torso + p.head)).abs() < 1e-5);
    }
    #[test]
    fn leg_ik_reaches_its_target_and_keeps_bone_lengths() {
        let p = Proportions::default(); let s = Skel::humanoid(&p); let mut f = rest_frame(&s);
        f.root.y -= 0.1; let target = Vec3::new(0.1, 0.2, 0.3); solve_leg(&s, &mut f, L_THIGH, target, Some(Vec3::new(0.1, 0.5, 5.0)));
        let k = fk(&s, &f);
        assert!((k.pos[L_FOOT] - target).length() < 1e-3, "{:?}", k.pos[L_FOOT]);
        assert!(((k.pos[L_KNEE] - k.pos[L_THIGH]).length() - p.thigh).abs() < 1e-4 && ((k.pos[L_FOOT] - k.pos[L_KNEE]).length() - p.shin).abs() < 1e-4);
        assert!(k.pos[L_KNEE].z > k.pos[L_THIGH].z, "knee bends toward the pole");
    }
    #[test]
    fn generated_walk_plants_feet_and_travels() {
        let p = Proportions::default(); let s = Skel::humanoid(&p); let m = gen_walk(&s, &p, 2.0, 30.0, 1.0, 1.0);
        assert_eq!(m.frames.len(), 61);
        let (a, b) = (fk(&s, &m.frames[0]).pos[L_FOOT], fk(&s, &m.frames[3]).pos[L_FOOT]);
        assert!((a.z - b.z).abs() < 1e-3, "stance foot stays put in the world: {a:?} {b:?}");
        assert!((m.frames[60].root.z - 2.0).abs() < 1e-3);
    }
}
