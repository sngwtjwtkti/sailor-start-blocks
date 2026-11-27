//! Rig-conditioned motion synthesizer. Compiles an ActionSpec onto whatever controls the rig
//! has (see `rigmap`): a momentum-true root trajectory (first-order speed response, exact
//! ballistic flight, C1 vertical profile), obstacle steering, a gait clock with per-morphology
//! phase offsets, contact intervals with fixed world plants, swing arcs, a reach solver that
//! crouches exactly as much as planted legs need, static balance over the support polygon, and
//! finally per-frame contact solving through the Phase 5 IK controls. Output is plain control
//! channel values, so every clip stays editable, bakeable and exportable.
use super::action::{ActionSpec, Gait, Phase, PhaseKind};
use super::physics::{hermite, lower_envelope, moving_mean, smoothstep, G, com};
use super::rigmap::RigMap;
use crate::rig::eval::Pose;
use crate::rig::metarig::ControlRig;
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, PartialEq)]
pub struct Contact { pub start: usize, pub end: usize, pub plant: Vec3, pub yaw: f32 }

#[derive(Debug, Clone)]
pub struct Motion {
    pub fps: f32, pub spec: ActionSpec, pub phases: Vec<Phase>,
    pub values: Vec<Vec<f32>>, pub poses: Vec<Pose>,
    pub phase_of: Vec<usize>, pub ballistic: Vec<bool>, pub airborne: Vec<bool>, pub static_: Vec<bool>,
    pub root: Vec<Vec3>, pub heading: Vec<f32>,
    pub contacts: Vec<Vec<Contact>>, pub targets: Vec<Vec<Vec3>>, pub foot_yaw: Vec<Vec<f32>>,
    pub launch_speed: f32, pub log: Vec<String>,
}

fn rot_y(a: f32, v: Vec3) -> Vec3 { Quat::from_rotation_y(a) * v }
fn dir(psi: f32) -> Vec3 { Vec3::new(-psi.sin(), 0.0, -psi.cos()) }
fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
fn follow(x: &mut f32, target: f32, dt: f32, tau: f32) { *x += (target - *x) * (1.0 - (-dt / tau.max(1e-4)).exp()); }

/// Critically damped second-order follower: value and velocity stay continuous when the target
/// steps, so joints never get an instantaneous velocity change (no acceleration spikes).
#[derive(Debug, Clone, Copy, Default)]
struct Smooth { x: f32, v: f32 }
impl Smooth {
    fn new(x: f32) -> Self { Self { x, v: 0.0 } }
    fn step(&mut self, target: f32, dt: f32, tau: f32) -> f32 {
        let w = 2.0 / tau.max(1e-4); let n = 8; let h = dt / n as f32;
        for _ in 0..n { let a = w * w * (target - self.x) - 2.0 * w * self.v; self.v += a * h; self.x += self.v * h; }
        self.x
    }
}

/// Makes the requested phases physically possible for this body (logged, never silent).
fn adapt(map: &RigMap, spec: &ActionSpec, log: &mut Vec<String>) -> Vec<Phase> {
    let mut out: Vec<Phase> = vec![];
    for p in &spec.phases {
        let mut p = p.clone();
        if map.legs.is_empty() && matches!(p.kind, PhaseKind::Anticipate | PhaseKind::Takeoff | PhaseKind::Flight | PhaseKind::Land | PhaseKind::Recover | PhaseKind::Fly | PhaseKind::FlyLand) {
            log.push(format!("'{}' needs limbs to push off; this limbless body coils in place instead", p.label)); p.kind = PhaseKind::Idle; p.duration = p.duration.max(0.3);
        }
        if map.wings.is_empty() { match p.kind {
            PhaseKind::Fly => { log.push(format!("'{}' needs wings; performed as a ballistic leap", p.label)); if !matches!(out.last().map(|x: &Phase| &x.kind), Some(PhaseKind::Takeoff)) { out.push(Phase { kind: PhaseKind::Anticipate, duration: 0.35, label: "anticipation".into() }); out.push(Phase { kind: PhaseKind::Takeoff, duration: 0.14, label: "takeoff".into() }); } p.kind = PhaseKind::Flight; }
            PhaseKind::FlyLand => { p.kind = PhaseKind::Land; p.duration = 0.2; }
            _ => {}
        } }
        if p.kind == PhaseKind::Flight && !matches!(out.last().map(|x| &x.kind), Some(PhaseKind::Takeoff)) { out.push(Phase { kind: PhaseKind::Takeoff, duration: 0.14, label: "takeoff (inserted)".into() }); }
        if let Some(prev) = out.last() { if prev.kind == PhaseKind::Flight && !matches!(p.kind, PhaseKind::Land) { out.push(Phase { kind: PhaseKind::Land, duration: 0.2, label: "landing (inserted)".into() }); } }
        if p.kind == PhaseKind::Idle && out.last().map_or(false, |x| x.kind == PhaseKind::Land) { out.push(Phase { kind: PhaseKind::Recover, duration: 0.4, label: "recover (inserted)".into() }); }
        out.push(p);
    }
    out
}

