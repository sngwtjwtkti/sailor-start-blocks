//! Sprint 004 §10–12 — space switching, constraints-by-space and pinning.
//!
//! The rule that matters: switching a control's space must never move it in world space
//! ("the world-transform preservation rule"). Everything here is rigid-transform algebra, so it is
//! independent of any DCC and exactly testable.
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

/// Rigid transform (rotation then translation).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tf { pub r: Quat, pub t: Vec3 }

impl Tf {
    pub const IDENTITY: Tf = Tf { r: Quat::IDENTITY, t: Vec3::ZERO };
    pub fn new(r: Quat, t: Vec3) -> Tf { Tf { r: r.normalize(), t } }
    pub fn mul(self, o: Tf) -> Tf { Tf { r: (self.r * o.r).normalize(), t: self.t + self.r * o.t } }
    pub fn inverse(self) -> Tf { let ri = self.r.inverse(); Tf { r: ri, t: -(ri * self.t) } }
    pub fn apply(self, p: Vec3) -> Vec3 { self.r * p + self.t }
    pub fn lerp(self, o: Tf, w: f32) -> Tf { Tf { r: self.r.slerp(o.r, w).normalize(), t: self.t.lerp(o.t, w) } }
    /// (position error, rotation error in radians)
    pub fn error(self, o: Tf) -> (f32, f32) {
        let d = self.r.normalize().dot(o.r.normalize()).abs().min(1.0);
        ((self.t - o.t).length(), 2.0 * d.acos())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SpaceKind { World, Root, Parent, Head, Object(String), Prop(String) }

/// A coordinate frame a control can live in. `driven_by` names the control whose output moves
/// this space (None for fixed frames such as World), which is what makes cycles detectable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Space { pub name: String, pub kind: SpaceKind, pub driven_by: Option<usize> }

/// One control with translate and rotate following independent spaces ("split spaces"), the
/// way production rigs let a hand follow the chest in position but the world in rotation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpaceControl {
    pub name: String,
    pub local: Tf,
    pub translate_space: usize,
    pub rotate_space: usize,
    pub allowed: Vec<usize>,
}

impl SpaceControl {
    pub fn new(name: &str, allowed: Vec<usize>, start: usize) -> Self {
        Self { name: name.into(), local: Tf::IDENTITY, translate_space: start, rotate_space: start, allowed }
    }
    /// World transform given each space's current world transform.
    pub fn world(&self, spaces: &[Tf]) -> Tf {
        Tf { r: (spaces[self.rotate_space].r * self.local.r).normalize(), t: spaces[self.translate_space].apply(self.local.t) }
    }
    /// Re-express the control in new spaces without moving it in the world.
    pub fn switch(&mut self, translate: usize, rotate: usize, spaces: &[Tf]) -> Result<(), String> {
        for s in [translate, rotate] {
            if !self.allowed.contains(&s) { return Err(format!("{}: space {s} is not allowed", self.name)); }
        }
        let w = self.world(spaces);
        self.local = Tf { r: (spaces[rotate].r.inverse() * w.r).normalize(), t: spaces[translate].inverse().apply(w.t) };
        self.translate_space = translate; self.rotate_space = rotate;
        Ok(())
    }
    pub fn switch_all(&mut self, space: usize, spaces: &[Tf]) -> Result<(), String> { self.switch(space, space, spaces) }
    /// Set the control from a desired world transform in its current spaces.
    pub fn set_world(&mut self, w: Tf, spaces: &[Tf]) {
        self.local = Tf { r: (spaces[self.rotate_space].r.inverse() * w.r).normalize(), t: spaces[self.translate_space].inverse().apply(w.t) };
    }
}

/// Pin: hold a world transform while the space it normally follows moves (foot / hand / prop pinning).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pin { pub control: usize, pub held: Tf, pub weight: f32 }

impl Pin {
    pub fn hold(control: usize, current_world: Tf) -> Pin { Pin { control, held: current_world, weight: 1.0 } }
    /// World transform the pinned control should have this frame, blended by weight toward `followed`.
    pub fn resolve(&self, followed: Tf) -> Tf { followed.lerp(self.held, self.weight.clamp(0.0, 1.0)) }
}

/// Blend a switch over `frames` so the transition itself cannot pop: returns the weight for frame i.
pub fn switch_blend_weight(i: usize, frames: usize) -> f32 {
    if frames <= 1 { return 1.0 }
    let t = (i as f32 / (frames - 1) as f32).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A space whose driver (transitively) depends on the control that wants to use it would be a
/// dependency cycle. Control c depends on control d when one of c's allowed spaces is driven by d.
/// Returns the offending (control, space) pairs.
pub fn find_cycles(spaces: &[Space], controls: &[SpaceControl]) -> Vec<(usize, usize)> {
    let deps: Vec<Vec<usize>> = controls.iter()
        .map(|c| c.allowed.iter().filter_map(|&s| spaces.get(s).and_then(|sp| sp.driven_by)).collect())
        .collect();
    let reaches = |from: usize, target: usize| -> bool {
        let mut seen = vec![false; controls.len()];
        let mut stack = vec![from];
        while let Some(n) = stack.pop() {
            if n == target { return true }
            if n >= seen.len() || std::mem::replace(&mut seen[n], true) { continue }
            stack.extend(deps[n].iter().copied());
        }
        false
    };
    let mut bad = Vec::new();
    for (ci, c) in controls.iter().enumerate() {
        for &s in &c.allowed {
            if let Some(d) = spaces.get(s).and_then(|sp| sp.driven_by) {
                if reaches(d, ci) { bad.push((ci, s)); }
            }
        }
    }
    bad.sort(); bad.dedup(); bad
}

/// Exhaustive "no pop" validation: every control, every ordered pair of allowed spaces, under the
/// given space motion. Returns the worst world error found as (position, radians).
pub fn validate_no_pop(controls: &[SpaceControl], spaces: &[Tf]) -> (f32, f32) {
    let (mut wp, mut wr) = (0.0f32, 0.0f32);
    for c in controls {
        let before = c.world(spaces);
        for &t in &c.allowed { for &r in &c.allowed {
            let mut k = c.clone();
            if k.switch(t, r, spaces).is_err() { continue }
            let (p, a) = before.error(k.world(spaces)); wp = wp.max(p); wr = wr.max(a);
            // round trip back must restore the exact local transform
            let mut back = k.clone();
            let _ = back.switch(c.translate_space, c.rotate_space, spaces);
            let (p2, a2) = c.local.error(back.local); wp = wp.max(p2); wr = wr.max(a2);
        } }
    }
    (wp, wr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_3;

    fn frames(t: f32) -> Vec<Tf> {
        vec![
            Tf::IDENTITY,
            Tf::new(Quat::from_rotation_y(FRAC_PI_3 * t), Vec3::new(t, 0.5 * t, -t)),
            Tf::new(Quat::from_euler(glam::EulerRot::XYZ, 0.3 * t, -0.8 * t, 0.2), Vec3::new(-2.0 * t, 1.0, 0.7)),
        ]
    }

    #[test]
    fn switching_never_moves_the_control_in_world() {
        let mut c = SpaceControl::new("hand", vec![0, 1, 2], 1);
        c.local = Tf::new(Quat::from_rotation_x(0.4), Vec3::new(0.2, 1.0, -0.3));
        let sp = frames(1.0);
        let (p, a) = validate_no_pop(&[c.clone()], &sp);
        assert!(p < 1e-4 && a < 1e-3, "pop {p} {a}");
        let before = c.world(&sp);
        c.switch_all(2, &sp).unwrap();
        let (p, a) = before.error(c.world(&sp));
        assert!(p < 1e-4 && a < 1e-3);
    }

    #[test]
    fn split_spaces_follow_independently() {
        let mut c = SpaceControl::new("hand", vec![0, 1, 2], 0);
        c.local = Tf::new(Quat::IDENTITY, Vec3::new(1.0, 0.0, 0.0));
        c.switch(1, 0, &frames(0.0)).unwrap(); // translate follows space 1, rotation stays in world
        let moved = frames(1.0);
        let w = c.world(&moved);
        assert!(w.r.angle_between(Quat::IDENTITY) < 1e-5, "rotation stays world-fixed");
        assert!((w.t - moved[1].apply(c.local.t)).length() < 1e-5, "position follows the chest");
    }

    #[test]
    fn disallowed_space_is_rejected() {
        let mut c = SpaceControl::new("foot", vec![0], 0);
        assert!(c.switch_all(1, &frames(0.0)).is_err());
    }

    #[test]
    fn pin_holds_world_while_parent_moves() {
        let mut c = SpaceControl::new("foot", vec![0, 1], 1);
        c.local = Tf::new(Quat::IDENTITY, Vec3::new(0.0, -1.0, 0.0));
        let pin = Pin::hold(0, c.world(&frames(0.0)));
        for i in 0..10 {
            let sp = frames(i as f32 * 0.3);
            let followed = c.world(&sp);
            let w = pin.resolve(followed);
            let (p, a) = w.error(pin.held);
            assert!(p < 1e-6 && a < 1e-5, "pinned foot slipped at frame {i}");
        }
        let half = Pin { weight: 0.5, ..pin.clone() }.resolve(c.world(&frames(1.0)));
        assert!(half.t.distance(pin.held.t) > 1e-3, "partial weight blends toward the followed motion");
    }

    #[test]
    fn blend_weight_is_monotonic_and_bounded() {
        let w: Vec<f32> = (0..8).map(|i| switch_blend_weight(i, 8)).collect();
        assert_eq!(w[0], 0.0); assert_eq!(w[7], 1.0);
        assert!(w.windows(2).all(|p| p[1] >= p[0]));
    }

    #[test]
    fn dependency_cycles_are_detected() {
        let spaces = vec![
            Space { name: "world".into(), kind: SpaceKind::World, driven_by: None },
            Space { name: "hand_space".into(), kind: SpaceKind::Prop("sword".into()), driven_by: Some(0) },
        ];
        let controls = vec![SpaceControl::new("hand", vec![0, 1], 0)];
        // control 0 uses a space driven by control 0: a cycle
        assert_eq!(find_cycles(&spaces, &controls), vec![(0, 1)]);
        let ok = vec![spaces[0].clone(), Space { driven_by: None, ..spaces[1].clone() }];
        assert!(find_cycles(&ok, &controls).is_empty());
    }
}
