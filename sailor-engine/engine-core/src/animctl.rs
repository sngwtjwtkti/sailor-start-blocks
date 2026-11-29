//! Runtime animation controller: clip sampling, 1D blend trees, state machine with crossfades, and root-motion extraction.
use glam::{Quat, Vec3};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bone { pub t: Vec3, pub r: Quat }
pub type Pose = Vec<Bone>;
pub fn blend(a: &Pose, b: &Pose, w: f32) -> Pose { a.iter().zip(b).map(|(x, y)| Bone { t: x.t.lerp(y.t, w), r: x.r.slerp(y.r, w) }).collect() }

#[derive(Clone, Copy, Debug)]
pub struct Key { pub time: f32, pub bone: Bone }
/// One track per bone, keys sorted by time. Bone 0 is the root.
#[derive(Clone, Debug)]
pub struct Clip { pub name: String, pub duration: f32, pub looping: bool, pub tracks: Vec<Vec<Key>> }
impl Clip {
    fn track(k: &[Key], t: f32) -> Bone {
        if k.len() == 1 || t <= k[0].time { return k[0].bone; }
        let last = k[k.len() - 1]; if t >= last.time { return last.bone; }
        let i = k.windows(2).position(|w| t >= w[0].time && t < w[1].time).unwrap_or(0);
        let u = (t - k[i].time) / (k[i + 1].time - k[i].time);
        Bone { t: k[i].bone.t.lerp(k[i + 1].bone.t, u), r: k[i].bone.r.slerp(k[i + 1].bone.r, u) }
    }
    pub fn sample(&self, phase: f32) -> Pose { let t = phase.clamp(0.0, 1.0) * self.duration; self.tracks.iter().map(|k| Self::track(k, t)).collect() }
    fn root(&self, phase: f32) -> Vec3 { self.sample(phase)[0].t }
    /// Horizontal root travel between two phases, handling loop wrap.
    pub fn root_delta(&self, p0: f32, p1: f32) -> Vec3 {
        let d = if p1 >= p0 { self.root(p1) - self.root(p0) } else { (self.root(1.0) - self.root(p0)) + (self.root(p1) - self.root(0.0)) };
        Vec3::new(d.x, 0.0, d.z)
    }
}

#[derive(Clone, Debug)]
pub enum Motion { Clip(usize), Blend1D { param: String, points: Vec<(f32, usize)> } }
#[derive(Clone, Debug)]
pub enum Cond { Greater(String, f32), Less(String, f32), Trigger(String), ExitTime(f32) }
#[derive(Clone, Debug)]
pub struct Transition { pub from: usize, pub to: usize, pub conds: Vec<Cond>, pub fade: f32 }
#[derive(Clone, Debug)]
pub struct State { pub name: String, pub motion: Motion, pub speed: f32 }

struct Fade { from: usize, from_phase: f32, t: f32, dur: f32 }