fn froude(g: Gait) -> f32 { match g { Gait::Walk => 0.25, Gait::Trot => 0.6, Gait::Run => 1.0, Gait::Gallop => 1.6 } }
fn duty(g: Gait) -> f32 { match g { Gait::Walk => 0.62, Gait::Trot => 0.45, Gait::Run => 0.36, Gait::Gallop => 0.4 } }
fn stride(g: Gait) -> f32 { match g { Gait::Walk => 1.15, Gait::Trot => 1.4, Gait::Run => 1.7, Gait::Gallop => 2.2 } }

pub fn synthesize(rig: &ControlRig, map: &RigMap, spec: &ActionSpec, fps: f32) -> Result<Motion, String> {
    let mut log = vec![];
    let phases = adapt(map, spec, &mut log);
    let st = &spec.style; let l = map.scale; let dt = 1.0 / fps;
    let sk = &rig.sk; let root_rest = sk.joints[map.root].head;
    let legged = !map.legs.is_empty();
    let speed_mul = (1.0 + 0.25 * st.energy - 0.2 * st.weight - 0.45 * st.stealth).max(0.3);
    let jump_h = (0.32 + 0.15 * st.energy - 0.12 * st.weight).max(0.12) * l;
    let v0 = (2.0 * G * jump_h).sqrt();
    let crouch = (0.17 + 0.06 * st.weight + 0.04 * st.energy) * l;
    let lift_dl = -0.03 * l;
    let cruise = 1.2 * l;

    // Timeline.
    let mut phase_of = vec![]; let mut local = vec![];
    for (i, p) in phases.iter().enumerate() {
        let d = if p.kind == PhaseKind::Flight { 2.0 * v0 / G } else { p.duration };
        let n = (d * fps).round().max(1.0) as usize;
        for k in 0..n { phase_of.push(i); local.push((k as f32 + 0.5) / n as f32 * d); }
    }
    let nf = phase_of.len();
    let kind = |k: usize| &phases[phase_of[k]].kind;
    let ballistic: Vec<bool> = (0..nf).map(|k| *kind(k) == PhaseKind::Flight).collect();
    let airborne: Vec<bool> = (0..nf).map(|k| match kind(k) { PhaseKind::Flight | PhaseKind::Fly => true, PhaseKind::FlyLand => phase_of.get(k + 1) == Some(&phase_of[k]), _ => false }).collect();

    // Horizontal: speed response, heading, obstacle steering.
    let front = sk.joints.iter().map(|j| -(j.head.z.min(j.tail.z))).fold(0.0f32, f32::max);
    let front_rel = sk.joints.iter().map(|j| root_rest.z - j.head.z.min(j.tail.z)).fold(0.0f32, f32::max);
    let obst: Vec<(Vec2, f32)> = spec.obstacles.iter().map(|o| (Vec2::new(o.x * l, o.z * l - front), o.radius * l)).collect();
    let clear = map.half_width + 0.15 * l;
    let (mut pos, mut v, mut psi_goal) = (Vec2::ZERO, 0.0f32, 0.0f32);
    let (mut sv, mut avoid_s) = (Smooth::new(0.0), Smooth::new(0.0)); let mut avoid = 0.0f32; let mut travelled = 0.0f32; let mut sweave = Smooth::new(0.0);
    let body_len = { let (mut lo, mut hi) = (f32::MAX, f32::MIN); for j in &sk.joints { lo = lo.min(j.head.z.min(j.tail.z)); hi = hi.max(j.head.z.max(j.tail.z)); } hi - lo };
    let mut xz = vec![]; let mut heading = vec![]; let mut speed = vec![];
    let mut takeoff_v = 0.0f32;
    for k in 0..nf {
        let p = &phases[phase_of[k]]; let n_in = phase_of.iter().filter(|&&i| i == phase_of[k]).count() as f32;
        match &p.kind {
            PhaseKind::Locomote { gait, turn } => { v = sv.step((froude(*gait) * G * l).sqrt() * speed_mul, dt, 0.45 * (1.0 + 0.5 * st.weight.max(0.0))); psi_goal += turn / n_in; }
            PhaseKind::Takeoff => { let vf = 0.3 * v0 * (1.0 + 0.3 * st.energy); v = lerp(takeoff_v, vf, local[k] / p.duration.max(1e-3)); sv = Smooth { x: v, v: 0.0 }; }
            PhaseKind::Flight => {}
            PhaseKind::Fly => v = sv.step((G * l).sqrt() * speed_mul, dt, 0.6),
            PhaseKind::FlyLand => v = sv.step(0.0, dt, 0.4),
            PhaseKind::Land => { v = sv.step(0.0, dt, 0.12); }
            PhaseKind::Anticipate => v = sv.step(0.0, dt, 0.15),
            _ => v = sv.step(0.0, dt, 0.3),
        }
        v = v.max(0.0); sv.x = sv.x.max(0.0);
        if p.kind != PhaseKind::Takeoff { takeoff_v = v; }
        // Steering: aim for a lane that clears the obstacle by the body's half-width, then hold it.
        let dg = Vec2::new(-psi_goal.sin(), -psi_goal.cos()); let side = Vec2::new(dg.y, -dg.x);
        let mut desire = 0.0f32;
        let wpos = pos + Vec2::new(root_rest.x, root_rest.z);
        for (c, r) in &obst { let rel = *c - wpos; let ahead = rel.dot(dg); let lat = rel.dot(side); let lim = (r + clear) * 1.3;
            if ahead > -(body_len + lim) && ahead < 5.0 * l + front_rel + lim && lat.abs() < lim {
                let need = (lim - lat.abs()) * if lat <= 0.0 { 1.0 } else { -1.0 };
                desire += (1.5 * need / ((ahead - front_rel).max(0.0) + 0.6 * l)).atan().clamp(-0.6, 0.6) * if ahead > 0.0 { 1.0 } else { 0.0 };
            } }
        if !matches!(p.kind, PhaseKind::Flight) {
            // Turning is rate-limited to a minimum turn radius of 1.2 body scales at the current speed.
            let prev = avoid; let a = avoid_s.step(if v > 0.05 { desire } else { 0.0 }, dt, 0.35);
            let lim_rate = (v / (1.2 * l)).max(0.05) * dt; avoid = prev + (a - prev).clamp(-lim_rate, lim_rate); avoid_s.x = avoid;
        }
        travelled += v * dt;
        let wamp = sweave.step(if !legged && gait_active(&p.kind) { 0.35 * (1.0 - 0.5 * st.stealth) } else { 0.0 }, dt, 0.5);
        let weave = wamp * (TAU * travelled / (0.5 * body_len.max(0.5))).sin();
        let psi = psi_goal + avoid + weave;
        pos += Vec2::new(-psi.sin(), -psi.cos()) * v * dt;
        xz.push(pos); heading.push(psi); speed.push(v);
    }

    // Vertical: C1 Hermite pieces, exact ballistic flight.
    let base = |k: usize| -> f32 { if !legged { return 0.0; } match kind(k) {
        PhaseKind::Locomote { gait, .. } => -(0.03 + if matches!(gait, Gait::Run | Gait::Gallop) { 0.05 } else { 0.0 } + 0.15 * st.stealth + 0.04 * st.weight.max(0.0)) * l,
        _ => -(0.01 + 0.1 * st.stealth + 0.03 * (-st.mood).max(0.0)) * l,
    } };
    let mut dy = vec![0.0f32; nf]; let (mut y0, mut s0) = (0.0f32, 0.0f32); let mut launch = v0;
    let mut k = 0;
    while k < nf {
        let pi = phase_of[k]; let start = k; while k < nf && phase_of[k] == pi { k += 1; }
        let p = &phases[pi]; let d = (k - start) as f32 / fps; let b = base(start);
        if p.kind == PhaseKind::Flight && s0 > 0.1 { launch = s0; }
        for f in start..k {
            let t = (f - start) as f32 / fps + dt;
            let (y, _) = match p.kind {
                PhaseKind::Idle | PhaseKind::Locomote { .. } | PhaseKind::Recover => hermite(y0, s0, b, 0.0, d.min(if p.kind == PhaseKind::Recover { d } else { 0.35 }), t),
                PhaseKind::Anticipate => hermite(y0, s0, -crouch, 0.0, d, t),
                PhaseKind::Takeoff => hermite(y0, s0, lift_dl, v0, d, t),
                PhaseKind::Flight => (y0 + launch * t - 0.5 * G * t * t, 0.0),
                PhaseKind::Land => hermite(y0, s0, -1.1 * crouch, 0.0, d, t),
                PhaseKind::Fly => hermite(y0, s0, cruise, 0.0, (d * 0.5).min(1.0), t),
                PhaseKind::FlyLand => hermite(y0, s0, base(start), 0.0, d, t),
            };
            dy[f] = y;
        }
        let t = d;
        let e = match p.kind {
            PhaseKind::Idle | PhaseKind::Locomote { .. } | PhaseKind::Recover => hermite(y0, s0, b, 0.0, d.min(if p.kind == PhaseKind::Recover { d } else { 0.35 }), t),
            PhaseKind::Anticipate => hermite(y0, s0, -crouch, 0.0, d, t),
            PhaseKind::Takeoff => hermite(y0, s0, lift_dl, v0, d, t),
            PhaseKind::Flight => (y0 + launch * t - 0.5 * G * t * t, launch - G * t),
            PhaseKind::Land => hermite(y0, s0, -1.1 * crouch, 0.0, d, t),
            PhaseKind::Fly => hermite(y0, s0, cruise, 0.0, (d * 0.5).min(1.0), t),
            PhaseKind::FlyLand => hermite(y0, s0, base(start), 0.0, d, t),
        };
        y0 = e.0; s0 = e.1;
    }

    // Gait clock, bob and flap envelopes.
    let mut gphase = vec![0.0f32; nf]; let mut gait_of = vec![None; nf]; let mut period = vec![0.0f32; nf];
    let (mut ph, mut sbob, mut sflap) = (0.0f32, Smooth::new(0.0), Smooth::new(0.0));
    let biped = map.legs.len() == 2;
    let flap_f = 2.0 / l.sqrt().max(0.3);
    let mut flap = vec![0.0f32; nf]; let mut flap_env = vec![0.0f32; nf];
    for k in 0..nf {
        // Braking steps: after the locomotion phase the gait keeps stepping while the body still moves.
        let vwalk = (0.25 * G * l).sqrt();
        let g = match kind(k) { PhaseKind::Locomote { gait, .. } => Some(*gait), PhaseKind::Idle | PhaseKind::Recover if legged && speed[k] > 0.12 * vwalk => Some(if speed[k] > 1.6 * vwalk { Gait::Run } else { Gait::Walk }), _ => None };
        if let Some(gait) = g {
            let s = stride(gait) * l * (1.0 + 0.15 * st.energy - 0.35 * st.stealth).max(0.4);
            let t = (s / speed[k].max(1e-3)).clamp(0.4 * l.sqrt(), 1.4 * l.sqrt());
            ph += dt / t; gait_of[k] = Some(gait); period[k] = t;
        }
        gphase[k] = ph;
        let run = matches!(gait_of[k], Some(Gait::Run | Gait::Gallop));
        let env_bob = sbob.step(if gait_of[k].is_some() && biped { 1.0 } else { 0.0 }, dt, 0.3);
        let amp = if run { 0.03 } else { 0.012 } * l * (1.0 + 0.5 * st.energy);
        dy[k] += -amp * env_bob * (2.0 * TAU * ph).cos() * if ballistic[k] { 0.0 } else { 1.0 };
        let flying = matches!(kind(k), PhaseKind::Fly | PhaseKind::FlyLand) || (matches!(kind(k), PhaseKind::Takeoff) && phases.get(phase_of[k] + 1).map_or(false, |p| p.kind == PhaseKind::Fly));
        let env_flap = sflap.step(if flying && !map.wings.is_empty() { 1.0 } else { 0.0 }, dt, 0.25);
        flap[k] = (TAU * flap_f * k as f32 * dt).sin(); flap_env[k] = env_flap;
        if matches!(kind(k), PhaseKind::Fly) { dy[k] += 0.04 * l * env_flap * (TAU * flap_f * k as f32 * dt).cos(); }
    }

    // Static balance frames: every leg planted, not moving, not mid-jump.
    let static_: Vec<bool> = (0..nf).map(|k| matches!(kind(k), PhaseKind::Idle) && speed[k] < 0.02 && legged).collect();

    // Contacts.
    let off_rest: Vec<Vec3> = map.legs.iter().map(|lg| lg.ankle - root_rest).collect();
    let root_at = |k: usize, xz: &[Vec2], dy: &[f32]| Vec3::new(root_rest.x + xz[k].x, root_rest.y + dy[k], root_rest.z + xz[k].y);
    let mut contacts: Vec<Vec<Contact>> = vec![];
    for (li, lg) in map.legs.iter().enumerate() {
        // A swing in progress when the gait stops is finished at its last rate (no dropped feet).
        let mut swing = vec![false; nf]; let (mut lp, mut rate, mut du, mut fin) = (0.0f32, 0.0f32, 0.6f32, false);
        for k in 0..nf {
            if let Some(g) = gait_of[k] {
                let off = map.offsets(g)[li]; let p = gphase[k] + off; rate = if k > 0 { gphase[k] - gphase[k - 1] } else { 0.0 }; du = duty(g);
                lp = p; swing[k] = p.fract() >= du; fin = swing[k];
            } else if fin { let before = lp.floor(); lp += rate.max(0.5 / fps); if lp.floor() > before { fin = false; } else { swing[k] = true; } }
            if airborne[k] { swing[k] = true; }
            let _ = du;
        }
        let mut cs = vec![]; let mut k = 0;
        while k < nf { if swing[k] { k += 1; continue; } let s = k; while k < nf && !swing[k] { k += 1; } cs.push((s, k)); }
        let plant_at = |m: usize| -> (Vec3, f32) { let r = root_at(m, &xz, &vec![0.0; nf]); let p = r + rot_y(heading[m], off_rest[li]); (Vec3::new(p.x, lg.ankle.y, p.z), heading[m]) };
        // Settle steps: a long stance whose foot ends far from its rest place takes a step.
        let mut out = vec![];
        for (s, e) in cs {
            // Plant where the hip will be at mid-stance of this step (gait stance length, else 0.6 s).
            let gl = gait_of[s].map_or(0.6 * fps, |g| duty(g) * period[s] * fps).max(1.0) as usize;
            let len = e - s; let m = (s + len.min(gl) / 2).min(nf - 1); let (pl, yw) = plant_at(m);
            let (end_pl, _) = plant_at(e - 1);
            let stepn = (0.35 * fps) as usize; let at = s + (0.3 * fps) as usize + li * (0.18 * fps) as usize;
            if len as f32 > 1.2 * fps && (end_pl - pl).length() > 0.08 * l && at + stepn + 2 < e {
                out.push(Contact { start: s, end: at, plant: pl, yaw: yw });
                let (p2, y2) = plant_at(e - 1); out.push(Contact { start: at + stepn, end: e, plant: p2, yaw: y2 });
            } else { out.push(Contact { start: s, end: e, plant: pl, yaw: yw }); }
        }
        contacts.push(out);
    }

    // Spine posture, tails, wings, arms: channel values (before leg contacts).
    let mut values: Vec<Vec<f32>> = vec![rig.defaults.clone(); nf];
    let (mut slean, mut stail, mut tail_ph, mut sarm, mut sgait) = (Smooth::new(0.0), Smooth::new(0.15), 0.0f32, Smooth::new(0.0), Smooth::new(0.0));
    for k in 0..nf {
        let run = matches!(gait_of[k], Some(Gait::Run | Gait::Gallop));
        let want_lean = match kind(k) { PhaseKind::Anticipate => 0.14, PhaseKind::Takeoff => 0.02, PhaseKind::Flight => -0.03, PhaseKind::Land => 0.12, PhaseKind::Fly => 0.0, _ => 0.03 + if run { 0.08 } else if gait_of[k].is_some() { 0.03 } else { 0.0 } } + 0.12 * st.stealth + 0.1 * (-st.mood).max(0.0) - 0.04 * st.mood.max(0.0);
        let lean = slean.step(want_lean, dt, 0.3);
        let vref = (0.25 * G * l).sqrt();
        let tail_amp = stail.step(if !legged && gait_of[k].is_some() { 0.75 } else if matches!(kind(k), PhaseKind::Fly) { 0.2 } else if gait_of[k].is_some() { 0.32 } else { 0.15 }, dt, 0.4);
        let want_arm = match kind(k) { PhaseKind::Anticipate => -0.6, PhaseKind::Takeoff => 1.0, PhaseKind::Flight => 0.8, PhaseKind::Land => 0.4, _ => 0.0 };
        let arm_pose = sarm.step(want_arm, dt, 0.16);
        let v = &mut values[k];
        let c = map.root_ch;
        v[c] = xz[k].x; v[c + 1] = dy[k]; v[c + 2] = xz[k].y; v[c + 3] = 0.0; v[c + 4] = heading[k]; v[c + 5] = 0.0;
        if legged { for s in &map.spines { v[s.tip + 2] = -lean * s.reach; v[s.tip + 1] = -0.4 * lean.abs() * s.reach * 0.3; } }
        for t in &map.tails {
            let w = t.wave.unwrap();
            if !legged { tail_ph -= 0.0; }
            v[w] = tail_amp;
            // Limbless travel: the body wave moves tailward at the forward speed (no slip).
            let rate = if !legged { TAU * v[w + 2].max(0.5) * speed[k] / t.reach.max(1e-3) } else { TAU * (0.5 + 0.8 * speed[k] / vref) };
            if t.chain == map.tails[0].chain { tail_ph += rate * dt; }
            v[w + 1] = -tail_ph;
            if legged { v[t.tip + 1] = (-dy[k]).max(0.0) + 0.03 * l; }
        }
        for wg in &map.wings { v[wg.fold] = lerp(0.7, 0.0, flap_env[k]); v[wg.flap] = wg.sign * 0.75 * flap_env[k] * flap[k]; }
        let gamp = sgait.step(if gait_of[k].is_some() { (if run { 0.7 } else { 0.35 }) * (1.0 + 0.4 * st.energy - 0.5 * st.stealth).max(0.2) } else { 0.0 }, dt, 0.4);
        for a in &map.arms {
            let opp = map.legs.iter().enumerate().find(|(_, lg)| lg.side == a.side).map(|(i, _)| i);
            let off = opp.map(|i| map.offsets(Gait::Walk)[i]).unwrap_or(0.0);
            v[a.ikfk] = 0.0;
            v[a.swing] = a.sign * (gamp * (TAU * (gphase[k] + off + 0.2)).sin() + arm_pose);
        }
    }

    // Static balance: shift the root so the centre of mass sits over the support centroid.
    if legged {
        let mut sx = vec![0.0f32; nf]; let mut sz = vec![0.0f32; nf];
        for k in 0..nf { if !static_[k] { continue; }
            let mut v = values[k].clone(); for lg in &map.legs { v[lg.ikfk] = 0.0; }
            let p = rig.forward(&v); let c = com(rig, &map.mass, &p);
            let pl: Vec<Vec3> = contacts.iter().filter_map(|cs| cs.iter().find(|c| c.start <= k && k < c.end).map(|c| c.plant)).collect();
            if pl.len() != map.legs.len() { continue; }
            let cen = pl.iter().copied().sum::<Vec3>() / pl.len() as f32; let mut d = Vec2::new(cen.x - c.x, cen.z - c.z);
            if d.length() > 0.1 * l { d = d.normalize() * 0.1 * l; } sx[k] = d.x; sz[k] = d.y;
        }
        let h = (0.15 * fps) as usize; let (sx, sz) = (moving_mean(&sx, h), moving_mean(&sz, h));
        for k in 0..nf { if ballistic[k] { continue; } let c = map.root_ch; values[k][c] += sx[k]; values[k][c + 2] += sz[k]; }
    }

    // Foot targets per frame (world): stance plants, swing arcs, airborne tucks.
    let mut targets = vec![vec![Vec3::ZERO; nf]; map.legs.len()]; let mut yaws = vec![vec![0.0f32; nf]; map.legs.len()];
    let rootw = |k: usize, values: &Vec<Vec<f32>>| { let c = map.root_ch; root_rest + Vec3::new(values[k][c], values[k][c + 1], values[k][c + 2]) };
    for (li, lg) in map.legs.iter().enumerate() {
        let lift = if map.legs.len() > 0 { 0.1 } else { 0.0 } * l * (1.0 + 0.5 * st.energy - 0.4 * st.stealth).max(0.3);
        let cs = &contacts[li];
        let air = |k: usize| { let r = rootw(k, &values); r + rot_y(heading[k], off_rest[li]) + Vec3::Y * 0.12 * l };
        for c in cs { for k in c.start..c.end { targets[li][k] = c.plant; yaws[li][k] = c.yaw; } }
        // Gaps between contacts (and before the first / after the last).
        let mut gaps = vec![]; let mut prev: Option<&Contact> = None; let mut cur = 0usize;
        for c in cs { if c.start > cur { gaps.push((cur, c.start, prev, Some(c))); } prev = Some(c); cur = c.end; }
        if cur < nf { gaps.push((cur, nf, prev, None)); }
        for (a, b, pc, nc) in gaps {
            let has_air = (a..b).any(|k| airborne[k]);
            let pa = pc.map_or_else(|| { let r = air(a); (Vec3::new(r.x, lg.ankle.y, r.z), heading[a]) }, |c| (c.plant, c.yaw));
            let pb = nc.map_or_else(|| { let r = air(b - 1); (Vec3::new(r.x, lg.ankle.y, r.z), heading[b - 1]) }, |c| (c.plant, c.yaw));
            let run = (a..b).any(|k| matches!(gait_of[k], Some(Gait::Run | Gait::Gallop)));
            for k in a..b {
                let s = (k - a + 1) as f32 / (b - a + 1) as f32;
                if has_air {
                    let w_in = smoothstep((k - a + 1) as f32 / (0.15 * fps)); let w_out = smoothstep((b - k) as f32 / (0.15 * fps));
                    let q = air(k); let mut t = pa.0.lerp(q, w_in); t = pb.0.lerp(t, w_out);
                    t.y = t.y.max(lg.ankle.y); targets[li][k] = t; yaws[li][k] = heading[k];
                } else {
                    let e = smoothstep(s); let mut t = pa.0.lerp(pb.0, e);
                    t.y = lg.ankle.y + lift * if run { 1.6 } else { 1.0 } * (PI * s).sin().powi(2);
                    targets[li][k] = t; yaws[li][k] = lerp(pa.1, pb.1, e);
                }
            }
        }
    }

    // Reach solver: lower the root exactly as much as the legs need (never more), C1-smoothed.
    if legged {
        let mut need = vec![0.0f32; nf];
        for k in 0..nf { if ballistic[k] { continue; }
            let mut v = values[k].clone(); for lg in &map.legs { v[lg.ikfk] = 0.0; }
            let p = rig.forward(&v);
            for (li, lg) in map.legs.iter().enumerate() {
                let hip = rig.head(&p, lg.chain[0]); let t = targets[li][k]; let r = 0.985 * lg.len;
                let h = Vec2::new(hip.x - t.x, hip.z - t.z).length();
                let d = if h < r { t.y + (r * r - h * h).sqrt() - hip.y } else { -0.45 * l };
                need[k] = need[k].min(d.min(0.0));
            }
        }
        let half = (0.12 * fps) as usize;
        let mut k = 0;
        while k < nf { if ballistic[k] { k += 1; continue; } let s = k; while k < nf && !ballistic[k] { k += 1; }
            let env = lower_envelope(&need[s..k], half);
            for (i, e) in env.into_iter().enumerate() { values[s + i][map.root_ch + 1] += e; for t in &map.tails { values[s + i][t.tip + 1] += (-e).max(0.0); } }
        }
        // Air-mode targets follow the (possibly lowered) root.
        let _ = &mut targets;
    }

    // Limbless bodies: follow-the-leader. Every body joint lies on the trail the head has
    // travelled (prefixed by the rest body itself), so the body undulates with zero lateral slip.
    if !legged && !map.spines.is_empty() {
        let rest_pose = rig.rest();
        let mut order: Vec<usize> = vec![]; for s in map.spines.iter().chain(map.tails.iter()) { order.extend(s.chain.iter().copied()); }
        let rest_heads: Vec<Vec3> = std::iter::once(root_rest).chain(order.iter().map(|&j| sk.joints[j].head)).chain(std::iter::once(sk.joints[*order.last().unwrap()].tail)).collect();
        let cum: Vec<f32> = std::iter::once(0.0).chain(rest_heads.windows(2).scan(0.0, |a, w| { *a += (w[1] - w[0]).length(); Some(*a) })).collect();
        let mut hist: Vec<Vec3> = vec![];
        for k in 0..nf {
            let c = map.root_ch; let r = root_rest + Vec3::new(values[k][c], values[k][c + 1], values[k][c + 2]);
            hist.push(r);
            let mut trail: Vec<Vec3> = hist.iter().rev().copied().collect(); trail.extend(rest_heads[1..].iter().copied());
            let mut tc = vec![0.0f32]; for w in trail.windows(2) { tc.push(tc.last().unwrap() + (w[1] - w[0]).length()); }
            let at = |s: f32| { let i = tc.partition_point(|x| *x < s).clamp(1, tc.len() - 1); let t = ((s - tc[i - 1]) / (tc[i] - tc[i - 1]).max(1e-9)).clamp(0.0, 1.0); trail[i - 1].lerp(trail[i], t) };
            let mut p = rig.forward(&values[k]); let _ = &rest_pose;
            for (n, &j) in order.iter().enumerate() {
                let nb = if n + 1 < order.len() { sk.joints[order[n + 1]].head } else { sk.joints[j].tail };
                // Arc length of this joint's head and its next point along the rest body.
                let goal = at(cum[n + 2]); let _ = cum[n + 1];
                p.rot[j] = rig.swing_to(&p, j, nb, goal);
            }
            values[k] = rig.backward(&p, crate::rig::eval::BakeMode::Fk);
        }
    }

    // Contact solve through the rig's own IK controls.
    let mut poses = Vec::with_capacity(nf); let mut root = vec![];
    for k in 0..nf {
        let tk: Vec<Vec3> = (0..map.legs.len()).map(|li| targets[li][k]).collect(); let yk: Vec<f32> = (0..map.legs.len()).map(|li| yaws[li][k]).collect();
        let p = solve_contacts(rig, map, &mut values[k], &tk, &yk, heading[k]);
        root.push(rig.head(&p, map.root)); poses.push(p);
    }
    Ok(Motion { fps, spec: spec.clone(), phases, values, poses, phase_of, ballistic, airborne, static_, root, heading, contacts, targets, foot_yaw: yaws, launch_speed: launch, log })
}

