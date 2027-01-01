//! Runtime animation controller: clip sampling, 1D blend trees, state machine with crossfades, and root-motion extraction.
use glam::{Quat, Vec3};
use std::collections::BTreeMap;
use crate::motion_match::{Db, Matcher};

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
    /// Convert a mocap `Motion` into a controller clip: the root carries its translation, every other bone its rest offset.
    pub fn from_motion(s: &crate::mocap::Skel, m: &crate::mocap::Motion, name: &str, looping: bool) -> Clip {
        let tracks = (0..s.len()).map(|j| m.frames.iter().enumerate().map(|(i, f)|
            Key { time: i as f32 / m.fps, bone: Bone { t: if j == 0 { f.root } else { s.rest[j] }, r: f.rots[j] } }).collect()).collect();
        Clip { name: name.into(), duration: m.frames.len().saturating_sub(1) as f32 / m.fps, looping, tracks }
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
pub enum Motion {
    Clip(usize),
    Blend1D { param: String, points: Vec<(f32, usize)> },
    /// Motion matching: the controller's `MatchDriver` picks the best frame of its database for the desired
    /// horizontal velocity read from params `vx` / `vz` (m/s). Needs `Controller::with_matching`.
    Matched { vx: String, vz: String },
}
#[derive(Clone, Debug)]
pub enum Cond { Greater(String, f32), Less(String, f32), Trigger(String), ExitTime(f32) }
#[derive(Clone, Debug)]
pub struct Transition { pub from: usize, pub to: usize, pub conds: Vec<Cond>, pub fade: f32 }
#[derive(Clone, Debug)]
pub struct State { pub name: String, pub motion: Motion, pub speed: f32 }

struct Fade { from: usize, from_phase: f32, t: f32, dur: f32 }

/// Default time to blend away from the old pose when motion matching jumps to a different clip.
pub const MATCH_BLEND: f32 = 0.15;
/// Motion-matching state owned by a controller: the feature database, the matcher cursor, and the mapping from database clips to controller clips.
struct MatchDriver { db: Db, matcher: Matcher, fps: f32, map: Vec<usize>, acc: f32, last: Pose, xfade: Option<(Pose, f32)>, blend: f32 }

pub struct Controller { clips: Vec<Clip>, states: Vec<State>, transitions: Vec<Transition>, pub params: BTreeMap<String, f32>, cur: usize, phase: f32, fade: Option<Fade>, driver: Option<MatchDriver>, footlock: Option<crate::footlock::FootLock> }
impl Controller {
    pub fn new(clips: Vec<Clip>, states: Vec<State>, transitions: Vec<Transition>) -> Self {
        Self { clips, states, transitions, params: BTreeMap::new(), cur: 0, phase: 0.0, fade: None, driver: None, footlock: None }
    }
    /// Attach a motion-matching database. `map[i]` is the controller clip that database clip `i` was built from; `fps` is the database frame rate.
    pub fn with_matching(mut self, db: Db, fps: f32, map: Vec<usize>, start_clip: usize) -> Self {
        self.driver = Some(MatchDriver { db, matcher: Matcher::new(start_clip, 0), fps: fps.max(1.0), map, acc: 0.0, last: Vec::new(), xfade: None, blend: MATCH_BLEND });
        self
    }
    /// Plant the feet of the output pose while they are in ground contact (see `footlock`). The pose must use the humanoid joint order of `mocap::Skel`.
    pub fn with_foot_lock(mut self, skel: crate::mocap::Skel, p: &crate::mocap::Proportions) -> Self { self.footlock = Some(crate::footlock::FootLock::new(skel, p)); self }
    pub fn foot_lock_corrections(&self) -> u32 { self.footlock.as_ref().map_or(0, |f| f.corrections) }
    /// Seconds spent blending away from the old pose when matching switches clip (0 = hard cut).
    pub fn set_match_blend(&mut self, secs: f32) { if let Some(d) = self.driver.as_mut() { d.blend = secs.max(0.0); } }
    /// (database clip, frame) the matcher is currently showing.
    pub fn matched_clip(&self) -> Option<(usize, usize)> { self.driver.as_ref().map(|d| (d.matcher.clip, d.matcher.frame)) }
    fn is_matched(&self, s: usize) -> bool { matches!(self.states[s].motion, Motion::Matched { .. }) && self.driver.is_some() }
    /// Advance the matcher for state `s` by `dt`, returning the displayed pose and the root motion of the frames stepped.
    fn matched_step(&mut self, s: usize, dt: f32) -> (Pose, Vec3) {
        let (vx, vz) = match &self.states[s].motion { Motion::Matched { vx, vz } => (self.param(vx), self.param(vz)), _ => (0.0, 0.0) };
        let speed = self.states[s].speed;
        let desired = Vec3::new(if vx.is_finite() { vx } else { 0.0 }, 0.0, if vz.is_finite() { vz } else { 0.0 });
        let d = self.driver.as_mut().expect("matched state needs a driver");
        let (fps, step) = (d.fps, 1.0 / d.fps);
        d.acc += dt.max(0.0) * speed.max(0.0);
        let (mut delta, mut guard) = (Vec3::ZERO, 0);
        while d.acc >= step && guard < 8 {
            d.acc -= step; guard += 1;
            let before = d.matcher.clip;
            let (c, f) = d.matcher.step(&d.db, fps, desired);
            let clip = &self.clips[d.map[c]];
            let ph = |fr: usize| (fr as f32 / fps / clip.duration.max(1e-4)).min(1.0);
            if c != before && d.blend > 0.0 && !d.last.is_empty() { d.xfade = Some((d.last.clone(), 0.0)); }
            if f > 0 { delta += clip.root_delta(ph(f - 1), ph(f)); }
        }
        let clip = &self.clips[d.map[d.matcher.clip]];
        let mut pose = clip.sample((d.matcher.frame as f32 / fps / clip.duration.max(1e-4)).min(1.0));
        if let Some((from, t)) = d.xfade.take() {
            let t = t + dt.max(0.0); let u = (t / d.blend.max(1e-4)).min(1.0); let w = u * u * (3.0 - 2.0 * u);
            pose = blend(&from, &pose, w);
            if t < d.blend { d.xfade = Some((from, t)); }
        }
        d.last = pose.clone();
        (pose, delta)
    }
    pub fn state_name(&self) -> &str { &self.states[self.cur].name }
    pub fn set(&mut self, k: &str, v: f32) { self.params.insert(k.into(), v); }
    fn param(&self, k: &str) -> f32 { self.params.get(k).copied().unwrap_or(0.0) }
    /// (first clip, second clip, weight) for a state's motion right now.
    fn pair(&self, s: usize) -> (usize, usize, f32) {
        match &self.states[s].motion {
            Motion::Clip(c) => (*c, *c, 0.0),
            Motion::Matched { .. } => (0, 0, 0.0),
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
        if self.is_matched(s) { return (self.driver.as_ref().map(|d| d.last.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| self.clips[0].sample(0.0)), Vec3::ZERO); }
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
        let (mut pose, mut delta) = if self.is_matched(self.cur) { self.matched_step(self.cur, dt) } else { self.eval(self.cur, p0, self.phase) };
        if let Some(mut f) = self.fade.take() {
            let fp = self.advance(f.from, f.from_phase, dt);
            let (fpose, fdelta) = if self.is_matched(f.from) { self.matched_step(f.from, dt) } else { self.eval(f.from, f.from_phase, fp) };
            f.from_phase = fp; f.t += dt; let w = (f.t / f.dur).min(1.0);
            pose = blend(&fpose, &pose, w); delta = fdelta.lerp(delta, w);
            if f.t < f.dur { self.fade = Some(f); }
        }
        pose[0].t.x = 0.0; pose[0].t.z = 0.0;
        if let Some(fl) = self.footlock.as_mut() { fl.apply(&mut pose, delta, dt); }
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

    // ---- motion matching wired into the controller ----
    use crate::mocap::{gen_walk, Proportions, Skel};
    fn matched() -> Controller {
        let (p, speeds) = (Proportions::default(), [0.4f32, 0.8, 1.1]); let sk = Skel::humanoid(&p);
        let motions: Vec<_> = speeds.iter().map(|v| gen_walk(&sk, &p, 3.0, 30.0, *v, 1.0)).collect();
        let db = Db::build(&sk, &motions);
        let clips: Vec<Clip> = motions.iter().enumerate().map(|(i, m)| Clip::from_motion(&sk, m, &format!("walk{i}"), true)).collect();
        let mut idle = clips[0].clone(); idle.name = "idle".into();
        let mut all = vec![idle]; all.extend(clips);
        Controller::new(all,
            vec![State { name: "idle".into(), motion: Motion::Clip(0), speed: 1.0 }, State { name: "loco".into(), motion: Motion::Matched { vx: "vx".into(), vz: "vz".into() }, speed: 1.0 }],
            vec![Transition { from: 0, to: 1, conds: vec![Cond::Greater("vz".into(), 0.05)], fade: 0.2 }, Transition { from: 1, to: 0, conds: vec![Cond::Less("vz".into(), 0.05)], fade: 0.2 }])
            .with_matching(db, 30.0, vec![1, 2, 3], 0)
    }
    fn max_joint_step(c: &mut Controller, ticks: usize, mut demand: impl FnMut(usize) -> f32) -> f32 {
        let mut prev: Option<Pose> = None; let mut worst = 0.0f32;
        for i in 0..ticks {
            c.set("vz", demand(i)); let (p, _) = c.update(1.0 / 60.0);
            assert!(p.iter().all(|b| b.t.is_finite() && b.r.is_finite()), "finite pose at tick {i}");
            if let Some(q) = &prev { if i > 90 { for (a, b) in p.iter().zip(q) { worst = worst.max(a.r.angle_between(b.r)); } } }
            prev = Some(p);
        }
        worst
    }
    #[test]
    fn matched_state_follows_the_requested_speed_and_hands_back_to_idle() {
        let mut c = matched(); assert_eq!(c.state_name(), "idle");
        for (want, clip) in [(0.8, 1usize), (0.4, 0), (1.1, 2)] {
            c.set("vz", want); for _ in 0..150 { c.update(1.0 / 60.0); }
            assert_eq!(c.state_name(), "loco"); assert_eq!(c.matched_clip().unwrap().0, clip, "wanted {want}");
        }
        c.set("vz", 0.0); for _ in 0..60 { c.update(1.0 / 60.0); } assert_eq!(c.state_name(), "idle");
    }
    #[test]
    fn matched_root_motion_tracks_the_requested_speed() {
        let mut c = matched(); c.set("vz", 0.8); for _ in 0..90 { c.update(1.0 / 60.0); }
        let mut total = Vec3::ZERO; for _ in 0..180 { total += c.update(1.0 / 60.0).1; }
        let speed = total.z / 3.0; eprintln!("MATCH root speed {speed:.3} m/s for request 0.8"); assert!((speed - 0.8).abs() < 0.2, "moved {speed:.3} m/s for a request of 0.8");
    }
    #[test]
    fn matching_blend_keeps_clip_switches_smooth_and_a_hard_cut_would_not() {
        let demand = |i: usize| if (i / 60) % 2 == 0 { 0.4 } else { 1.1 };
        let base = max_joint_step(&mut matched(), 600, |_| 0.8);
        let mut smooth = matched(); let sm = max_joint_step(&mut smooth, 600, demand);
        let mut cut = matched(); cut.set_match_blend(0.0); let ct = max_joint_step(&mut cut, 600, demand);
        assert!(smooth.matched_clip().is_some()); eprintln!("MATCH steady {base:.3} blended-switching {sm:.3} hard-cut {ct:.3} rad/tick");
        assert!(sm <= base * 2.0 + 0.06, "blended switches stay near the natural step: steady {base:.3}, switching {sm:.3} rad/tick");
        assert!(ct > sm, "a hard cut is rougher ({ct:.3} vs {sm:.3}), so the blend is doing the work");
    }

    fn skate_of(c: &mut Controller, secs: usize, demand: impl Fn(usize) -> f32) -> (f32, f32, f32) {
        use crate::mocap::{Frame, Motion};
        let (p, sk) = (Proportions::default(), Skel::humanoid(&Proportions::default()));
        let (mut frames, mut travel) = (vec![], Vec3::ZERO);
        for i in 0..secs * 60 {
            c.set("vz", demand(i)); let (pose, d) = c.update(1.0 / 60.0); travel += d;
            if i >= 90 { frames.push(Frame { root: Vec3::new(travel.x, pose[0].t.y, travel.z), rots: pose.iter().map(|b| b.r).collect() }); }
        }
        let r = crate::motion_qa::analyze(&sk, &p, &Motion { fps: 60.0, frames }, true); (r.skate, r.penetration, r.pop)
    }
    #[test]
    fn foot_lock_cuts_foot_skating_through_speed_changes() {
        let (p, sk) = (Proportions::default(), Skel::humanoid(&Proportions::default()));
        let demand = |i: usize| if (i / 90) % 2 == 0 { 0.4 } else { 1.1 };
        let (off, _, pop_off) = skate_of(&mut matched(), 12, demand);
        let mut locked = matched().with_foot_lock(sk, &p); let (on, pen, pop_on) = skate_of(&mut locked, 12, demand);
        eprintln!("FOOTLOCK skate (fraction of hip height per second, gate 0.02): off {off:.4} -> on {on:.4}; penetration {pen:.4} m; pop {pop_off:.4} -> {pop_on:.4}; {} corrected ticks", locked.foot_lock_corrections());
        assert!(locked.foot_lock_corrections() > 100, "the lock actually engaged");
        assert!(on <= 0.02, "skating meets the 2%-of-hip-height-per-second gate: {off:.4} -> {on:.4}");
        assert!(pop_on < 0.1, "no single-frame pops (gate: < 10% of hip height): {pop_off:.4} -> {pop_on:.4}");
        assert!(pen < 0.01, "the lock never pushes a foot through the floor: {pen}");
    }
}