pub struct Controller { clips: Vec<Clip>, states: Vec<State>, transitions: Vec<Transition>, pub params: BTreeMap<String, f32>, cur: usize, phase: f32, fade: Option<Fade> }
impl Controller {
    pub fn new(clips: Vec<Clip>, states: Vec<State>, transitions: Vec<Transition>) -> Self {
        Self { clips, states, transitions, params: BTreeMap::new(), cur: 0, phase: 0.0, fade: None }
    }
    pub fn state_name(&self) -> &str { &self.states[self.cur].name }
    pub fn set(&mut self, k: &str, v: f32) { self.params.insert(k.into(), v); }
    fn param(&self, k: &str) -> f32 { self.params.get(k).copied().unwrap_or(0.0) }
    /// (first clip, second clip, weight) for a state's motion right now.
    fn pair(&self, s: usize) -> (usize, usize, f32) {
        match &self.states[s].motion {
            Motion::Clip(c) => (*c, *c, 0.0),
            Motion::Blend1D { param, points } => {
                let v = self.param(param);
                if v <= points[0].0 { return (points[0].1, points[0].1, 0.0); }
                let l = points.len() - 1; if v >= points[l].0 { return (points[l].1, points[l].1, 0.0); }
                let i = points.windows(2).position(|w| v >= w[0].0 && v < w[1].0).unwrap_or(0);
                (points[i].1, points[i + 1].1, (v - points[i].0) / (points[i + 1].0 - points[i].0))
            }
        }
    }
    fn length(&self, s: usize) -> f32 { let (a, b, w) = self.pair(s); self.clips[a].duration * (1.0 - w) + self.clips[b].duration * w }
    fn looping(&self, s: usize) -> bool { self.clips[self.pair(s).0].looping }
    fn eval(&self, s: usize, p0: f32, p1: f32) -> (Pose, Vec3) {
        let (a, b, w) = self.pair(s);
        let (pa, pb) = (self.clips[a].sample(p1), self.clips[b].sample(p1));
        let (da, db) = (self.clips[a].root_delta(p0, p1), self.clips[b].root_delta(p0, p1));
        (blend(&pa, &pb, w), da.lerp(db, w))
    }
    fn advance(&self, s: usize, phase: f32, dt: f32) -> f32 {
        let p = phase + dt * self.states[s].speed / self.length(s).max(1e-4);
        if self.looping(s) { p.rem_euclid(1.0) } else { p.min(1.0) }
    }
    fn holds(&self, c: &Cond) -> bool {
        match c { Cond::Greater(k, v) => self.param(k) > *v, Cond::Less(k, v) => self.param(k) < *v, Cond::Trigger(k) => self.param(k) > 0.5, Cond::ExitTime(t) => self.phase >= *t }
    }
    /// Advance by dt. Returns the pose (root translation stripped on x and z) and the root motion to apply to the character this tick.
    pub fn update(&mut self, dt: f32) -> (Pose, Vec3) {
        if self.fade.is_none() {
            if let Some(t) = self.transitions.iter().find(|t| t.from == self.cur && t.conds.iter().all(|c| self.holds(c))).cloned() {
                for c in &t.conds { if let Cond::Trigger(k) = c { self.params.insert(k.clone(), 0.0); } }
                self.fade = Some(Fade { from: self.cur, from_phase: self.phase, t: 0.0, dur: t.fade.max(1e-4) });
                self.cur = t.to; self.phase = 0.0;
            }
        }
        let p0 = self.phase; self.phase = self.advance(self.cur, p0, dt);
        let (mut pose, mut delta) = self.eval(self.cur, p0, self.phase);
        if let Some(mut f) = self.fade.take() {
            let fp = self.advance(f.from, f.from_phase, dt);
            let (fpose, fdelta) = self.eval(f.from, f.from_phase, fp);
            f.from_phase = fp; f.t += dt; let w = (f.t / f.dur).min(1.0);
            pose = blend(&fpose, &pose, w); delta = fdelta.lerp(delta, w);
            if f.t < f.dur { self.fade = Some(f); }
        }
        pose[0].t.x = 0.0; pose[0].t.z = 0.0;
        (pose, delta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(time: f32, t: Vec3, r: Quat) -> Key { Key { time, bone: Bone { t, r } } }
    fn clip(name: &str, dur: f32, looping: bool, root1: Vec3, spine: Quat) -> Clip {
        Clip { name: name.into(), duration: dur, looping, tracks: vec![
            vec![key(0.0, Vec3::new(0.0, 1.0, 0.0), Quat::IDENTITY), key(dur, Vec3::new(0.0, 1.0, 0.0) + root1, Quat::IDENTITY)],
            vec![key(0.0, Vec3::Y, spine)] ] }
    }
    fn locomotion() -> Controller {
        let clips = vec![clip("idle", 1.0, true, Vec3::ZERO, Quat::IDENTITY), clip("run", 1.0, true, Vec3::new(0.0, 0.0, -2.0), Quat::from_rotation_y(1.5708))];
        Controller::new(clips,
            vec![State { name: "idle".into(), motion: Motion::Clip(0), speed: 1.0 }, State { name: "run".into(), motion: Motion::Clip(1), speed: 1.0 }],
            vec![Transition { from: 0, to: 1, conds: vec![Cond::Greater("speed".into(), 0.1)], fade: 0.2 }, Transition { from: 1, to: 0, conds: vec![Cond::Less("speed".into(), 0.1)], fade: 0.2 }])
    }
    #[test]
    fn clip_sampling_interpolates() {
        let c = clip("a", 2.0, false, Vec3::new(0.0, 0.0, -4.0), Quat::IDENTITY);
        assert!((c.sample(0.5)[0].t.z + 2.0).abs() < 1e-5 && (c.sample(1.0)[0].t.z + 4.0).abs() < 1e-5);
    }
    #[test]
    fn looping_root_motion_accumulates_across_wraps_and_pose_is_stripped() {
        let mut c = Controller::new(vec![clip("run", 1.0, true, Vec3::new(0.0, 0.0, -2.0), Quat::IDENTITY)], vec![State { name: "run".into(), motion: Motion::Clip(0), speed: 1.0 }], vec![]);
        let mut total = Vec3::ZERO; let mut last = vec![];
        for _ in 0..90 { let (p, d) = c.update(1.0 / 60.0); total += d; last = p; }
        assert!((total.z + 3.0).abs() < 1e-3, "{total:?}");
        assert_eq!((last[0].t.x, last[0].t.z), (0.0, 0.0)); assert!(last[0].t.y > 0.9, "height kept");
    }
    #[test]
    fn crossfade_blends_over_the_fade_time_then_settles() {
        let mut c = locomotion();
        for _ in 0..30 { c.update(1.0 / 60.0); } assert_eq!(c.state_name(), "idle");
        c.set("speed", 1.0);
        let mut mid = 0.0; for i in 0..6 { let (p, _) = c.update(1.0 / 60.0); if i == 5 { mid = p[1].r.angle_between(Quat::IDENTITY); } }
        assert!((mid - 0.785).abs() < 0.03, "halfway through the fade the spine is half turned: {mid}");
        for _ in 0..30 { c.update(1.0 / 60.0); }
        let (p, _) = c.update(1.0 / 60.0); assert!((p[1].r.angle_between(Quat::IDENTITY) - 1.5708).abs() < 0.01); assert_eq!(c.state_name(), "run");
    }
    #[test]
    fn trigger_fires_once_and_exit_time_returns_to_idle() {
        let clips = vec![clip("idle", 1.0, true, Vec3::ZERO, Quat::IDENTITY), clip("attack", 0.5, false, Vec3::ZERO, Quat::IDENTITY)];
        let mut c = Controller::new(clips, vec![State { name: "idle".into(), motion: Motion::Clip(0), speed: 1.0 }, State { name: "attack".into(), motion: Motion::Clip(1), speed: 1.0 }],
            vec![Transition { from: 0, to: 1, conds: vec![Cond::Trigger("attack".into())], fade: 0.05 }, Transition { from: 1, to: 0, conds: vec![Cond::ExitTime(1.0)], fade: 0.1 }]);
        c.update(1.0 / 60.0); assert_eq!(c.state_name(), "idle");
        c.set("attack", 1.0); c.update(1.0 / 60.0); assert_eq!(c.state_name(), "attack"); assert_eq!(c.params["attack"], 0.0);
        for _ in 0..120 { c.update(1.0 / 60.0); } assert_eq!(c.state_name(), "idle", "finished attack returns, trigger not re-fired");
    }
    #[test]
    fn blend_tree_interpolates_root_speed_by_parameter() {
        let clips = vec![clip("walk", 1.0, true, Vec3::new(0.0, 0.0, -1.0), Quat::IDENTITY), clip("run", 1.0, true, Vec3::new(0.0, 0.0, -3.0), Quat::IDENTITY)];
        let mut c = Controller::new(clips, vec![State { name: "loco".into(), motion: Motion::Blend1D { param: "speed".into(), points: vec![(0.0, 0), (1.0, 1)] }, speed: 1.0 }], vec![]);
        c.set("speed", 0.5); let mut total = Vec3::ZERO; for _ in 0..60 { total += c.update(1.0 / 60.0).1; }
        assert!((total.z + 2.0).abs() < 0.02, "{total:?}");
    }
}