fn gait_active(k: &PhaseKind) -> bool { matches!(k, PhaseKind::Locomote { .. }) }

fn env_of(g: &[Option<Gait>], k: usize, fps: f32) -> f32 {
    let w = (0.25 * fps) as usize; let a = k.saturating_sub(w); let b = (k + w + 1).min(g.len());
    g[a..b].iter().filter(|x| x.is_some()).count() as f32 / (b - a) as f32
}

/// Sets every leg's IK target (and foot yaw lock) so the ankle lands on `targets` in world space,
/// given whatever the other channels (layers included) did to the body. Returns the final pose.
pub fn solve_contacts(rig: &ControlRig, map: &RigMap, v: &mut [f32], targets: &[Vec3], yaws: &[f32], psi: f32) -> Pose {
    if map.legs.is_empty() { return rig.forward(v); }
    for lg in &map.legs { v[lg.ikfk] = 1.0; v[lg.tgt] = 0.0; v[lg.tgt + 1] = 0.0; v[lg.tgt + 2] = 0.0; }
    let p0 = rig.forward(v);
    for (li, lg) in map.legs.iter().enumerate() {
        let xp = lg.hip_parent.map(|q| rig.world_of(&p0, q));
        let local = match xp { Some(x) => x.r.inverse() * (targets[li] - x.t), None => targets[li] };
        let d = local - rig.sk.joints[lg.chain[2]].head; v[lg.tgt] = d.x; v[lg.tgt + 1] = d.y; v[lg.tgt + 2] = d.z;
        v[lg.fk[2] + 1] = yaws[li] - psi;
    }
    rig.forward(v)
}
