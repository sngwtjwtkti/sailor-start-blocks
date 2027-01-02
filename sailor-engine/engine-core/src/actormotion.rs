//! Real human movement for actors. Plays the motion-capture clips baked by `tools/actors/bake_motion.py` on the actor's own bones:
//! idle, walk, jog and run blended in step by speed, stride warping so feet match the ground at any speed, world-space foot planting on uneven ground,
//! a captured jump driven by the real vertical speed, one-shot actions (strike), leaning into turns and relaxed fingers.
//! Purely visual: it reads where an entity is and never writes to the simulation, so replays and hashes do not change.
use crate::actor::Actor;
use glam::{Mat4, Quat, Vec3};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, serde::Deserialize)]
struct ClipHead { name: String, kind: String, speed: f32, secs: f32, #[serde(rename = "loop")] looping: bool, frames: usize, #[serde(default)] hit: Option<f32> }
#[derive(Clone, Debug, serde::Deserialize)]
struct Head { bones: Vec<String>, clips: Vec<ClipHead> }
#[derive(Clone, Debug)]
pub struct Clip { pub name: String, gait: bool, pub speed: f32, pub secs: f32, /// Seconds into the clip when the blow lands.
    pub hit: Option<f32>, looping: bool, rot: Vec<Quat>, pelvis: Vec<Vec3>, contact: Vec<[bool; 2]>, bones: usize }
#[derive(Clone, Debug)]
pub struct MotionSet { pub bones: Vec<String>, pub clips: Vec<Clip>, gaits: Vec<usize>, idle: usize, jump: Option<(usize, usize, usize)> }

fn smooth(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// Frame-rate independent easing factor.
fn ease(rate: f32, dt: f32) -> f32 { 1.0 - (-rate * dt).exp() }
fn wrap(a: f32) -> f32 { (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI }

fn lower(name: &str) -> bool { name.starts_with("thigh") || name.starts_with("calf") || name.starts_with("foot") || name.starts_with("ball") || name == "pelvis" }

/// Something a person holds: `turn` and `at` place the prop's own space (handle up +Y) in the hand.
#[derive(Clone, Debug)]
pub struct Gear { pub prop: String, pub hand: usize, pub scale: f32, /// Height of the grip above the bottom of the prop, unscaled.
    pub grip: f32, /// Turn about the handle, so the edge (or the face of a shield) points the right way.
    pub spin: f32, /// A shield lies along the forearm instead of standing in the fist.
    pub shield: bool, /// Hangs from the hand by its top: a lantern.
    pub hang: bool }
impl Gear {
    fn place(&self, a: &Actor, rot: &[Quat], at: &[Vec3]) -> Option<Mat4> {
        if self.hang { let (hand, mid, _, _) = a.grip(self.hand)?; let chest = rot[a.bone("spine_03")?] * Vec3::NEG_Z; return Some(Mat4::from_rotation_translation(Quat::from_rotation_y((-chest.x).atan2(-chest.z)), at[hand] + rot[hand] * (mid - a.head(hand))) * Mat4::from_scale(Vec3::splat(self.scale)) * Mat4::from_translation(Vec3::new(0.0, -self.grip, 0.0))); }
        if self.shield { // strapped to the forearm, free to turn about the strap: it faces away from the arm and its point hangs down
            let (hand, mid, _, along) = a.grip(self.hand)?; let fore = a.bone(if self.hand == 0 { "lowerarm_l" } else { "lowerarm_r" })?; let palm = (mid - (a.head(hand) + along * 0.09)).normalize_or(Vec3::X); let chest = rot[a.bone("spine_03")?] * Vec3::NEG_Z;
            let arm = (at[hand] - at[fore]).normalize_or(Vec3::NEG_Y); let out = -(rot[fore] * palm) + chest * 2.2; let out = (out - arm * out.dot(arm)).normalize_or(chest); let down = (Vec3::Y * 1.6 + arm * 0.25).normalize(); let up = (down - out * down.dot(out)).normalize_or(Vec3::Y);
            let q = Quat::from_mat3(&glam::Mat3::from_cols(up.cross(out), up, out)) * Quat::from_rotation_y(self.spin);
            return Some(Mat4::from_rotation_translation(q, at[fore].lerp(at[hand], 0.66) + out * 0.085) * Mat4::from_scale(Vec3::splat(self.scale)) * Mat4::from_translation(Vec3::new(0.0, -self.grip, 0.0))); }
        let (hand, mid, out, along) = a.grip(self.hand)?;
        let (bone, up, face) = (hand, (out + along * 0.42).normalize(), along);
        let side = face.cross(up).normalize_or(Vec3::X); let face = up.cross(side); let basis = glam::Mat3::from_cols(side, up, -face.normalize()); let basis = if basis.determinant() < 0.0 { glam::Mat3::from_cols(-side, up, -face.normalize()) } else { basis };
        let q = Quat::from_mat3(&basis) * Quat::from_rotation_y(self.spin);
        Some(Mat4::from_rotation_translation(rot[bone] * q, at[bone] + rot[bone] * (mid - a.head(bone))) * Mat4::from_scale(Vec3::splat(self.scale)) * Mat4::from_translation(Vec3::new(0.0, -self.grip, 0.0)))
    }
}

/// One body pose: global rotations of the captured bones and the pelvis offset from rest.
#[derive(Clone, Debug)]
struct Body { rot: Vec<Quat>, pelvis: Vec3 }
impl Body {
    fn mix(&mut self, o: &Body, w: f32) { if w <= 0.0 { return; } for (a, b) in self.rot.iter_mut().zip(&o.rot) { *a = a.slerp(*b, w); } self.pelvis = self.pelvis.lerp(o.pelvis, w); }
}
impl Clip {
    fn sample(&self, t: f32) -> (Body, [bool; 2]) {
        let n = self.contact.len(); let x = if self.looping { t.rem_euclid(1.0) * n as f32 } else { t.clamp(0.0, 1.0) * (n - 1) as f32 };
        let i = (x.floor() as usize).min(n - 1); let j = if self.looping { (i + 1) % n } else { (i + 1).min(n - 1) }; let f = x - i as f32; let b = self.bones;
        (Body { rot: (0..b).map(|k| self.rot[i * b + k].slerp(self.rot[j * b + k], f)).collect(), pelvis: self.pelvis[i].lerp(self.pelvis[j], f) }, self.contact[if f < 0.5 { i } else { j }])
    }
}
impl MotionSet {
    /// The middle of the idle clip: people standing around shift their weight a little around this pose (the actor in the capture swayed far more than a game wants).
    fn calm(&self) -> (Body, [bool; 2]) { let c = &self.clips[self.idle]; let (mut a, k) = c.sample(0.0); for i in 1..8 { let (b, _) = c.sample(i as f32 / 8.0); a.mix(&b, 1.0 / (i as f32 + 1.0)); } (a, k) }
    pub fn parse(d: &[u8]) -> Result<Self, String> {
        let u = |o: usize| d.get(o..o + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()) as usize).ok_or("motion file is cut short".to_string());
        if d.get(..4) != Some(b"SMOT") || u(4)? != 1 { return Err("not a version 1 .motion file".into()); }
        let hl = u(8)?; let h: Head = serde_json::from_slice(d.get(12..12usize.saturating_add(hl)).ok_or("motion header is cut short")?).map_err(|e| format!("motion header: {e}"))?;
        let nb = h.bones.len(); if nb == 0 || nb > 200 || h.clips.iter().any(|c| c.frames < 2 || c.frames > 20_000 || !(c.secs > 0.0)) { return Err("motion size is out of range".into()); }
        let st = nb * 8 + 16; let mut o = 12 + hl; if d.len() != o + h.clips.iter().map(|c| c.frames * st).sum::<usize>() { return Err("motion file does not match its header".into()); }
        let mut clips = vec![];
        for c in h.clips {
            let mut k = Clip { name: c.name, gait: c.kind == "gait", speed: c.speed, secs: c.secs, hit: c.hit, looping: c.looping, rot: vec![], pelvis: vec![], contact: vec![], bones: nb };
            for _ in 0..c.frames { let s = |p: usize| i16::from_le_bytes([d[p], d[p + 1]]) as f32; let f = |p: usize| f32::from_le_bytes(d[p..p + 4].try_into().unwrap());
                for b in 0..nb { let p = o + b * 8; let q = Quat::from_xyzw(s(p), s(p + 2), s(p + 4), s(p + 6)); if q.length_squared() < 1.0 { return Err("motion has an empty rotation".into()); } k.rot.push(q.normalize()); }
                let p = o + nb * 8; let v = Vec3::new(f(p), f(p + 4), f(p + 8)); if !v.is_finite() { return Err("motion has a broken position".into()); } k.pelvis.push(v); k.contact.push([d[p + 12] != 0, d[p + 13] != 0]); o += st; }
            clips.push(k);
        }
        let find = |n: &str| clips.iter().position(|c| c.name == n); let idle = find("idle").ok_or("motion set has no `idle`")?;
        let mut gaits: Vec<usize> = (0..clips.len()).filter(|&i| clips[i].gait && clips[i].speed > 0.1).collect(); gaits.sort_by(|a, b| clips[*a].speed.total_cmp(&clips[*b].speed)); if gaits.is_empty() { return Err("motion set has no gaits".into()); }
        // The captured jump: the frames between the last take-off contact and the first landing contact are the flight.
        let jump = find("jump").and_then(|j| { let c = &clips[j].contact; let up = c.iter().position(|x| !x[0] && !x[1])?; let down = (up..c.len()).find(|&i| c[i][0] || c[i][1])?; (down > up + 3).then_some((j, up, down)) });
        Ok(Self { bones: h.bones, clips, gaits, idle, jump })
    }
}

static STORE: Mutex<Vec<(String, Arc<MotionSet>)>> = Mutex::new(vec![]);
pub fn provide(name: &str, bytes: &[u8]) -> Result<Arc<MotionSet>, String> { let m = Arc::new(MotionSet::parse(bytes)?); let mut s = STORE.lock().unwrap(); s.retain(|x| x.0 != name); s.push((name.into(), m.clone())); Ok(m) }
pub fn load(name: &str) -> Result<Arc<MotionSet>, String> {
    if let Some(m) = STORE.lock().unwrap().iter().find(|x| x.0 == name) { return Ok(m.1.clone()); }
    provide(name, &crate::actor::file(name, "motion")?)
}

/// A living instance of an actor: one per entity that is drawn as a person.
#[derive(Clone, Debug)]
pub struct Live {
    pub actor: Arc<Actor>, set: Arc<MotionSet>,
    /// Height of the entity's centre above its feet.
    pub foot: f32,
    last: Option<Vec3>, vel: Vec3, speed: f32, pub yaw: f32, yaw_rate: f32, accel: f32, phase: f32, idle: f32, air: f32, air_v0: f32, land: f32, action: Option<(usize, f32)>, old: Option<(usize, f32)>, lift: [f32; 2],
    plant: [Option<Vec3>; 2], plant_w: [f32; 2], settle: f32,
    /// Skin palette and model matrix for this frame.
    pub palette: Vec<Mat4>, pub model: Mat4,
    /// Ankle positions in the world (for footsteps and tests).
    pub ankles: [Vec3; 2],
    /// Bone rotations and positions of the last step, in the body's own space.
    rot: Vec<Quat>, at: Vec<Vec3>, held: bool,
    pub features: crate::face::Face, /// Point in the world this person is interested in, and whether they turn to face it.
    pub look: Option<Vec3>, pub attend: bool,
    /// Fighting: the heading the chest and weapon point at while the legs go where they must; on guard; armed stance (both ease in by themselves).
    pub aim: Option<f32>, pub guard: bool, pub armed: bool, stance: [f32; 2], twist: f32, back: bool,
    /// A blow rocks the spine like a spring: bend (axis times angle, in the body's space) and how fast it changes.
    bend: Vec3, bend_v: Vec3,
    /// Things in the hands: (prop, hand 0 left / 1 right).
    pub gear: Vec<Gear>,
    /// Free ends of the pendulums (Actor::swings) in the world, and how fast they move.
    swings: Vec<(Vec3, Vec3, Vec3)>,
}
impl Live {
    pub fn new(actor: Arc<Actor>, foot: f32, seed: u32) -> Result<Self, String> {
        let set = load(actor.motion_name())?; if set.bones.iter().any(|b| actor.bone(b).is_none()) { return Err("the motion set does not fit this actor's skeleton".into()); }
        let n = actor.bones(); let r = (seed.wrapping_mul(2654435761) >> 8) as f32 / (1u32 << 24) as f32; // people do not breathe in unison
        Ok(Self { actor, set, foot, last: None, vel: Vec3::ZERO, speed: 0.0, yaw: 0.0, yaw_rate: 0.0, accel: 0.0, phase: r, idle: r, air: 0.0, air_v0: 0.0, land: 9.0, action: None, old: None, aim: None, guard: false, armed: false, stance: [0.0; 2], twist: 0.0, back: false, bend: Vec3::ZERO, bend_v: Vec3::ZERO, gear: vec![], swings: vec![], lift: [0.0; 2], plant: [None; 2], plant_w: [0.0; 2], settle: 0.0, palette: vec![Mat4::IDENTITY; n], model: Mat4::IDENTITY, ankles: [Vec3::ZERO; 2], rot: vec![Quat::IDENTITY; n], at: vec![Vec3::ZERO; n], held: false, features: crate::face::Face::new(seed.wrapping_add(11)), look: None, attend: false })
    }
    /// Long hair, beards and skirts lag behind the body, swing past it and settle, each on one damped pendulum. Hair never swings into the neck.
    fn hang(&mut self, a: &Actor, rot: &mut [Quat], at: &mut [Vec3], yaw: Quat, feet: Vec3, dt: f32) {
        if self.swings.len() != a.swings.len() { self.swings = vec![(Vec3::NAN, Vec3::ZERO, Vec3::ZERO); a.swings.len()]; }
        for (k, (b, rest)) in a.swings.iter().enumerate() { let Some(p) = a.parent_of(*b) else { continue }; let name = a.bone_name(*b); let (hair, hem) = (name.starts_with("swing_hair"), name.starts_with("swing_hem")); let long = rest.length();
            let pivot = at[p] + rot[p] * (a.head(*b) - a.head(p)); let hung = rot[p] * *rest; let hung = (hung * 0.75 + rest.length() * Vec3::NEG_Y * 0.25).normalize_or(Vec3::NEG_Y) * long; let (pw, want) = (feet + yaw * pivot, feet + yaw * (pivot + hung));
            let (mut tip, mut v, mut was) = self.swings[k]; if !tip.is_finite() || tip.distance(want) > 1.2 { (tip, v, was) = (want, Vec3::ZERO, want); } let carried = (want - was) / dt.max(1e-4) * 0.72; // the rest is the air it moves through
            let w2 = (if hem { 95.0 } else { 60.0 }) * (0.25 / long).clamp(0.5, 2.0); let damp = 2.0 * if hem { 0.45 } else { 0.30 } * w2.sqrt(); let n = (dt * 120.0).ceil().clamp(1.0, 8.0); let h = dt / n;
            for _ in 0..n as usize { v += ((want - tip) * w2 - (v - carried) * damp) * h; v = v.clamp_length_max(9.0); tip += v * h; tip = pw + (tip - pw).normalize_or(Vec3::NEG_Y) * long; }
            let mut d = yaw.inverse() * (tip - pw); let out = Vec3::new(rest.x, 0.0, rest.z).normalize_or(Vec3::Z); // away from the body
            if hair || hem { let low = hung.dot(out) - if hem { 0.03 } else { 0.005 }; let o = d.dot(out); if o < low { d += out * (low - o); } }
            let (u, r) = (d.normalize_or(Vec3::NEG_Y), hung.normalize_or(Vec3::NEG_Y)); let turn = Quat::from_rotation_arc(r, u); let (ax, ang) = turn.to_axis_angle(); let turn = Quat::from_axis_angle(ax, ang.min(0.85));
            self.swings[k] = (tip, v, want); rot[*b] = (turn * Quat::from_rotation_arc((rot[p] * *rest).normalize_or(Vec3::NEG_Y), r) * rot[p]).normalize(); at[*b] = pivot; }
    }
    /// Plays a one-shot clip (`strike`, `wait`...) over the current movement. Unknown names are ignored.
    pub fn play(&mut self, name: &str) { if let Some(i) = self.set.clips.iter().position(|c| c.name == name && !c.gait) { self.old = self.action; self.action = Some((i, 0.0)); } }
    /// Seconds a clip takes and when its blow lands.
    pub fn timing(&self, name: &str) -> Option<(f32, f32)> { let c = self.set.clips.iter().find(|c| c.name == name)?; Some((c.secs, c.hit.unwrap_or(c.secs * 0.5))) }
    /// Struck from `from` (a direction in the world, pointing away from the attacker) with `power` 0 to 1.5.
    pub fn flinch(&mut self, away: Vec3, power: f32) { let d = Quat::from_rotation_y(-self.yaw) * Vec3::new(away.x, 0.0, away.z).normalize_or_zero(); self.bend_v += Vec3::Y.cross(d) * 9.5 * power + Vec3::Y * d.x * 5.0 * power; }
    /// Where each held thing is in the world.
    pub fn gear_places(&self) -> Vec<(String, Mat4)> {
        let (rot, at) = self.bones_in_world(); self.gear.iter().filter_map(|g| Some((g.prop.clone(), g.place(&self.actor, &rot, &at)?))).collect()
    }
    /// The skeleton as it stands in the world: rotations and positions of every bone.
    pub fn bones_in_world(&self) -> (Vec<Quat>, Vec<Vec3>) { if self.held { (self.rot.clone(), self.at.clone()) } else { self.world_pose() } }
    pub fn forward(&self) -> Vec3 { Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos()) }
    pub fn world_pose(&self) -> (Vec<Quat>, Vec<Vec3>) { let (_, q, _) = self.model.to_scale_rotation_translation(); (self.rot.iter().map(|r| (q * *r).normalize()).collect(), self.at.iter().map(|p| self.model.transform_point3(*p)).collect()) }
    /// Draws this exact world-space skeleton (somebody else moves it: physics).
    pub fn hold(&mut self, rot: &[Quat], at: &[Vec3]) { self.palette = self.actor.skin(rot, at); self.model = Mat4::IDENTITY; self.held = true; (self.rot, self.at) = (rot.to_vec(), at.to_vec()); }
    pub fn face(&mut self, yaw: f32) { self.yaw = yaw; }

    /// Advance by one tick. `centre` is the entity position, `airborne` only matters for things that can jump, `ground(x, z)` is the terrain height there.
    pub fn step(&mut self, dt: f32, centre: Vec3, airborne: bool, ground: &dyn Fn(f32, f32) -> f32) {
        if !(dt > 0.0) || !centre.is_finite() { return; }
        let moved = centre - self.last.unwrap_or(centre); self.last = Some(centre);
        let v = if moved.length() > 2.0 { self.plant = [None; 2]; Vec3::ZERO } else { moved / dt };
        let was = self.speed; self.vel = self.vel.lerp(v, ease(18.0, dt)); let flat = Vec3::new(self.vel.x, 0.0, self.vel.z); let target = flat.length();
        self.speed += (target - self.speed) * ease(10.0, dt); self.accel += ((self.speed - was) / dt - self.accel) * ease(6.0, dt);
        if let Some(aim) = self.aim { // the legs serve the fight: sideways and backward steps with the chest on the enemy
            let mut goal = aim; if target > 0.25 { let rel = wrap((-flat.x).atan2(-flat.z) - aim); self.back = if self.back { rel.abs() > 1.4 } else { rel.abs() > 1.9 }; goal = aim + if self.back { wrap(rel + std::f32::consts::PI) } else { rel }.clamp(-1.15, 1.15); } else { self.back = false; }
            let d = wrap(goal - self.yaw); let turn = d * ease(13.0, dt); self.yaw = wrap(self.yaw + turn); self.yaw_rate += (turn / dt - self.yaw_rate) * ease(8.0, dt) ; self.twist += (wrap(aim - self.yaw).clamp(-1.25, 1.25) - self.twist) * ease(20.0, dt); }
        else if target > 0.25 { self.back = false; let want = (-flat.x).atan2(-flat.z); let d = wrap(want - self.yaw); let turn = d * ease(11.0, dt); self.yaw = wrap(self.yaw + turn); self.yaw_rate += (turn / dt - self.yaw_rate) * ease(8.0, dt); } else { self.yaw_rate *= 1.0 - ease(8.0, dt);
            if let (true, Some(p)) = (self.attend, self.look) { let to = p - centre; let d = wrap((-to.x).atan2(-to.z) - self.yaw); if d.abs() > 0.3 { self.yaw = wrap(self.yaw + d * ease(3.5, dt)); } } }
        if self.aim.is_none() { self.twist *= 1.0 - ease(8.0, dt); } for (w, on) in self.stance.iter_mut().zip([self.armed && self.aim.is_some(), self.guard]) { *w += ((on as u32 as f32) - *w) * ease(if on { 14.0 } else { 9.0 }, dt); }
        for _ in 0..4 { let h = dt * 0.25; self.bend_v += (self.bend * -170.0 - self.bend_v * 15.0) * h; self.bend += self.bend_v * h; }
        let feet = centre - Vec3::Y * self.foot;

        // --- gait: which two captured gaits surround this speed, how far one cycle should carry the body, how fast to play it
        let set = self.set.clone(); let g = &set.gaits; let c = |i: usize| &set.clips[g[i]]; let s = self.speed;
        let hi = (0..g.len()).find(|&i| c(i).speed >= s).unwrap_or(g.len() - 1); let lo = hi.saturating_sub(1); let w = if hi == lo || c(hi).speed <= c(lo).speed { 1.0 } else { ((s - c(lo).speed) / (c(hi).speed - c(lo).speed)).clamp(0.0, 1.0) };
        let natural = c(lo).speed + (c(hi).speed - c(lo).speed) * w; let secs = c(lo).secs + (c(hi).secs - c(lo).secs) * w; let ratio = (s / natural.max(0.1)).clamp(0.25, 2.6);
        let cadence = ratio.sqrt(); let stride = (ratio / cadence).clamp(0.55, 1.45); // slower or faster than any capture: change step length and step rate together, as people do
        let go = smooth(0.08, 0.55, s);
        if go > 0.0 { self.phase = (self.phase + dt * cadence / secs * if self.back { -1.0 } else { 1.0 }).rem_euclid(1.0); } else { self.phase = 0.0; }
        self.idle = (self.idle + dt / set.clips[set.idle].secs).rem_euclid(1.0);
        let (mut pose, mut contact) = set.clips[set.idle].sample(self.idle); { let (calm, _) = set.calm(); pose.mix(&calm, 0.62); } contact = [contact[0] || go < 0.5, contact[1] || go < 0.5];
        if go > 0.0 { let (mut a, ca) = c(lo).sample(self.phase); let (b, cb) = c(hi).sample(self.phase); a.mix(&b, w); pose.mix(&a, go); if go > 0.5 { contact = if w > 0.5 { cb } else { ca }; } }

        // --- a lantern is held out in front, forearm level
        if let Some(g) = self.gear.iter().find(|g| g.hang) { let (u, l) = if g.hand == 1 { ("upperarm_r", "lowerarm_r") } else { ("upperarm_l", "lowerarm_l") }; let a = self.actor.clone(); let dir = |b: &str, c: &str| (a.bone(c).map(|c| a.head(c)).unwrap_or_default() - a.bone(b).map(|b| a.head(b)).unwrap_or_default()).normalize_or(Vec3::NEG_Y); let s = if g.hand == 1 { 1.0 } else { -1.0 }; let sway = (self.phase * std::f32::consts::TAU * 2.0).sin() * 0.03 * go;
            for (b, name) in set.bones.iter().enumerate() { let want = if name == u { Vec3::new(0.22 * s, -0.90, -0.34 + sway) } else if name == l { Vec3::new(0.10 * s, 0.10 + sway, -1.0) } else if name == (if g.hand == 1 { "hand_r" } else { "hand_l" }) { Vec3::new(0.05 * s, 0.02, -1.0) } else { continue }; let rest = if name == u { dir(u, l) } else if g.hand == 1 { dir(l, "hand_r") } else { dir(l, "hand_l") }; pose.rot[b] = Quat::from_rotation_arc(rest, want.normalize()); } }
        // --- ready and guard: the whole body when standing, mostly the arms while stepping
        for (k, n) in ["ready", "guard"].iter().enumerate() { let w = self.stance[k]; if w < 0.01 { continue; } if let Some(c) = set.clips.iter().find(|c| c.name == *n) { let (f, _) = c.sample(self.idle * (set.clips[set.idle].secs / c.secs).round()); let legs = w * (1.0 - go);
            for (b, name) in set.bones.iter().enumerate() { pose.rot[b] = pose.rot[b].slerp(f.rot[b], if lower(name) { legs } else { w * (1.0 - 0.35 * go * (1.0 - k as f32)) }); } pose.pelvis = pose.pelvis.lerp(f.pelvis, legs); } }

        // --- a shield is carried across the body, its face to the enemy; the guard raises it
        if let Some(g) = self.gear.iter().find(|g| g.shield) { let w = (self.stance[0] * (1.0 - self.stance[1])).clamp(0.0, 1.0) * 0.9; if w > 0.01 { let (u, l, h) = if g.hand == 1 { ("upperarm_r", "lowerarm_r", "hand_r") } else { ("upperarm_l", "lowerarm_l", "hand_l") }; let s = if g.hand == 1 { 1.0 } else { -1.0 }; let a = self.actor.clone(); let head = |b: &str| a.bone(b).map(|b| a.head(b)).unwrap_or_default(); let breath = (self.idle * std::f32::consts::TAU).sin() * 0.02;
            for (b, name) in set.bones.iter().enumerate() { let (rest, want) = if name == u { (head(l) - head(u), Vec3::new(0.80 * s, -0.66, -0.36 + breath)) } else if name == l || name == h { (head(h) - head(l), Vec3::new(-0.72 * s, 0.05 + breath, -0.66)) } else { continue }; pose.rot[b] = pose.rot[b].slerp(Quat::from_rotation_arc(rest.normalize_or(Vec3::NEG_Y), want.normalize()), w); } } }

        // --- jump and landing
        let vy = self.vel.y; if airborne { if self.air <= 0.0 { self.air_v0 = vy.max(2.5); } self.land = 0.0; } else { self.land += dt; }
        self.air += ((airborne as u32 as f32) - self.air) * ease(if airborne { 22.0 } else { 16.0 }, dt); if !airborne && self.air < 0.01 { self.air = 0.0; }
        if let Some((j, up, down)) = set.jump { let k = &set.clips[j]; let n = (k.contact.len() - 1) as f32;
            if self.air > 0.0 { let u = ((self.air_v0 - vy) / (2.0 * self.air_v0)).clamp(0.0, 1.0); let (mut f, _) = k.sample((up as f32 + u * (down - up) as f32) / n); f.pelvis.y = f.pelvis.y.min(0.0); pose.mix(&f, self.air); }
            else if self.land < 0.45 { let (f, _) = k.sample((down as f32 + self.land * 30.0) / n); pose.mix(&f, (1.0 - self.land / 0.45) * (1.0 - 0.75 * go)); } }
        // --- one-shot action: whole body when standing, upper body only while moving
        let was = self.old.take(); let young = self.action.map_or(9.0, |a| a.1);
        for (new, a) in [(false, was), (true, self.action)] { let Some((i, t)) = a else { continue }; let k = &set.clips[i]; let t2 = t + dt; let whole = k.name == "roll"; if whole { contact = [false; 2]; } if new { self.action = (t2 < k.secs).then_some((i, t2)); } else if young < 0.12 { self.old = Some((i, t2.min(k.secs))); }
            let (f, _) = k.sample(t / k.secs); let fade = if new { smooth(0.0, if whole { 0.07 } else { 0.12 }, t) } else { 1.0 } * smooth(k.secs, k.secs - if whole { 0.16 } else { 0.25 }, t); let legs = if whole { 1.0 } else { 1.0 - go };
            for (b, name) in set.bones.iter().enumerate() { pose.rot[b] = pose.rot[b].slerp(f.rot[b], fade * if lower(name) { legs } else { 1.0 }); }
            pose.pelvis = pose.pelvis.lerp(f.pelvis, fade * legs); }

        // --- lean into turns and into acceleration, head looks where the body is going
        let roll = (self.yaw_rate * s * 0.022).clamp(-0.22, 0.22); let pitch = (-self.accel * 0.018).clamp(-0.12, 0.10) * go; let lean = Quat::from_rotation_z(roll) * Quat::from_rotation_x(pitch);
        let eye = centre + Vec3::Y * (self.actor.eye_height() - self.foot); let to = self.look.map(|p| Quat::from_rotation_y(-self.yaw) * (p - eye)); self.features.step(dt, to);
        let turn = self.features.turn; let look = (self.yaw_rate * 0.10).clamp(-0.5, 0.5) + turn[0]; let nod = Quat::from_rotation_x(turn[1]);
        for (b, name) in set.bones.iter().enumerate() { let extra = match name.as_str() { "head" => look, "neck_01" => look * 0.5, _ => 0.0 }; let legs = name.starts_with("foot") || name.starts_with("ball"); if !legs { pose.rot[b] = lean * Quat::from_rotation_y(extra) * if name == "head" { nod } else { Quat::IDENTITY } * pose.rot[b]; } }

        if self.twist.abs() > 1e-3 || self.bend.length_squared() > 1e-7 { for (b, name) in set.bones.iter().enumerate() { let share = match name.as_str() { "spine_01" => 0.3, "spine_02" => 0.6, "spine_03" => 0.85, n if lower(n) => 0.0, _ => 1.0 }; if share > 0.0 { pose.rot[b] = Quat::from_scaled_axis(self.bend.clamp_length_max(0.9) * share) * Quat::from_rotation_y(self.twist * share) * pose.rot[b]; } } }

        // --- skeleton
        let a = self.actor.clone(); let (mut rot, rest_pelvis) = a.global(&set.bones, &pose.rot, [0, 1].map(|k| self.gear.iter().any(|g| g.hand == k) as u32 as f32)); let hip = a.pelvis(); let base = rest_pelvis + pose.pelvis; let base = lean * base;
        let mut at = a.place(&rot, base);
        // --- feet: where the capture puts them (stretched to the stride), moved onto the real ground, and held still while they carry weight
        let yaw = Quat::from_rotation_y(self.yaw); let to_world = |p: Vec3| feet + yaw * p; let on_floor = 1.0 - self.air; let here = ground(feet.x, feet.z);
        let mut goal = [Vec3::ZERO; 2]; let mut low = 0.0f32;
        for k in 0..2 { let f = a.foot(k); let mut p = at[f]; let z0 = a.head(f).z; p.z = z0 + (p.z - z0) * (1.0 + (stride - 1.0) * go);
            let w0 = to_world(p); let up = (ground(w0.x, w0.z) - here).clamp(-0.45, 0.45); self.lift[k] += (up - self.lift[k]) * ease(14.0, dt); p.y += self.lift[k] * on_floor;
            let world = to_world(p); let hold = contact[k] && on_floor > 0.9;
            // A foot left behind peels off the ground instead of being dragged.
            if hold { let pin = *self.plant[k].get_or_insert(world); let drift = Vec3::new(pin.x - world.x, 0.0, pin.z - world.z); let far = (yaw.inverse() * (pin - feet) - a.head_at(&at, k)).length() > a.leg() * 1.01; if far || drift.length() > 0.16 + 0.05 * s { self.plant[k] = None; } } else { self.plant[k] = None; }
            self.plant_w[k] += ((self.plant[k].is_some() as u32 as f32) - self.plant_w[k]) * ease(25.0, dt);
            if let Some(pin) = self.plant[k] { let q = yaw.inverse() * (pin - feet); p.x += (q.x - p.x) * self.plant_w[k]; p.z += (q.z - p.z) * self.plant_w[k]; }
            goal[k] = p; low = low.min(self.lift[k] * on_floor); }
        // The pelvis drops so the lower foot can reach, and never so far that a leg has to over-stretch.
        let mut need = low; for k in 0..2 { let h = a.head_at(&at, k); let reach = a.leg() * 0.995; let side = Vec3::new(goal[k].x - h.x, 0.0, goal[k].z - h.z).length().min(reach * 0.9); need = need.min(goal[k].y + (reach * reach - side * side).sqrt() - h.y); }
        self.settle += (need.clamp(-0.4, 0.0) * on_floor - self.settle) * ease(20.0, dt); at = a.place(&rot, base + Vec3::Y * self.settle);
        for k in 0..2 { a.solve_leg(&mut rot, &at, k, goal[k]); } at = a.place(&rot, base + Vec3::Y * self.settle); let _ = hip;
        for k in 0..2 { self.ankles[k] = to_world(at[a.foot(k)]); }
        self.features.pose(&a, &mut rot, &mut at); self.hang(&a, &mut rot, &mut at, yaw, feet, dt); self.palette = a.skin(&rot, &at); (self.rot, self.at) = (rot, at); self.model = Mat4::from_rotation_translation(yaw, feet);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DT: f32 = 1.0 / 60.0;
    fn live() -> Live { Live::new(crate::actor::load("ava").unwrap(), 0.9, 1).unwrap() }
    fn flat(_: f32, _: f32) -> f32 { 0.0 }
    /// Walks at a steady speed and returns (worst slide of a planted foot in metres per step, lowest ankle, highest ankle).
    fn walk(speed: f32, ground: &dyn Fn(f32, f32) -> f32) -> (f32, f32, f32) {
        let mut l = live(); let mut slide = 0.0f32; let (mut lo, mut hi) = (9.0f32, -9.0f32); let mut start: [Option<Vec3>; 2] = [None; 2];
        for i in 0..360 { let z = -(i as f32) * speed * DT; l.step(DT, Vec3::new(0.0, 0.9 + ground(0.0, z), z), false, ground); if i < 120 { continue; }
            for k in 0..2 { let p = l.ankles[k]; lo = lo.min(p.y - ground(p.x, p.z)); hi = hi.max(p.y - ground(p.x, p.z)); if l.plant[k].is_some() && l.plant_w[k] > 0.9 { let s = start[k].get_or_insert(p); slide = slide.max(Vec3::new(p.x - s.x, 0.0, p.z - s.z).length()); } else { start[k] = None; } } }
        (slide, lo, hi)
    }
    #[test] fn planted_feet_do_not_slide_at_any_speed() { for v in [0.7f32, 1.25, 2.0, 2.8, 3.4, 4.5] { let (slide, lo, hi) = walk(v, &flat); assert!(slide < 0.02, "{v} m/s: a planted foot slid {:.1} cm", slide * 100.0); assert!(lo > 0.02, "{v} m/s: ankle sank to {lo}"); assert!(hi > lo + 0.05, "{v} m/s: feet never lift"); } }
    #[test] fn feet_follow_a_slope() { let hill = |_: f32, z: f32| -z * 0.2; let (slide, lo, _) = walk(1.4, &hill); assert!(slide < 0.03, "slid {slide}"); assert!(lo > -0.02, "ankle {lo} under the hill"); }
    #[test] fn turning_jumping_and_striking_keep_the_body_whole() {
        let mut l = live(); let mut p = Vec3::new(0.0, 0.9, 0.0); let mut vy = 0.0f32; let mut last: Option<Vec<Vec3>> = None;
        for i in 0..600 { let a = i as f32 * DT; let v = Vec3::new((a * 1.3).sin(), 0.0, (a * 1.1).cos()) * 3.5; if i % 150 == 149 { vy = 7.0; } if i == 300 { l.play("strike"); } vy -= 20.0 * DT; p += v * DT; p.y = (p.y + vy * DT).max(0.9); let air = p.y > 0.901; if !air { vy = 0.0; }
            l.step(DT, p, air, &flat); assert!(l.palette.iter().all(|m| m.is_finite()));
            let pts: Vec<Vec3> = (0..l.actor.bones()).map(|b| l.model.transform_point3(l.palette[b].transform_point3(l.actor.head(b)))).collect();
            if let Some(q) = &last { let j = pts.iter().zip(q).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max); assert!(j < 0.40, "frame {i}: a joint jumped {j} m"); } last = Some(pts); }
    }
    /// Widest point of the shoulders of a person standing relaxed, as a share of their height, clothes included.
    fn shoulder_share(name: &str) -> f32 {
        let a = crate::actor::load(name).unwrap(); let mut l = Live::new(a.clone(), 0.9, 1).unwrap(); for _ in 0..90 { l.step(DT, Vec3::new(0.0, 0.9, 0.0), false, &flat); }
        let p: Vec<Vec3> = a.vertices.iter().map(|v| (0..4).map(|k| l.palette[v.joints[k] as usize].transform_point3(v.pos.into()) * v.weights[k]).sum()).collect(); let h = p.iter().map(|q| q.y).fold(0.0, f32::max);
        let b = p.iter().filter(|q| q.y > h * 0.74 && q.y < h * 0.84); let (lo, hi) = b.fold((9.0f32, -9.0f32), |(l, h), q| (l.min(q.x), h.max(q.x))); let rest = a.vertices.iter().filter(|v| v.pos[1] > h * 0.80 && v.pos[1] < h * 0.84).map(|v| v.pos[0]).fold(0.0, f32::max); println!("{name}: shoulders {:.3} of height {h:.2} (rest half {:.3})", (hi - lo) / h, rest / h); (hi - lo) / h
    }
    #[test] fn shoulders_are_as_wide_as_real_ones() { for n in crate::actor::BUILT_IN { let s = shoulder_share(n); assert!((0.235..0.30).contains(&s), "{n}: {s}"); } } // people measure 0.25 to 0.28 without a jacket
    #[test] fn hair_and_hems_lag_behind_then_come_to_rest() { for n in ["ava", "bjorn", "monk"] { let a = crate::actor::load(n).unwrap(); assert!(!a.swings.is_empty(), "{n} has nothing that swings"); let mut l = Live::new(a.clone(), 0.9, 1).unwrap(); let mut x = 0.0f32; let mut most = 0.0f32; let mut end = 0.0f32;
        for i in 0..420 { let v = if i < 120 { 0.0 } else if i < 210 { 4.5 } else { 0.0 }; x += v * DT; l.step(DT, Vec3::new(0.0, 0.9, -x), false, &flat); let off = a.swings.iter().map(|(b, r)| { let p = a.parent_of(*b).unwrap(); (l.rot[*b] * *r).angle_between(l.rot[p] * *r) }).fold(0.0, f32::max); if (120..260).contains(&i) { most = most.max(off); } end = off; }
        assert!(most > 0.10 && most < 1.3, "{n}: swung {most} rad"); assert!(end < 0.35, "{n}: still hangs {end} rad off"); } }
    #[test] fn broken_motion_files_are_refused() { assert!(MotionSet::parse(b"SMOT").is_err()); let d = crate::actor::file("human", "motion").unwrap(); assert!(MotionSet::parse(&d[..d.len() - 3]).is_err()); assert!(MotionSet::parse(&d).is_ok()); }
    #[test] fn the_same_path_gives_the_same_pose() { let run = || { let mut l = live(); for i in 0..200 { l.step(DT, Vec3::new((i as f32 * 0.02).sin(), 0.9, -(i as f32) * 0.03), false, &flat); } l.palette.iter().flat_map(|m| m.to_cols_array()).map(f32::to_bits).collect::<Vec<_>>() }; assert_eq!(run(), run()); }
}
