//! Hand-to-hand fighting for people: captured sword strokes, combos, guard and parry, dodge rolls, staggers, falls, and opponents that circle, take turns
//! and answer. A game asks for it with `"fight": {...}` on the player and on templates that are drawn as a `character` and `chase`.
//! Times come from the captured clips (`human.motion`), so a blow lands when the blade is seen to land.
use crate::{actormotion::Gear, ecs::EntityId, gamerules::{GameRuntime, Status}, sim::Sim};
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

/// How somebody fights.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FightSpec {
    /// estoc, saber, katana, mace, war_hammer, axe.
    #[serde(default = "d_weapon")] pub weapon: String,
    #[serde(default)] pub shield: bool,
    /// Taken off by a normal cut; a heavy blow takes 1.8 times this.
    #[serde(default = "d_damage")] pub damage: f32,
    /// Opponents only, 0 to 1: how often they guard, how long their combos are and how little they wait.
    #[serde(default = "d_skill")] pub skill: f32,
}
fn d_weapon() -> String { "estoc".into() } fn d_damage() -> f32 { 18.0 } fn d_skill() -> f32 { 0.4 }
/// prop, scale, grip height, turn about the handle, reach from the body's centre in metres, weight of the blow.
const WEAPONS: [(&str, f32, f32, f32, f32, f32); 6] = [("estoc", 0.76, 0.17, 1.5708, 2.15, 1.0), ("saber", 1.0, 0.085, 3.1416, 2.05, 0.9), ("katana", 1.0, 0.14, 1.5708, 2.1, 0.95), ("mace", 1.15, 0.10, 0.0, 1.85, 1.35), ("war_hammer", 1.15, 0.13, 1.5708, 1.9, 1.45), ("axe", 1.1, 0.12, 0.0, 1.9, 1.3)];
const SHIELD: (&str, f32, f32) = ("kite_shield", 0.68, 0.84);
pub fn weapon_names() -> Vec<&'static str> { WEAPONS.iter().map(|w| w.0).collect() }
impl FightSpec {
    fn stats(&self) -> (f32, f32) { WEAPONS.iter().find(|w| w.0 == self.weapon).map_or((2.0, 1.0), |w| (w.4, w.5)) }
    /// Every prop this fighter needs drawn.
    pub fn props(&self) -> Vec<&'static str> { let mut v: Vec<&str> = WEAPONS.iter().filter(|w| w.0 == self.weapon).map(|w| w.0).collect(); if self.shield { v.push(SHIELD.0); } v }
    fn gear(&self) -> Vec<Gear> {
        let mut v: Vec<Gear> = WEAPONS.iter().filter(|w| w.0 == self.weapon).map(|w| Gear { prop: w.0.into(), hand: 1, scale: w.1, grip: w.2, spin: w.3, shield: false, hang: false }).collect();
        if self.shield { v.push(Gear { prop: SHIELD.0.into(), hand: 0, scale: SHIELD.1, grip: SHIELD.2, spin: 0.0, shield: true, hang: false }); } v
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move { Free, Cut(u8), Heavy, Roll, Stagger }
/// Somebody who can fight, as the simulation sees them.
#[derive(Clone, Debug)]
pub struct Fighter {
    pub who: EntityId, pub spec: FightSpec, pub doing: Move, pub t: f32, pub secs: f32, pub hit: f32, landed: bool, queued: bool,
    /// On guard, and for how long: a guard raised at the last moment parries.
    pub guard: bool, pub guard_t: f32, face: f32, slide: Vec3, rest: f32, turn: f32, think: f32, poise: f32, combo: u8, /// Opponents: cleared to attack by the group.
    go: bool, pub engaged: f32, /// The path of the blade through the last ticks of a swing: (near the guard, tip).
    pub trail: Vec<(Vec3, Vec3)>, /// Opponents: share of health left, the same easing down after a blow, and seconds since the last blow.
    pub vigour: [f32; 3],
}
impl Fighter {
    pub fn new(who: EntityId, spec: FightSpec) -> Self { Self { who, spec, doing: Move::Free, t: 0.0, secs: 0.0, hit: 0.0, landed: true, queued: false, guard: false, guard_t: 0.0, face: 0.0, slide: Vec3::ZERO, rest: 0.8, turn: 1.0, think: 0.0, poise: 0.0, combo: 0, go: false, engaged: 0.0, trail: vec![], vigour: [1.0, 1.0, 99.0] } }
    /// Mid-swing with the blow still to come, and the seconds until it lands.
    pub fn threat(&self) -> Option<f32> { matches!(self.doing, Move::Cut(_) | Move::Heavy).then(|| self.hit - self.t).filter(|x| *x > 0.0) }
    fn start(&mut self, sim: &mut Sim, m: Move) {
        let n = match m { Move::Cut(k) => ["cut_a", "cut_b", "cut_c"][k as usize % 3], Move::Heavy => "heavy", Move::Roll => "roll", _ => "" };
        (self.doing, self.t, self.landed, self.queued, self.guard) = (m, 0.0, !matches!(m, Move::Cut(_) | Move::Heavy), false, false);
        (self.secs, self.hit) = sim.actors.get(self.who).and_then(|l| l.timing(n)).unwrap_or((if m == Move::Stagger { 0.75 } else { 0.8 }, 0.35));
        if let Some(l) = sim.actors.get_mut(self.who) { l.play(n); } if matches!(m, Move::Roll) { sim.sound_cues.push("roll".into()); }
    }
}
fn flat(v: Vec3) -> Vec3 { Vec3::new(v.x, 0.0, v.z) }
fn heading(v: Vec3) -> f32 { (-v.x).atan2(-v.z) }
fn ahead(a: f32) -> Vec3 { Vec3::new(-a.sin(), 0.0, -a.cos()) }
fn wrap(a: f32) -> f32 { (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI }
const PARRY: f32 = 0.20;
const SEE: f32 = 9.0;

/// Gives `who` a weapon and the moves to use it.
pub fn arm(sim: &mut Sim, who: EntityId, spec: &FightSpec) {
    if let Some(l) = sim.actors.get_mut(who) { l.gear = spec.gear(); l.armed = true; } sim.fighters.retain(|f| f.who != who); sim.fighters.push(Fighter::new(who, spec.clone()));
}
impl Sim {
    /// Lets go of whatever `e` holds: it drops as a loose thing and lies there.
    pub(crate) fn drop_gear(&mut self, e: EntityId, push: Vec3) {
        let places = self.actors.get(e).map(|l| l.gear_places()).unwrap_or_default(); if let Some(l) = self.actors.get_mut(e) { l.gear.clear(); } self.fighters.retain(|f| f.who != e);
        for (n, m) in places { self.loose_prop(&n, m, push + Vec3::Y * 1.2); }
    }
    fn loose_prop(&mut self, name: &str, m: Mat4, v: Vec3) {
        let Ok(s) = crate::prop::load(name) else { return }; let (k, q, _) = m.to_scale_rotation_translation(); let mid = (s.lo + s.hi) * 0.5; let at = m.transform_point3(mid);
        let e = self.spawn_box(at, (s.size() * 0.5 * k.x).max(Vec3::splat(0.02)), crate::ecs::BodyType::dynamic(1.0, 0.1, 0.6), [1.0; 4]);
        if let Some(t) = self.ecs.transforms.get_mut(e) { t.rotation = q; t.scale = k; } if let Some(x) = self.ecs.velocities.get_mut(e) { x.linear = v; x.angular = Vec3::new(1.0, 2.0, 3.0); }
        let pts = s.hull.iter().map(|p| (*p - mid) * k.x).collect(); let p = self.physics(); p.specify(e, crate::physworld::BodySpec { mass: Some(2.0), ..Default::default() }); p.hull(e, pts);
        self.offsets.insert(e, (name.to_string(), -mid * k.x)); self.keep_debris(e);
    }
    pub fn fighter(&self, e: EntityId) -> Option<&Fighter> { self.fighters.iter().find(|f| f.who == e) }
    /// The opponent the player is dealing with.
    pub fn rival(&self) -> Option<(EntityId, Vec3)> {
        let me = self.player?; self.fighter(me)?; let p = self.player_pos();
        self.fighters.iter().filter(|f| f.who != me).filter_map(|f| Some((f.who, self.ecs.transforms.get(f.who)?.position))).filter(|x| flat(x.1 - p).length() < SEE).min_by(|a, b| a.1.distance(p).total_cmp(&b.1.distance(p)))
    }
}

impl GameRuntime {
    /// One tick of fighting: what everybody does, which blows land, and where it moves them.
    pub(crate) fn step_fights(&mut self, sim: &mut Sim, dt: f32) {
        if sim.fighters.is_empty() || self.status != Status::Playing { return; }
        let Some(me) = sim.player else { return }; let pp = sim.player_pos(); let mut all = std::mem::take(&mut sim.fighters); all.retain(|f| f.who == me || self.ents.iter().any(|e| e.id == f.who));
        let place = |sim: &Sim, e: EntityId| sim.ecs.transforms.get(e).map_or(Vec3::ZERO, |t| t.position); let spots: Vec<(EntityId, Vec3, bool)> = all.iter().map(|f| (f.who, place(sim, f.who), f.doing == Move::Roll && f.t > 0.05 && f.t < 0.62)).collect();
        let threat = all.iter().filter(|f| f.who == me).find_map(|f| f.threat()); let mut blows: Vec<(usize, EntityId, f32, f32, Vec3, bool)> = vec![];
        // At most two press the attack at once; the others circle and wait their turn.
        let busy = all.iter().filter(|f| f.who != me && f.go).count(); let mut free = 2usize.saturating_sub(busy);
        let want_cut = sim.pending_cut; let want_roll = sim.pending_roll; (sim.pending_cut, sim.pending_roll) = (false, false);
        for k in 0..all.len() {
            let pos = spots[k].1; let mine = all[k].who == me; let dice = [self.rnd(), self.rnd(), self.rnd()]; let f = &mut all[k]; f.t += dt; f.guard_t = if f.guard { f.guard_t + dt } else { 0.0 }; f.poise = (f.poise - dt * 0.5).max(0.0); f.slide *= 1.0 - (7.0 * dt).min(1.0);
            if f.doing != Move::Free && f.t >= f.secs { f.doing = Move::Free; f.rest = f.rest.max(0.0); }
            let mut walk = Vec3::ZERO; let mut aim = None;
            if mine {
                let near = spots.iter().filter(|s| s.0 != me).map(|s| s.1 - pos).map(flat).filter(|d| d.length() < SEE).min_by(|a, b| a.length().total_cmp(&b.length()));
                let wish = { let i = sim.input; let f = Vec3::new(-i.cam_yaw.sin(), 0.0, -i.cam_yaw.cos()); let r = Vec3::new(i.cam_yaw.cos(), 0.0, -i.cam_yaw.sin()); (f * i.move_input.y + r * i.move_input.x).clamp_length_max(1.0) };
                let can = f.doing == Move::Free || (matches!(f.doing, Move::Cut(_) | Move::Heavy) && f.landed && f.t > f.hit + 0.12);
                if want_roll && f.doing != Move::Roll && f.doing != Move::Stagger && sim.stamina > 15.0 { sim.stamina -= 18.0; f.face = if wish.length() > 0.2 { heading(wish) } else { f.face }; f.start(sim, Move::Roll); }
                else if want_cut && !can && f.doing != Move::Roll { f.queued = true; }
                else if (want_cut || f.queued) && can { let next = match f.doing { Move::Cut(c) if c < 2 => c + 1, _ => 0 }; if let Some(d) = near.filter(|d| d.length() < 4.5) { f.face = heading(d); } else if wish.length() > 0.2 { f.face = heading(wish); } f.start(sim, Move::Cut(next)); }
                f.guard = sim.input.guard && f.doing == Move::Free; f.engaged += ((near.is_some() as u32 as f32) - f.engaged) * (1.0 - (-3.0 * dt).exp());
                if f.doing == Move::Free { if let Some(d) = near { f.face = heading(d); aim = Some(f.face); } else if f.guard { aim = Some(f.face); } else if wish.length() > 0.2 { f.face = heading(wish); } }
                match f.doing {
                    Move::Roll => { let v = 6.4 * (1.0 - (f.t / f.secs).powi(3) * 0.75); sim.steer = Some(ahead(f.face) * v); }
                    Move::Cut(_) | Move::Heavy => { aim = Some(f.face); let gap = near.filter(|d| wrap(heading(*d) - f.face).abs() < 0.8).map(|d| d.length()); let step = if f.t < f.hit { gap.map_or(1.2, |g| ((g - 1.45) / (f.hit - f.t + 0.05)).clamp(0.0, 6.0)) } else { 0.0 }; sim.steer = Some(ahead(f.face) * step + f.slide); }
                    Move::Stagger => { aim = Some(f.face); sim.steer = Some(f.slide); }
                    Move::Free => { if f.slide.length() > 0.5 { sim.steer = Some(f.slide); } else if f.guard || near.is_some_and(|d| d.length() < 4.0) { sim.input.move_input *= if f.guard { 0.35 } else { 0.62 }; } }
                }
            } else {
                let to = flat(pp - pos); let d = to.length(); let skill = f.spec.skill.clamp(0.0, 1.0); let seen = d < 24.0; let (reach, _) = f.spec.stats(); f.rest -= dt; f.think -= dt;
                if !seen { f.go = false; if let Some(l) = sim.actors.get_mut(f.who) { l.aim = None; } if let Some(e) = self.ents.iter_mut().find(|e| e.id == f.who) { e.steer = None; } continue; }
                if f.doing == Move::Free && d < SEE { f.face += wrap(heading(to) - f.face) * (1.0 - (-9.0 * dt).exp()); }
                if f.think <= 0.0 { f.think = 0.35 + dice[0] * 0.8; if dice[1] < 0.3 { f.turn = -f.turn; } if !f.go && f.rest <= 0.0 && free > 0 && d < 6.5 && dice[2] < 0.35 + 0.5 * skill { f.go = true; free -= 1; } }
                // Seeing a blow coming, the better ones raise their guard in time.
                if f.doing == Move::Free { let danger = d < 3.2 && threat.is_some_and(|t| t < 0.28); if danger && !f.guard && f.combo != 99 { f.combo = 99; f.guard = dice[2] < 0.15 + 0.6 * skill; } if !danger && threat.is_none() { f.combo = 0; if f.guard_t > 0.45 { f.guard = false; } } }
                match f.doing {
                    Move::Free => {
                        let speed = self.p.templates.get(self.ents.iter().find(|e| e.id == f.who).map_or("", |e| e.template.as_str())).map_or(2.5, |t| match &t.behavior { crate::game::Behavior::Chase { speed, .. } => *speed, _ => 2.2 });
                        if d > 6.0 { walk = self.nav_to(pos, pp) * speed; } else if f.go && !f.guard { if d > reach * 0.86 { walk = to / d * speed.max(2.2); } else { let heavy = dice[0] < 0.28; f.start(sim, if heavy { Move::Heavy } else { Move::Cut(0) }); f.combo = (1.0 + skill * 2.4 * dice[1]) as u8; } }
                        else { let ring = 3.4; let r = to / d.max(0.1); walk = Vec3::new(-r.z, 0.0, r.x) * f.turn * 0.95 + r * ((d - ring) * 1.1).clamp(-1.5, 1.6); }
                        if f.guard { walk *= 0.3; } if d < SEE { aim = Some(f.face); }
                    }
                    Move::Cut(c) => { aim = Some(f.face); let step = if f.t < f.hit { ((d - 1.5) / (f.hit - f.t + 0.08)).clamp(0.0, 3.2) } else { 0.0 }; walk = ahead(f.face) * step; if f.t < f.hit * 0.6 { f.face += wrap(heading(to) - f.face) * (1.0 - (-8.0 * dt).exp()); }
                        if f.landed && f.t > f.hit + 0.18 { if f.combo > 1 && c < 2 && d < reach + 0.6 { f.combo -= 1; f.face = heading(to); f.start(sim, Move::Cut(c + 1)); } else if f.t > f.secs - 0.06 { f.go = false; f.combo = 0; f.rest = 0.9 + (1.0 - skill) * 1.6 * dice[2]; } } }
                    Move::Heavy => { aim = Some(f.face); if f.t < f.hit * 0.72 { f.face += wrap(heading(to) - f.face) * (1.0 - (-6.0 * dt).exp()); } else if f.t < f.hit { walk = ahead(f.face) * ((d - 1.4) / 0.2).clamp(0.0, 4.0); } if f.landed && f.t > f.secs - 0.06 { f.go = false; f.combo = 0; f.rest = 1.2 + (1.0 - skill) * 1.5 * dice[2]; } }
                    Move::Stagger => { aim = Some(f.face); f.go = false; }
                    Move::Roll => {}
                }
                // Keep out of each other's way.
                for s in &spots { if s.0 != f.who { let a = flat(pos - s.1); let g = a.length(); let keep = if s.0 == me { 1.0 } else { 1.7 }; if g < keep { walk += a.normalize_or(Vec3::X) * (keep - g) * 3.0; } } }
                if let Some(e) = self.ents.iter_mut().find(|e| e.id == f.who) { e.steer = Some(walk + f.slide); }
            }
            if let Some(l) = sim.actors.get_mut(f.who) { l.aim = aim; l.guard = f.guard; if f.doing == Move::Roll { l.face(f.face); } }
            // The blade's path, for the streak it leaves.
            if matches!(f.doing, Move::Cut(_) | Move::Heavy) && f.t > f.hit - 0.24 && f.t < f.hit + 0.13 { if let Some(m) = sim.actors.get(f.who).and_then(|l| l.gear_places().into_iter().find(|g| g.0 != SHIELD.0)).and_then(|(n, m)| Some((m, crate::prop::load(&n).ok()?.hi.y))) { f.trail.push((m.0.transform_point3(Vec3::Y * m.1 * 0.45), m.0.transform_point3(Vec3::Y * m.1))); } if f.trail.len() > 12 { f.trail.remove(0); } } else if !f.trail.is_empty() { f.trail.remove(0); }
            if !mine { let now = self.ents.iter().find(|e| e.id == f.who).and_then(|e| Some(e.health? / self.p.templates.get(&e.template)?.health?)).unwrap_or(1.0).clamp(0.0, 1.0); f.vigour[2] += dt; if now < f.vigour[0] - 1e-4 { f.vigour[2] = 0.0; } f.vigour[0] = now; if f.vigour[2] > 0.35 { f.vigour[1] += (now - f.vigour[1]) * (1.0 - (-7.0 * dt).exp()); } }
            // The moment the blade lands.
            if !f.landed && f.t >= f.hit { f.landed = true; let (reach, weight) = f.spec.stats(); let heavy = f.doing == Move::Heavy; let arc = match f.doing { Move::Heavy => 0.65, Move::Cut(2) => 1.35, _ => 1.1 }; let power = f.spec.damage * if heavy { 1.8 } else if f.doing == Move::Cut(2) { 1.35 } else { 1.0 }; sim.sound_cues.push(if heavy || weight > 1.2 { "swing heavy" } else { "swing" }.into());
                let can = |p: Vec3| { let d = flat(p - pos); d.length() < reach + 0.3 && (d.length() < 0.7 || wrap(heading(d) - f.face).abs() < arc) && (p.y - pos.y).abs() < 1.8 };
                let hits: Vec<EntityId> = if mine { self.ents.iter().filter(|e| e.health.is_some() && can(place(sim, e.id))).map(|e| e.id).collect() } else if can(pp) { vec![me] } else { vec![] };
                for h in hits { blows.push((k, h, power, weight * if heavy { 1.5 } else { 1.0 }, pos, heavy)); } }
        }
        for (k, to, power, weight, from, heavy) in blows {
            let at = place(sim, to); let away = flat(at - from).normalize_or(Vec3::Z); let spark = from.lerp(at, 0.62) + Vec3::Y * 0.42; let face = all.iter().position(|f| f.who == to);
            if spots.iter().any(|s| s.0 == to && s.2) { continue; } // rolled under it
            let mut dealt = power; let mut parried = false;
            if let Some(t) = face { let f = &mut all[t]; let facing = ahead(f.face).dot(-away) > 0.2;
                if f.guard && facing { parried = f.guard_t < PARRY && !heavy; dealt = if parried { 0.0 } else if heavy { power * 0.45 } else { power * 0.10 }; f.slide = away * if parried { 1.0 } else { 3.2 * weight }; sim.events.push(crate::ai::GameEvent::Clash { at: spark.into(), dir: (-away).into(), size: if parried { 1.5 } else { 1.0 } }); if f.who != me && !parried && f.spec.skill > 0.5 { f.rest = 0.0; } }
                else { f.slide = away * (3.6 * weight); f.poise += weight; if f.poise > 1.6 || heavy || !matches!(f.doing, Move::Heavy) { f.start(sim, Move::Stagger); f.secs = if f.who == me { 0.38 } else { 0.55 + 0.2 * weight }; f.poise = 0.0; f.go = false; f.rest = f.rest.max(0.35); } }
            }
            if let Some(l) = sim.actors.get_mut(to) { l.flinch(away, if dealt < power * 0.5 { 0.35 } else { 0.8 * weight }); }
            if parried { let a = &mut all[k]; a.start(sim, Move::Stagger); a.secs = 1.35; a.go = false; a.slide = -away * 2.4; let w = a.who; if let Some(l) = sim.actors.get_mut(w) { l.flinch(-away, 1.3); } }
            if to == me { if dealt > 0.0 { sim.health = (sim.health - dealt).max(0.0); } sim.trauma.add(if parried { 0.25 } else { 0.38 * weight }, &sim.tuning); } else if dealt > 0.0 { self.hit_from = Some(from); self.damage_ent(sim, to, dealt); self.hit_from = None; sim.trauma.add(0.20 * weight, &sim.tuning); }
            if dealt >= power * 0.5 { sim.events.push(crate::ai::GameEvent::Struck { at: (spark + away * 0.25).into(), dir: away.into(), size: weight }); } sim.hitstop.trigger(if parried { 7 } else if heavy { 6 } else { 4 });
            if let Some(v) = self.ents.iter().any(|e| e.id == to).then(|| sim.ecs.velocities.get_mut(to)).flatten() { if sim.ecs.bodies.get(to).is_some_and(|b| matches!(b, crate::ecs::BodyType::Dynamic { .. })) { v.linear += away * 4.0 * weight + Vec3::Y * 1.5; } }
        }
        // Those who died this tick are no longer fighting.
        all.retain(|f| f.who == me || self.ents.iter().any(|e| e.id == f.who)); sim.fighters = all;
    }
    /// Direction to walk to get from `a` to `b` around whatever stands in between.
    fn nav_to(&mut self, a: Vec3, b: Vec3) -> Vec3 {
        let p = self.p.clone(); let nav = self.nav.get_or_insert_with(|| crate::gamerules::walkable(&p));
        let d = flat(b - a); let path = nav.path(nav.beside(glam::Vec2::new(a.x, a.z), 1.0), nav.beside(glam::Vec2::new(b.x, b.z), 1.8)); let to = path.and_then(|w| w.into_iter().find(|w| (*w - glam::Vec2::new(a.x, a.z)).length() > nav.cell * 1.2)).map_or(d, |w| Vec3::new(w.x - a.x, 0.0, w.y - a.z)); to.normalize_or_zero()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    /// A bare court with the player at the origin facing -Z and one opponent in front.
    fn duel(skill: f32, gap: f32, others: usize) -> Sim {
        let mut objects = vec![json!({ "template": "foe", "at": [0, 1, -gap] })]; for k in 0..others { objects.push(json!({ "template": "foe", "at": [(k as f32 + 1.0) * 2.0 - 3.0, 1, -4.5] })); }
        let g = json!({ "sailor": 1, "name": "duel", "seed": 5, "world": { "half": [14, 14] }, "player": { "start": [0, 0, 0], "character": "leo", "fight": { "weapon": "estoc", "shield": true, "damage": 20 } },
            "templates": { "foe": { "shape": "box", "size": [0.35, 0.9, 0.35], "character": "walt", "health": 400, "tags": ["enemy"], "fight": { "weapon": "saber", "damage": 10, "skill": skill }, "behavior": { "kind": "chase", "speed": 3, "sight": 60 } } },
            "objects": objects, "win_when": { "test": "count", "tag": "enemy", "op": "==", "value": 0 } });
        crate::gamerules::load(&g.to_string()).unwrap_or_else(|e| panic!("{e:?}")).0
    }
    fn foe(s: &Sim) -> Fighter { s.fighters.iter().find(|f| Some(f.who) != s.player).unwrap().clone() }
    fn health(s: &Sim) -> f32 { let w = foe(s).who; s.game.as_ref().unwrap().ents.iter().find(|e| e.id == w).unwrap().health.unwrap() }
    /// Runs until the opponent's next blow is `lead` seconds away.
    fn until_blow(s: &mut Sim, lead: f32) { for _ in 0..3000 { s.step(); if foe(s).threat().is_some_and(|t| t <= lead) { return; } } panic!("no attack in 50 seconds"); }
    #[test] fn every_weapon_exists_and_every_stroke_is_captured() { let m = crate::actormotion::load("human").unwrap(); for n in ["cut_a", "cut_b", "cut_c", "heavy"] { let c = m.clips.iter().find(|c| c.name == n).unwrap_or_else(|| panic!("{n}")); let h = c.hit.unwrap(); assert!(h > 0.2 && h < c.secs - 0.2, "{n}: {h} of {}", c.secs); } for w in weapon_names() { assert!(crate::prop::load(w).is_ok(), "{w}"); } }
    #[test] fn a_combo_runs_through_three_cuts_and_hurts() { let mut s = duel(0.0, 1.8, 0); let h0 = health(&s); let mut seen = vec![]; for i in 0..150 { if i % 8 == 0 { s.pending_actions.push("action".into()); } s.step(); let d = s.fighter(s.player.unwrap()).unwrap().doing; if seen.last() != Some(&d) { seen.push(d); } } assert!([0, 1, 2].iter().all(|k| seen.contains(&Move::Cut(*k))), "{seen:?}"); assert!(health(&s) < h0 - 40.0, "{h0} -> {}", health(&s)); }
    #[test] fn a_cut_behind_your_back_misses() { let mut s = duel(0.0, 1.8, 0); let w = foe(&s).who; s.step(); s.pending_actions.push("action".into()); s.step(); let h0 = health(&s); s.ecs.transforms.get_mut(w).unwrap().position = Vec3::new(0.0, 1.0, 1.8); for _ in 0..40 { s.step(); s.ecs.transforms.get_mut(w).unwrap().position = Vec3::new(0.0, 1.0, s.player_pos().z + 1.8); } assert_eq!(health(&s), h0); }
    #[test] fn a_held_guard_takes_most_of_a_blow_and_a_late_one_parries() {
        let run = |from: f32, up: bool| { let mut s = duel(0.3, 2.0, 0); until_blow(&mut s, from); let h = s.health; let heavy = foe(&s).doing == Move::Heavy; let mut stun = 0.0f32; for _ in 0..30 { s.input.guard = up; s.step(); let f = foe(&s); if f.doing == Move::Stagger { stun = stun.max(f.secs); } } (h - s.health, stun, heavy) };
        let (open, _, _) = run(0.3, false); assert!(open >= 9.0, "unguarded: {open}"); let (held, _, heavy) = run(0.3, true); assert!(held > 0.0 && held <= if heavy { 8.5 } else { 1.5 }, "guarded: {held}"); if !heavy { let (parry, stun, _) = run(0.1, true); assert_eq!(parry, 0.0); assert!(stun > 1.0, "the attacker reels: {stun}"); } }
    #[test] fn a_roll_goes_under_the_blade() { let mut s = duel(0.3, 2.0, 0); until_blow(&mut s, 0.15); let h = s.health; let p = s.player_pos(); s.pending_actions.push("action2".into()); for _ in 0..40 { s.step(); } assert_eq!(s.health, h); assert!(flat(s.player_pos() - p).length() > 2.0, "rolled {}", s.player_pos() - p); }
    #[test] fn they_take_turns_and_do_not_stand_in_each_other() { let mut s = duel(0.9, 3.0, 4); let mut worst = 0; let mut close = 0; for i in 0..1500 { s.step(); s.health = 100.0; let n = s.fighters.iter().filter(|f| Some(f.who) != s.player && matches!(f.doing, Move::Cut(_) | Move::Heavy)).count(); worst = worst.max(n); if i > 200 { let p: Vec<Vec3> = s.fighters.iter().filter(|f| Some(f.who) != s.player).map(|f| s.ecs.transforms.get(f.who).unwrap().position).collect(); for a in 0..p.len() { for b in 0..a { if p[a].distance(p[b]) < 0.6 { close += 1; } } } } } assert!((1..=2).contains(&worst), "{worst} attacked at once"); assert!(close < 60, "two bodies overlapped for {close} ticks"); }
    #[test] fn the_dead_fall_and_drop_what_they_held() { let mut s = duel(0.0, 1.8, 0); let w = foe(&s).who; s.step(); let mut g = s.game.take().unwrap(); g.hit_from = Some(Vec3::ZERO); g.damage_ent(&mut s, w, 1000.0); s.game = Some(g); assert!(s.fighter(w).is_none()); for _ in 0..200 { s.step(); } let blade = s.ecs.entities().find(|e| s.offsets.get(*e).is_some_and(|o| o.0 == "saber")).expect("the sabre lies there"); let y = s.ecs.transforms.get(blade).unwrap().position.y; assert!(y < 0.25, "the sabre floats at {y}"); assert!(s.actors.get(w).unwrap().ankles.iter().all(|a| a.is_finite())); }
    #[test] fn the_same_fight_twice_is_the_same_fight() { let run = || { let mut s = duel(0.7, 3.0, 2); for i in 0..600 { if i % 20 == 0 { s.pending_actions.push("action".into()); } s.input.guard = i % 90 > 60; s.step(); } (s.health.to_bits(), s.player_pos().to_array().map(f32::to_bits), health(&s).to_bits()) }; assert_eq!(run(), run()); }
}
