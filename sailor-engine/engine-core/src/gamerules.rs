//! Runtime for the Sailor project contract (game.rs): turns a validated `Project` into a live `Sim` and runs its rules.
//! Everything here is deterministic (seeded RNG, ordered containers, fixed 1/60 s steps) so replays, bots and
//! multiplayer all agree. The runtime owns no physics: it spawns ordinary Sim entities and steers them.
use crate::{ai::GameEvent, ecs::*, game::*, sim::{Input, Sim, MAX_HEALTH, STEP}, telemetry::Channel};
use glam::{Quat, Vec2, Vec3};
use serde::Serialize;
use std::{cell::Cell, collections::{BTreeMap, BTreeSet, VecDeque}, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Status { Playing, Won, Lost }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Who { Player, Ent(u32, u32) }
fn who(e: EntityId) -> Who { Who::Ent(e.index, e.generation) }

pub(crate) struct Ent { pub(crate) id: EntityId, pub(crate) template: String, tags: Vec<String>, home: Vec3, age: f32, radius: f32, hy: f32, pub(crate) health: Option<f32>, /// Where the fight takes it this tick.
    pub(crate) steer: Option<Vec3>, life: Option<f32>,
    wp: usize, phase: f32, goal: Vec3, regoal: f32, vel: Vec3, moves: bool, throw_t: f32, /// Where a script told it to walk, and how fast.
    order: Option<(Vec3, f32)> }

#[derive(Clone, Copy, Default)]
struct Cx { me: Option<Who>, other: Option<Who>, me_pos: Vec3, other_pos: Vec3 }
enum Ev { Named(String), Enter(String, String), Removed(String, Vec3) }
#[derive(Clone, Copy, PartialEq, Eq)]
enum Why { Despawn, Expire, Death }

/// What the HUD should show for a data-driven game.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct GameHud { pub lines: Vec<String>, pub objective: String, pub banner: String, pub sub: String, pub ended: bool, pub show_vitals: bool,
    /// UI look the HUD is drawn in (uipack::look_ids); games that do not choose one get `clean`.
    pub look: String,
    /// Shop screen to draw over the game (look id, view) while the shop is open.
    pub shop: Option<(String, crate::monetize::ShopView)> }

pub struct GameRuntime {
    pub p: Rc<Project>, pub locale: String, pub status: Status, pub end_message: String, pub elapsed: f32, pub rules_fired: Vec<u32>, pub peak: usize,
    vars: BTreeMap<String, f64>, pub(crate) ents: Vec<Ent>, pub(crate) nav: Option<crate::nav::NavGrid>, timers: BTreeMap<String, f32>, machines: BTreeMap<String, (String, f32)>,
    rule_cd: Vec<f32>, rule_done: Vec<bool>, every_acc: Vec<f32>, spawn_acc: Vec<f32>, spawn_total: Vec<u32>, becomes_prev: Vec<bool>,
    touching: BTreeSet<(usize, Who, Who)>, queue: VecDeque<Ev>, started: bool, rng: Cell<u64>, banner: Option<(String, f32)>,
    budget: u32, pub trips: u32, restoring: bool, /// Where the current blow came from, so pieces fly the right way.
    pub(crate) hit_from: Option<Vec3>,
    script: Option<Box<crate::gamescript::Script>>, /// Things a script made, by the number it was given for them.
    handles: BTreeMap<i64, EntityId>, script_started: bool,
    // monetization
    pub shop_open: bool, shop_sel: usize, shop_note: String, outbox: Vec<crate::monetize::HostMsg>, pending: BTreeSet<String>, ad_cd: BTreeMap<String, f32>, ad_runs: BTreeMap<String, u32>, since_ad: f32,
}

/// Most actions one tick may execute. A runaway rule chain (nested repeats, event storms) is cut off here instead of freezing the game.
pub const ACTION_BUDGET: u32 = 20_000;

fn v3(a: [f32; 3]) -> Vec3 { Vec3::from_array(a) }
/// Terrain height under a point (open worlds).
fn ground(p: Vec3) -> f32 { let h = crate::terrain::height(p.x, p.z); if crate::terrain::is_sea() { h.max(crate::terrain::WATER_LEVEL) } else { h } } // at sea, heights are measured from the water
fn flat(v: Vec3) -> Vec3 { Vec3::new(v.x, 0.0, v.z) }

impl GameRuntime {
    pub fn new(p: Project) -> Self {
        let (nr, ns) = (p.rules.len(), p.spawners.len()); let p0 = p.clone();
        Self { locale: "en".into(), vars: p.vars.clone(), rng: Cell::new((p.seed ^ 0x9E37_79B9_7F4A_7C15) | 1), p: Rc::new(p), status: Status::Playing, end_message: String::new(), elapsed: 0.0,
            rules_fired: vec![0; nr], peak: 0, ents: vec![], timers: BTreeMap::new(), machines: BTreeMap::new(), rule_cd: vec![0.0; nr], rule_done: vec![false; nr],
            every_acc: vec![0.0; nr], spawn_acc: vec![0.0; ns], spawn_total: vec![0; ns], becomes_prev: vec![false; nr], touching: BTreeSet::new(),
            queue: VecDeque::new(), started: false, banner: None, budget: ACTION_BUDGET * 4, trips: 0, restoring: false, hit_from: None, nav: None, script: p0.script.as_ref().and_then(|s| crate::gamescript::Script::new(&s.text(), p0.seed).ok()).map(Box::new), handles: BTreeMap::new(), script_started: false,
            shop_open: false, shop_sel: 0, shop_note: String::new(), outbox: vec![], pending: BTreeSet::new(), ad_cd: BTreeMap::new(), ad_runs: BTreeMap::new(), since_ad: 1.0e9 }
    }
    pub(crate) fn rnd(&self) -> f32 { let mut x = self.rng.get(); x ^= x << 13; x ^= x >> 7; x ^= x << 17; self.rng.set(x); ((x >> 40) as f32) / 16_777_216.0 }
    fn between(&self, a: f32, b: f32) -> f32 { a + (b - a) * self.rnd() }

    /// Place the starting objects.
    pub fn populate(&mut self, sim: &mut Sim) {
        let p = self.p.clone();
        for o in &p.objects { for k in 0..o.count { let at = v3(o.at) + Vec3::X * (o.spacing * k as f32); self.place(sim, o, at); } }
    }
    /// Puts one placed thing into the world, turned the way the placement says.
    fn place(&mut self, sim: &mut Sim, o: &Placement, at: Vec3) -> Option<EntityId> {
        let e = self.spawn_template(sim, &o.template, at, None)?; if o.turn != 0.0 { if let Some(t) = sim.ecs.transforms.get_mut(e) { t.rotation = Quat::from_rotation_y(o.turn.to_radians()); } if let Some(l) = sim.actors.get_mut(e) { l.yaw = o.turn.to_radians(); } if matches!(sim.ecs.bodies.get(e), Some(BodyType::Static)) { if let Some(Collider::Aabb { half_extents }) = sim.ecs.colliders.get_mut(e) { *half_extents = v3(o.turned((*half_extents).into())); } } } Some(e)
    }

    // ---------- variables, conditions ----------
    fn var(&self, sim: &Sim, name: &str) -> f64 {
        match name { "score" => sim.score as f64, "health" => sim.health as f64, "time" => self.elapsed as f64, _ => self.vars.get(name).copied().unwrap_or(0.0) }
    }
    fn set_var(&mut self, sim: &mut Sim, name: &str, v: f64) {
        if !v.is_finite() { return; }
        match name { "score" => sim.score = v.max(0.0) as u32, "health" => sim.health = (v as f32).clamp(0.0, MAX_HEALTH), "time" => {}, _ => { self.vars.insert(name.to_string(), v); } }
    }
    fn val(&self, sim: &Sim, v: &Val) -> f64 { match v { Val::Num(n) => *n, Val::Var(n) => self.var(sim, n.trim_start_matches('$')) } }
    pub fn var_now(&self, sim: &Sim, name: &str) -> f64 { self.var(sim, name) }
    pub fn count(&self, tag: &str) -> usize { self.ents.iter().filter(|e| e.tags.iter().any(|t| t == tag)).count() }
    fn ent_pos(&self, sim: &Sim, e: &Ent) -> Vec3 { sim.ecs.transforms.get(e.id).map(|t| t.position).unwrap_or(e.home) }
    pub fn positions(&self, sim: &Sim, tag: &str) -> Vec<Vec3> { self.ents.iter().filter(|e| e.tags.iter().any(|t| t == tag)).map(|e| self.ent_pos(sim, e)).collect() }
    fn state_is(&self, spec: &str) -> bool { spec.split_once('.').is_some_and(|(m, s)| self.machines.get(m).is_some_and(|(cur, _)| cur == s)) }

    fn cond(&self, sim: &Sim, c: &Cond) -> bool {
        match c {
            Cond::Var { name, op, value } => op.test(self.var(sim, name), self.val(sim, value)),
            Cond::Count { tag, op, value } => op.test(self.count(tag) as f64, self.val(sim, value)),
            Cond::Health { op, value } => op.test(sim.health as f64, *value as f64),
            Cond::Score { op, value } => op.test(sim.score as f64, *value as f64),
            Cond::Time { op, value } => op.test(self.elapsed as f64, *value as f64),
            Cond::State { machine, is } => self.machines.get(machine).is_some_and(|(s, _)| s == is),
            Cond::Near { tag, within } => { let pp = sim.player_pos(); self.positions(sim, tag).iter().any(|q| q.distance(pp) < *within) }
            Cond::All { of } => of.iter().all(|c| self.cond(sim, c)),
            Cond::Any { of } => of.iter().any(|c| self.cond(sim, c)),
            Cond::Not { of } => !self.cond(sim, of),
            Cond::Speed { op, value } => op.test(sim.player_speed() as f64, *value as f64),
            Cond::Chance { p } => self.rnd() < *p,
        }
    }
    fn fmt_num(x: f64) -> String { if (x - x.round()).abs() < 1e-6 { format!("{}", x.round() as i64) } else { format!("{x:.1}") } }
    /// Resolve `@key` through the strings table: current locale, then English, then the key itself.
    fn tr(&self, text: &str) -> String {
        let mut out = text.to_string();
        let mut keys = string_keys(text); keys.sort_by_key(|k| std::cmp::Reverse(k.len()));
        for k in keys { let v = self.p.strings.get(&k).and_then(|t| t.get(&self.locale).or_else(|| t.get("en"))).cloned().unwrap_or_else(|| k.clone()); out = out.replace(&format!("@{k}"), &v); }
        out
    }
    fn fmt(&self, sim: &Sim, text: &str) -> String {
        let text = &self.tr(text);
        let mut out = text.to_string();
        for name in placeholders(text) {
            let v = if let Some(t) = name.strip_prefix('#') { self.count(t) as f64 } else if name == "time" { self.elapsed.floor() as f64 } else { self.var(sim, &name) };
            out = out.replace(&format!("{{{name}}}"), &Self::fmt_num(v));
        }
        out
    }
    pub fn hud(&self, sim: &Sim) -> GameHud {
        let p = &self.p;
        let lines = p.hud.iter().filter(|l| l.cond.as_ref().is_none_or(|c| self.cond(sim, c))).map(|l| self.fmt(sim, &l.text)).collect();
        let objective = p.objective.iter().find(|l| l.cond.as_ref().is_none_or(|c| self.cond(sim, c))).map(|l| self.fmt(sim, &l.text)).unwrap_or_default();
        let (banner, sub, ended) = match self.status {
            Status::Won => (if self.end_message.is_empty() { "YOU WIN".into() } else { self.tr(&self.end_message) }, "PRESS R TO PLAY AGAIN".to_string(), true),
            Status::Lost => (if self.end_message.is_empty() { "GAME OVER".into() } else { self.tr(&self.end_message) }, "PRESS R TO TRY AGAIN".to_string(), true),
            Status::Playing => (self.banner.as_ref().map(|b| b.0.clone()).unwrap_or_default(), String::new(), false),
        };
        let shop = if self.shop_open { Some((p.ui.as_ref().map(|u| u.look.clone()).unwrap_or_else(|| "toon".into()), self.shop_view())) } else { None };
        GameHud { lines, objective, banner, sub, ended, show_vitals: p.player.show_vitals, look: p.ui.as_ref().map_or_else(|| "clean".into(), |u| u.look.clone()), shop }
    }

    // ---------- monetization ----------
    pub fn has_shop(&self) -> bool { self.p.monetization.as_ref().is_some_and(|m| !m.shop.is_empty() || !m.rewarded.is_empty()) }
    pub fn owned(&self, item: &str) -> u32 { self.vars.get(&format!("owned_{item}")).copied().unwrap_or(0.0) as u32 }
    pub fn toggle_shop(&mut self) { if self.status == Status::Playing && (self.shop_open || self.has_shop()) { self.shop_open = !self.shop_open; self.shop_sel = 0; self.shop_note.clear(); } }
    pub fn shop_rows(&self) -> Vec<crate::monetize::ShopRow> {
        let Some(m) = self.p.monetization.as_ref() else { return vec![] };
        let mut rows: Vec<crate::monetize::ShopRow> = m.shop.iter().map(|i| crate::monetize::ShopRow { title: i.name.clone(), detail: i.description.clone(), price: crate::monetize::price_text(i.price_usd), icon: i.icon.clone(),
            owned: i.kind == crate::monetize::ItemKind::Once && self.owned(&i.id) > 0, waiting: self.pending.contains(&i.id), ..Default::default() }).collect();
        rows.extend(m.rewarded.iter().map(|r| { let cd = self.ad_cd.get(&r.id).copied().unwrap_or(0.0); let capped = r.max_per_run > 0 && self.ad_runs.get(&r.id).copied().unwrap_or(0) >= r.max_per_run;
            crate::monetize::ShopRow { title: r.label.clone(), detail: if capped { "Used up for this run".into() } else if cd > 0.0 { format!("Ready in {}s", cd.ceil() as u32) } else { String::new() }, price: "FREE".into(), icon: "smart_display".into(),
                ad: true, waiting: self.pending.contains(&r.id), disabled: cd > 0.0 || capped, ..Default::default() } }));
        rows
    }
    pub fn shop_view(&self) -> crate::monetize::ShopView { let rows = self.shop_rows(); crate::monetize::ShopView { title: "SHOP".into(), selected: self.shop_sel.min(rows.len().saturating_sub(1)), rows, note: self.shop_note.clone() } }
    pub fn shop_nav(&mut self, d: i32) { let n = self.shop_rows().len() as i32; if n > 0 { self.shop_sel = (self.shop_sel as i32 + d).rem_euclid(n) as usize; } }
    pub fn shop_select(&mut self) {
        let Some(m) = self.p.monetization.clone() else { return };
        let i = self.shop_sel;
        if i < m.shop.len() { let id = m.shop[i].id.clone(); self.buy(&id); } else if let Some(r) = m.rewarded.get(i - m.shop.len()) { let id = r.id.clone(); self.offer_rewarded(&id); }
    }
    /// Ask the host to charge for an item. Nothing is granted until the host answers `Purchased`.
    pub fn buy(&mut self, item: &str) {
        let Some(it) = self.p.monetization.as_ref().and_then(|m| m.shop.iter().find(|i| i.id == item)).cloned() else { return };
        if it.kind == crate::monetize::ItemKind::Once && self.owned(item) > 0 { self.shop_note = "YOU ALREADY OWN THIS".into(); return; }
        if !self.pending.insert(item.to_string()) { return; }
        self.shop_note = "WAITING FOR PAYMENT...".into();
        self.outbox.push(crate::monetize::HostMsg::Buy { item: item.to_string() });
    }
    pub fn offer_rewarded(&mut self, id: &str) {
        let Some(r) = self.p.monetization.as_ref().and_then(|m| m.rewarded.iter().find(|r| r.id == id)).cloned() else { return };
        if self.ad_cd.get(id).copied().unwrap_or(0.0) > 0.0 || (r.max_per_run > 0 && self.ad_runs.get(id).copied().unwrap_or(0) >= r.max_per_run) || !self.pending.insert(id.to_string()) { return; }
        self.shop_note = "LOADING AD...".into();
        self.outbox.push(crate::monetize::HostMsg::Ad { kind: "rewarded".into(), id: id.to_string() });
    }
    pub fn offer_interstitial(&mut self) {
        let Some(i) = self.p.monetization.as_ref().and_then(|m| m.interstitial.as_ref()) else { return };
        if self.since_ad < i.min_gap { return; }
        self.since_ad = 0.0;
        self.outbox.push(crate::monetize::HostMsg::Ad { kind: "interstitial".into(), id: "interstitial".into() });
    }
    pub fn drain_outbox(&mut self) -> Vec<crate::monetize::HostMsg> { std::mem::take(&mut self.outbox) }
    /// The host's answer to a `HostMsg`. Grants and rewards run here, once per confirmed purchase or finished ad.
    pub fn host_event(&mut self, sim: &mut Sim, ev: crate::monetize::HostEvent) {
        use crate::monetize::HostEvent as E;
        let p = self.p.clone();
        match ev {
            E::Purchased { item } => {
                if !self.pending.remove(&item) { return; } // only answers to our own requests count
                let Some(it) = p.monetization.as_ref().and_then(|m| m.shop.iter().find(|i| i.id == item)) else { return };
                let n = self.owned(&item) + 1; self.vars.insert(format!("owned_{item}"), n as f64);
                let was = self.budget; self.budget = ACTION_BUDGET;
                self.run(sim, &it.grants, &Cx::default(), 1); self.budget = was;
                self.shop_note = format!("THANKS! {} ADDED", it.name.to_uppercase());
                sim.telemetry.emit(sim.tick, Channel::Sound, "purchase", "purchase_sfx");
            }
            E::Restore { item, times } => {
                let Some(it) = p.monetization.as_ref().and_then(|m| m.shop.iter().find(|i| i.id == item)) else { return };
                let n = if it.kind == crate::monetize::ItemKind::Once { if self.owned(&item) > 0 { return; } 1 } else { times.clamp(1, 20) };
                self.vars.insert(format!("owned_{item}"), (self.owned(&item) + n) as f64);
                for _ in 0..n { let was = self.budget; self.budget = ACTION_BUDGET; self.run(sim, &it.grants, &Cx::default(), 1); self.budget = was; }
            }
            E::PurchaseFailed { item } => { if self.pending.remove(&item) { self.shop_note = "PURCHASE CANCELLED".into(); } }
            E::AdDone { id, ok } => {
                if !self.pending.remove(&id) { return; }
                let Some(r) = p.monetization.as_ref().and_then(|m| m.rewarded.iter().find(|r| r.id == id)) else { return };
                if !ok { self.shop_note = "AD NOT FINISHED - NO REWARD".into(); return; }
                self.ad_cd.insert(id.clone(), r.cooldown); *self.ad_runs.entry(id).or_insert(0) += 1;
                let was = self.budget; self.budget = ACTION_BUDGET;
                self.run(sim, &r.reward, &Cx::default(), 1); self.budget = was;
                self.shop_note = "REWARD GRANTED".into();
            }
        }
    }

    // ---------- spawning / removal ----------
    fn spawn_template(&mut self, sim: &mut Sim, name: &str, pos: Vec3, vel: Option<Vec3>) -> Option<EntityId> {
        let p = self.p.clone();
        let t = p.templates.get(name)?;
        if self.ents.len() >= p.world.max_things() || !pos.is_finite() { return None; }
        let body = match t.physics { Some(Physics::Static) => BodyType::Static, Some(Physics::Dynamic) => BodyType::dynamic(5.0, 0.2, 0.6), None => BodyType::Kinematic };
        let (shape, size) = dims(&p, t);
        let pos = if p.world.open { pos + Vec3::Y * ground(pos) } else { pos };
        let pos = if t.model.is_some() || scanned(t).is_some() { pos + Vec3::new(0.0, size[1], 0.0) } else { pos }; // models stand on the placement point
        let e = match shape { Shape::Sphere => sim.spawn_sphere(pos, size[0], body, t.color), Shape::Box => sim.spawn_box(pos, v3(size), body, t.color) };
        dress(sim, e, &p, t);
        if t.physics.is_none() { sim.ecs.colliders.remove(e); }
        if let Some(f) = &t.fight { crate::combat::arm(sim, e, f); } if t.lamp > 0.0 { sim.lamps.push((e, t.lamp.min(10.0), lamp_colour(t))); } if t.burns > 0.0 { sim.fires.push((e, t.burns.min(6.0))); }
        if t.physics == Some(Physics::Dynamic) || t.body.is_some() { sim.physics().specify(e, t.body.clone().unwrap_or_default()); }
        if t.spin != 0.0 { if let Some(v) = sim.ecs.velocities.get_mut(e) { v.angular.y = t.spin; } }
        let radius = match shape { Shape::Sphere => size[0], Shape::Box => size[0].max(size[2]) } + t.reach.unwrap_or(0.3);
        let pv = match (&t.behavior, vel) { (Behavior::Projectile { .. }, Some(v)) => v, (Behavior::Projectile { velocity }, None) => v3(*velocity), _ => Vec3::ZERO };
        self.ents.push(Ent { id: e, template: name.to_string(), tags: t.tags.clone(), home: pos, age: 0.0, radius, hy: if p.world.open { pos.y - ground(pos) } else { pos.y }, health: t.health, steer: None, life: t.lifetime,
            wp: 0, phase: self.rnd() * 6.28, goal: pos, regoal: 0.0, vel: pv, moves: t.physics.is_none(), throw_t: 1.0 + self.rnd() * 2.0, order: None });
        if let Some(c) = &t.cloth { // `pos` is the top of the held edge
            sim.hide_base(e); sim.hang(e, c.clone(), pos); if c.kind == crate::gamecloth::Kind::Flag { let floor = if p.world.open { ground(pos) } else { 0.0 }; let h = (pos.y - floor).max(0.1); sim.attach_part(e, 0.0, &crate::game::Part { shape: Shape::Box, size: [0.035, h * 0.5 + 0.06, 0.035], at: [-0.03, 0.06 - h * 0.5, 0.0], color: [0.55, 0.56, 0.58, 1.0], swing: 0.0 }); } }
        if !t.parts.is_empty() {
            let base = match t.shape { Shape::Sphere => t.size[0], Shape::Box => t.size[1] };
            sim.hide_base(e);
            for part in &t.parts { sim.attach_part(e, base, part); }
        }
        if p.world.open && p.world.sea.is_none() && self.elapsed <= 0.0 { sim.stream(e); } // far scenery sleeps; whatever is made during play, and everything at sea, stays awake
        self.peak = self.peak.max(self.ents.len());
        let cx = Cx { me: Some(who(e)), me_pos: pos, ..Default::default() };
        self.run(sim, &t.on_spawn, &cx, 1);
        Some(e)
    }
    fn remove(&mut self, sim: &mut Sim, id: EntityId, why: Why) {
        let Some(i) = self.ents.iter().position(|e| e.id == id) else { return };
        let ent = self.ents.remove(i);
        let pos = sim.ecs.transforms.get(id).map(|t| t.position).unwrap_or(ent.home); let p = self.p.clone();
        if matches!(why, Why::Death) { if p.templates.get(&ent.template).is_some_and(|t| t.body.as_ref().is_some_and(|b| b.breaks.is_some())) { let from = self.hit_from.unwrap_or(pos - Vec3::Y * 0.2); sim.shatter(id, &ent.template, from, 6.0); } }
        let fell = matches!(why, Why::Death) && { let (from, hard) = self.hit_from.map_or((pos - sim.player_forward(), 3.0), |h| (h, 5.5)); sim.fall(id, from, hard) };
        if !fell { sim.despawn(id); }
        let w = who(id);
        self.touching.retain(|(_, a, b)| *a != w && *b != w);
        let p = self.p.clone();
        let cx = Cx { me: Some(w), me_pos: pos, ..Default::default() };
        if let Some(t) = p.templates.get(&ent.template) {
            match why { Why::Expire => self.run(sim, &t.on_expire, &cx, 1), Why::Death => self.run(sim, &t.on_death, &cx, 1), Why::Despawn => {} }
        }
        for tag in &ent.tags { self.queue.push_back(Ev::Removed(tag.clone(), pos)); }
    }
    fn targets(&self, sel: &str, cx: &Cx) -> Vec<EntityId> {
        let pick = |w: Option<Who>| match w { Some(Who::Ent(i, g)) => vec![EntityId { index: i, generation: g }], _ => vec![] };
        match sel {
            "self" => pick(cx.me), "other" => pick(cx.other),
            _ => if let Some(t) = sel.strip_prefix("tag:") { self.ents.iter().filter(|e| e.tags.iter().any(|x| x == t)).map(|e| e.id).collect() }
                 else if let Some(t) = sel.strip_prefix("template:") { self.ents.iter().filter(|e| e.template == t).map(|e| e.id).collect() } else { vec![] },
        }
    }
    fn arena_clamp(&self, p: Vec3) -> Vec3 { let [hx, hz] = self.p.world.half; Vec3::new(p.x.clamp(-hx + 1.0, hx - 1.0), p.y, p.z.clamp(-hz + 1.0, hz - 1.0)) }
    fn pos_of(&self, sim: &Sim, pos: &Pos, cx: &Cx) -> Vec3 {
        let pp = sim.player_pos();
        let p = if let Some(a) = pos.at { v3(a) }
        else if let Some([lo, hi]) = pos.area { Vec3::new(self.between(lo[0], hi[0]), self.between(lo[1], hi[1]), self.between(lo[2], hi[2])) }
        else if let Some([a, b]) = pos.ring { let ang = self.rnd() * std::f32::consts::TAU; let d = self.between(a, b); let y = pos.offset.map_or(0.8, |o| o[1]); Vec3::new(pp.x + ang.cos() * d, y, pp.z + ang.sin() * d) }
        else if let Some(m) = pos.ahead { let f = flat(sim.player_forward()).normalize_or(Vec3::NEG_Z); Vec3::new(pp.x, pp.y - 0.2, pp.z) + f * m }
        else { cx.me_pos + pos.offset.map_or(Vec3::ZERO, v3) };
        self.arena_clamp(p)
    }

    // ---------- actions ----------
    fn end(&mut self, sim: &mut Sim, st: Status, msg: &str) {
        if self.status != Status::Playing { return; }
        self.status = st; self.end_message = msg.to_string();
        let n = if st == Status::Won { "win" } else { "lose" };
        sim.telemetry.emit(sim.tick, Channel::Sound, n, &format!("{n}_sting")); sim.telemetry.emit(sim.tick, Channel::Ui, n, &format!("{n}_banner"));
        if self.p.monetization.as_ref().and_then(|m| m.interstitial.as_ref()).is_some_and(|i| i.on.iter().any(|o| o == n)) { self.shop_open = false; self.offer_interstitial(); }
    }
    fn goto(&mut self, sim: &mut Sim, machine: &str, state: &str) {
        let p = self.p.clone();
        let Some(m) = p.machines.get(machine) else { return };
        if !m.states.contains_key(state) { return; }
        if let Some((cur, _)) = self.machines.get(machine).cloned() { if let Some(s) = m.states.get(&cur) { self.run(sim, &s.on_exit, &Cx::default(), 1); } }
        self.machines.insert(machine.to_string(), (state.to_string(), 0.0));
        self.run(sim, &m.states[state].on_enter, &Cx::default(), 1);
        self.queue.push_back(Ev::Enter(machine.to_string(), state.to_string()));
    }
    pub(crate) fn damage_ent(&mut self, sim: &mut Sim, id: EntityId, amount: f32) {
        let Some(e) = self.ents.iter_mut().find(|e| e.id == id) else { return };
        let Some(h) = e.health.as_mut() else { return };
        *h -= amount;
        let dead = *h <= 0.0;
        sim.telemetry.emit(sim.tick, Channel::Sound, "hit", "hit_sfx");
        if dead { self.remove(sim, id, Why::Death); }
    }
    pub fn script_error(&self) -> Option<&str> { self.script.as_ref().and_then(|s| s.error.as_deref()) }
    fn resolve(&self, h: i64) -> Option<EntityId> { if h < 0 { self.handles.get(&h).copied() } else if h > 0 { let h = h - 1; Some(EntityId { index: h as u32, generation: (h >> 32) as u32 }) } else { None } }
    /// Runs one script hook on a picture of the world, then does what it asked for.
    fn script_call(&mut self, sim: &mut Sim, hook: &str, args: Vec<rhai::Dynamic>) {
        use crate::gamescript::{Cmd, Thing, World};
        let Some(mut sc) = self.script.take() else { return }; if !sc.wants(hook) { self.script = Some(sc); return; }
        let names: std::collections::HashMap<EntityId, i64> = self.handles.iter().map(|(h, e)| (*e, *h)).collect(); let mut vars = self.vars.clone(); for k in ["score", "health", "time"] { vars.insert(k.into(), self.var(sim, k)); }
        sc.see(World { things: self.ents.iter().map(|e| Thing { h: names.get(&e.id).copied().unwrap_or(((e.id.generation as i64) << 32 | e.id.index as i64) + 1), template: e.template.clone(), tags: e.tags.clone(), pos: self.ent_pos(sim, e), vel: sim.afloat.get(e.id).map(|a| Vec3::new(-a.yaw.sin(), 0.0, -a.yaw.cos()) * a.speed).unwrap_or_else(|| sim.ecs.velocities.get(e.id).map_or(Vec3::ZERO, |v| v.linear)), health: e.health.unwrap_or(0.0), facing: sim.afloat.get(e.id).map(|a| Vec3::new(-a.yaw.sin(), 0.0, -a.yaw.cos())).or_else(|| sim.ecs.transforms.get(e.id).map(|t| t.rotation * Vec3::NEG_Z)).unwrap_or(Vec3::NEG_Z) }).collect(),
            player: sim.player_pos(), player_vel: sim.player_velocity(), facing: sim.player_forward(), health: sim.health, grounded: sim.player.and_then(|p| sim.ecs.bodies.get(p)).is_some_and(|b| b.grounded()), time: self.elapsed, vars, half: self.p.world.half, seed: self.p.seed });
        let cmds = sc.call(hook, args); if let Some(e) = &sc.error { eprintln!("script stopped: {e}"); } self.script = Some(sc);
        for c in cmds { if self.status != Status::Playing { break; } match c {
            Cmd::Set(n, v) => self.set_var(sim, &n, v), Cmd::Spawn { h, template, at, vel } => { let at = self.arena_clamp(at); if let Some(e) = self.spawn_template(sim, &template, at, vel) { self.handles.insert(h, e); } }
            Cmd::Remove(h) => if let Some(e) = self.resolve(h) { self.remove(sim, e, Why::Despawn); }, Cmd::Damage(h, n) => if let Some(e) = self.resolve(h) { self.damage_ent(sim, e, n); },
            Cmd::Velocity(h, v) => if let Some(x) = self.resolve(h).and_then(|e| sim.ecs.velocities.get_mut(e)) { x.linear = v; }, Cmd::Push(h, v) => if let Some(x) = self.resolve(h).and_then(|e| sim.ecs.velocities.get_mut(e)) { x.linear += v; },
            Cmd::Place(h, p) => { let p = self.arena_clamp(p); if let Some(e) = self.resolve(h) { if let Some(t) = sim.ecs.transforms.get_mut(e) { t.position = p; } if let Some(x) = self.ents.iter_mut().find(|x| x.id == e) { x.hy = p.y; } } }
            Cmd::Walk(h, p, s) => if let Some(e) = self.resolve(h) { if let Some(x) = self.ents.iter_mut().find(|x| x.id == e) { x.order = Some((p, s.clamp(0.0, 30.0))); } }, Cmd::Stop(h) => if let Some(e) = self.resolve(h) { if let Some(x) = self.ents.iter_mut().find(|x| x.id == e) { x.order = Some((Vec3::ZERO, 0.0)); } },
            Cmd::Thunder(k) => sim.lightning = Some((0.0, k.clamp(0.0, 1.5))),
            Cmd::Tag(h, n, on) => if let Some(e) = self.resolve(h) { if let Some(x) = self.ents.iter_mut().find(|x| x.id == e) { x.tags.retain(|t| *t != n); if on && x.tags.len() < 16 { x.tags.push(n.chars().take(40).collect()); } } },
            Cmd::Light(h, k) => if let Some(e) = self.resolve(h) { let c = self.ents.iter().find(|x| x.id == e).and_then(|x| self.p.templates.get(&x.template)).map_or(WARM, lamp_colour); sim.lamps.retain(|l| l.0 != e); if k > 0.0 { sim.lamps.push((e, k.min(10.0), c)); } },
            Cmd::Burn(h, k) => if let Some(e) = self.resolve(h) { sim.fires.retain(|l| l.0 != e); if k > 0.0 { sim.fires.push((e, k.min(6.0))); } },
            Cmd::Puff(p, d, s) => sim.puff(p, d, s.clamp(0.1, 5.0)), Cmd::Splash(p, s) => sim.splash(p, s.clamp(0.1, 8.0)), Cmd::Sink(h) => if let Some(a) = self.resolve(h).and_then(|e| sim.afloat.get_mut(e)) { a.sinking.get_or_insert(0.0); },
            Cmd::Say(h, t, secs) => { let t = self.fmt(sim, &t); if let Some(l) = (if h == 0 { sim.player } else { self.resolve(h) }).and_then(|e| sim.actors.get_mut(e)) { l.features.say(&t, secs); } else { self.banner = Some((t, secs.unwrap_or(3.0))); } }
            Cmd::Mood(h, a, b) => if let Some(l) = (if h == 0 { sim.player } else { self.resolve(h) }).and_then(|e| sim.actors.get_mut(e)) { l.features.mood = [a.clamp(-1.0, 1.0), b.clamp(-1.0, 1.0)]; },
            Cmd::Play(h, n) => if let Some(l) = self.resolve(h).and_then(|e| sim.actors.get_mut(e)) { l.play(&n); }, Cmd::Color(h, c) => if let Some(r) = self.resolve(h).and_then(|e| sim.ecs.renderables.get_mut(e)) { r.color = [c[0], c[1], c[2], r.color[3]]; },
            Cmd::Explode { at, radius, push, damage } => self.explode(sim, at, radius.clamp(0.1, 60.0), push.clamp(0.0, 100.0), damage), Cmd::Message(t, s) => { let t = self.fmt(sim, &t); self.banner = Some((t, s)); } Cmd::Emit(n) => self.queue.push_back(Ev::Named(n)), Cmd::Sound(n) => { sim.telemetry.emit(sim.tick, Channel::Sound, "script", &n); sim.sound_cues.push(n); }
            Cmd::Shake(a) => sim.trauma.add(a, &sim.tuning), Cmd::Hurt(a) => { sim.health = (sim.health - a.max(0.0)).max(0.0); sim.trauma.add(0.3, &sim.tuning); } Cmd::Heal(a) => sim.health = (sim.health + a.max(0.0)).min(MAX_HEALTH),
            Cmd::Teleport(p) => if let Some(t) = sim.player.and_then(|e| sim.ecs.transforms.get_mut(e)) { t.position = p; }, Cmd::PushPlayer(v) => if let Some(x) = sim.player.and_then(|e| sim.ecs.velocities.get_mut(e)) { x.linear += v; },
            Cmd::Win(m) => self.end(sim, Status::Won, &m), Cmd::Lose(m) => self.end(sim, Status::Lost, &m), Cmd::Goto(m, s) => self.goto(sim, &m, &s),
        } }
        let ents = &self.ents; self.handles.retain(|_, e| ents.iter().any(|x| x.id == *e));
    }
    fn ent_pos_id(&self, sim: &Sim, id: EntityId) -> Vec3 { sim.ecs.transforms.get(id).map(|t| t.position).unwrap_or(Vec3::ZERO) }
    /// A blast at `at`. Each step of a chain (one barrel setting off the next) goes through the action budget, so it always ends.
    fn explode(&mut self, sim: &mut Sim, at: Vec3, radius: f32, push: f32, damage: f32) {
        sim.events.push(crate::ai::GameEvent::Blast { at: at.into(), radius, fire: true });
        if let Some(p) = sim.phys.as_mut() { for (e, _) in p.blast(at, radius, push) { if let Some(nv) = p.velocity(e) { if let Some(v) = sim.ecs.velocities.get_mut(e) { v.linear = nv; } } } }
        let hit: Vec<(EntityId, f32)> = self.ents.iter().map(|e| (e.id, 1.0 - self.ent_pos(sim, e).distance(at) / radius)).filter(|(_, f)| *f > 0.0).collect();
        sim.kick_fallen(at, radius, push);
        let was = self.hit_from.replace(at); for (id, f) in hit { self.damage_ent(sim, id, damage * f.sqrt()); } self.hit_from = was;
        let d = sim.player_pos() - at; let f = 1.0 - d.length() / radius; if f > 0.0 { if damage > 0.0 { sim.health = (sim.health - damage * f * 0.5).max(0.0); } if let Some(v) = sim.player.and_then(|p| sim.ecs.velocities.get_mut(p)) { v.linear += (flat(d).normalize_or_zero() + Vec3::Y * 0.5) * push * f * 0.7; } }
    }
    fn run(&mut self, sim: &mut Sim, acts: &[Action], cx: &Cx, depth: u32) {
        if depth > 8 || self.restoring { return; }
        for a in acts {
            if self.budget == 0 { if self.trips == 0 || self.banner.is_none() { self.trips += 1; self.banner = Some(("LOGIC TOO HEAVY - STOPPED THIS FRAME".into(), 3.0)); } return; }
            self.budget -= 1;
            if self.status != Status::Playing && !matches!(a, Action::Message { .. }) { break; }
            match a {
                Action::Set { var, value } => { let v = self.val(sim, value); self.set_var(sim, var, v); }
                Action::Add { var, value } => { let v = self.var(sim, var) + self.val(sim, value); self.set_var(sim, var, v); }
                Action::Random { var, min, max } => { let v = min + (max - min) * self.rnd() as f64; self.set_var(sim, var, v); }
                Action::Spawn { template, pos, count, aim } => {
                    for _ in 0..*count {
                        let at = self.pos_of(sim, pos, cx);
                        let vel = aim.map(|s| flat(sim.player_forward()).normalize_or(Vec3::NEG_Z) * s);
                        self.spawn_template(sim, template, at, vel);
                    }
                }
                Action::Despawn { target } => for id in self.targets(target, cx) { self.remove(sim, id, Why::Despawn); },
                Action::DamagePlayer { amount } => {
                    sim.health = (sim.health - amount).max(0.0);
                    sim.trauma.add(sim.tuning.caught_trauma, &sim.tuning); sim.hitstop.trigger(3);
                    let from = if cx.me.is_some() && cx.me != Some(Who::Player) { cx.me_pos } else { cx.other_pos };
                    let away = flat(sim.player_pos() - from);
                    if away.length_squared() > 1e-4 { sim.knock = Some(away.normalize()); }
                    sim.telemetry.emit(sim.tick, Channel::Sound, "hurt", "hit_sfx"); sim.telemetry.emit(sim.tick, Channel::Ui, "hurt", "health_flash");
                }
                Action::HealPlayer { amount } => sim.health = (sim.health + amount).clamp(0.0, MAX_HEALTH),
                Action::Damage { target, amount } => for id in self.targets(target, cx) { self.damage_ent(sim, id, *amount); },
                Action::Hit { tag, range, amount } => {
                    let pp = sim.player_pos();
                    let best = self.ents.iter().filter(|e| e.tags.iter().any(|t| t == tag)).map(|e| (self.ent_pos(sim, e).distance(pp), e.id)).filter(|(d, _)| *d <= *range)
                        .min_by(|a, b| a.0.total_cmp(&b.0));
                    sim.telemetry.emit(sim.tick, Channel::Motion, "attack", "swing");
                    if let Some((_, id)) = best { self.hit_from = Some(pp); self.damage_ent(sim, id, *amount); self.hit_from = None; if let Some(v) = sim.ecs.velocities.get_mut(id) { let f = sim.ecs.transforms.get(id).map_or(Vec3::ZERO, |t| flat(t.position - pp).normalize_or_zero()); if sim.ecs.colliders.get(id).is_some() { v.linear += f * 3.5 + Vec3::Y * 1.2; } } sim.trauma.add(0.25, &sim.tuning); }
                }
                Action::Explode { pos, radius, push, damage } => { let at = self.pos_of(sim, pos, cx); self.explode(sim, at, *radius, *push, *damage); }
                Action::Push { target, velocity, away } => { let pp = sim.player_pos(); for id in self.targets(target, cx) { let at = self.ent_pos_id(sim, id); let dv = v3(*velocity) + flat(at - pp).normalize_or_zero() * *away; if let Some(v) = sim.ecs.velocities.get_mut(id) { v.linear += dv; } } }
                Action::Win { message } => self.end(sim, Status::Won, message),
                Action::Lose { message } => self.end(sim, Status::Lost, message),
                Action::Goto { machine, state } => self.goto(sim, machine, state),
                Action::Timer { name, seconds } => { self.timers.insert(name.clone(), *seconds); }
                Action::CancelTimer { name } => { self.timers.remove(name); }
                Action::Message { text, seconds } => { let t = self.fmt(sim, text); self.banner = Some((t, *seconds)); }
                Action::Emit { name } => self.queue.push_back(Ev::Named(name.clone())),
                Action::Teleport { to } => {
                    if let Some(p) = sim.player { if let Some(t) = sim.ecs.transforms.get_mut(p) { t.position = v3(*to); } if let Some(v) = sim.ecs.velocities.get_mut(p) { v.linear = Vec3::ZERO; } }
                }
                Action::PushPlayer { velocity } => { if let Some(p) = sim.player { if let Some(v) = sim.ecs.velocities.get_mut(p) { v.linear = v3(*velocity); } } }
                Action::Shake { amount } => sim.trauma.add(*amount, &sim.tuning),
                Action::Animate { trigger } => sim.anim_pending.push(trigger.clone()),
                Action::Cue { channel, name } => if channel == "haptic" { sim.haptic_cues.push(name.clone()); } else if channel == "sound" { sim.sound_cues.push(name.clone()); sim.telemetry.emit(sim.tick, Channel::Sound, "rule", name); } else if let Some(c) = Channel::parse(channel) { sim.telemetry.emit(sim.tick, c, name, name); },
                Action::SetColor { target, color } => for id in self.targets(target, cx) { if let Some(r) = sim.ecs.renderables.get_mut(id) { r.color = *color; } },
                Action::If { cond, then, otherwise } => { if self.cond(sim, cond) { self.run(sim, then, cx, depth + 1) } else { self.run(sim, otherwise, cx, depth + 1) } }
                Action::Repeat { times, actions } => for _ in 0..*times { self.run(sim, actions, cx, depth + 1); },
                Action::OpenShop => { if self.has_shop() { self.shop_open = true; self.shop_sel = 0; self.shop_note.clear(); } }
                Action::ShowRewarded { ad } => self.offer_rewarded(ad),
                Action::ShowInterstitial => self.offer_interstitial(),
            }
        }
    }

    // ---------- rules ----------
    fn rule_ok(&self, sim: &Sim, i: usize) -> bool {
        let r = &self.p.rules[i];
        if self.rule_cd[i] > 0.0 || (r.once && self.rule_done[i]) { return false; }
        if r.state.as_ref().is_some_and(|s| !self.state_is(s)) { return false; }
        r.cond.as_ref().is_none_or(|c| self.cond(sim, c))
    }
    fn fire(&mut self, sim: &mut Sim, i: usize, cx: &Cx) {
        let p = self.p.clone();
        let r = &p.rules[i];
        self.rule_done[i] = true; self.rule_cd[i] = r.cooldown; self.rules_fired[i] += 1;
        self.run(sim, &r.actions, cx, 1);
    }
    fn matches(&self, sel: &str, w: Who, tmpl_tags: Option<(&str, &[String])>) -> bool {
        match (sel, w) { ("player", Who::Player) => true, ("player", _) => false, (_, Who::Player) => false,
            _ => { let Some((tm, tags)) = tmpl_tags else { return false };
                   if let Some(t) = sel.strip_prefix("tag:") { tags.iter().any(|x| x == t) } else if let Some(t) = sel.strip_prefix("template:") { tm == t } else { false } } }
    }
    fn who_info(&self, sim: &Sim, w: Who) -> Option<(Vec3, f32, f32)> {
        match w { Who::Player => Some((sim.player_pos(), sim.car.map_or(0.5, |c| c.radius + 0.45), sim.car.map_or(0.9, |c| c.radius))),
            Who::Ent(i, g) => self.ents.iter().find(|e| e.id.index == i && e.id.generation == g).map(|e| (self.ent_pos(sim, e), e.radius, e.hy.min(1.0).max(0.5))) }
    }
    fn touches(&self, sim: &Sim, a: Who, b: Who) -> Option<(Vec3, Vec3)> {
        let ((pa, ra, ha), (pb, rb, hb)) = (self.who_info(sim, a)?, self.who_info(sim, b)?);
        let d = flat(pa - pb).length();
        (d < ra + rb && (pa.y - pb.y).abs() < ha + hb + 0.6).then_some((pa, pb))
    }
    fn all_who(&self, sel: &str) -> Vec<Who> {
        if sel == "player" { return vec![Who::Player]; }
        self.ents.iter().filter(|e| self.matches(sel, who(e.id), Some((&e.template, &e.tags)))).map(|e| who(e.id)).collect()
    }

    fn handle(&mut self, sim: &mut Sim, ev: Ev) {
        let p = self.p.clone();
        match ev {
            Ev::Named(n) => {
                self.script_call(sim, "on_event", vec![n.clone().into()]);
                for i in 0..p.rules.len() { if matches!(&p.rules[i].when, Trigger::Event { name } if *name == n) && self.rule_ok(sim, i) { self.fire(sim, i, &Cx::default()); } }
                let mut moves = vec![];
                for (mn, (cur, _)) in &self.machines { if let Some(s) = p.machines.get(mn).and_then(|m| m.states.get(cur)) {
                    if let Some(t) = s.transitions.iter().find(|t| t.event == n && t.cond.as_ref().is_none_or(|c| self.cond(sim, c))) { moves.push((mn.clone(), t.to.clone())); } } }
                for (m, s) in moves { self.goto(sim, &m, &s); }
            }
            Ev::Enter(m, s) => for i in 0..p.rules.len() { if matches!(&p.rules[i].when, Trigger::Enter { machine, state } if *machine == m && *state == s) && self.rule_ok(sim, i) { self.fire(sim, i, &Cx::default()); } },
            Ev::Removed(tag, pos) => { self.script_call(sim, "on_death", vec![tag.clone().into(), rhai::Dynamic::from(pos)]); for i in 0..p.rules.len() { if matches!(&p.rules[i].when, Trigger::Removed { tag: t } if *t == tag) && self.rule_ok(sim, i) { self.fire(sim, i, &Cx { me_pos: pos, ..Default::default() }); } } }
        }
    }

    // ---------- the per-tick step ----------
    pub fn step(&mut self, sim: &mut Sim, dt: f32, from: usize) {
        let expired = self.banner.as_mut().map(|b| { b.1 -= dt; b.1 <= 0.0 }).unwrap_or(false);
        if expired { self.banner = None; }
        if self.status != Status::Playing { sim.input.move_input = Vec2::ZERO; sim.pending_actions.clear(); return; }
        for c in self.ad_cd.values_mut() { *c = (*c - dt).max(0.0); }
        self.since_ad += dt;
        if self.shop_open { sim.input.move_input = Vec2::ZERO; sim.pending_actions.clear(); return; }
        self.elapsed += dt; self.budget = ACTION_BUDGET;
        let p = self.p.clone();
        for c in &mut self.rule_cd { *c = (*c - dt).max(0.0); }
        if !self.started {
            self.started = true;
            for (mn, m) in &p.machines { self.machines.insert(mn.clone(), (m.initial.clone(), 0.0)); }
            for (mn, m) in &p.machines { self.run(sim, &m.states[&m.initial].on_enter, &Cx::default(), 1); self.queue.push_back(Ev::Enter(mn.clone(), m.initial.clone())); }
            for i in 0..p.rules.len() { if matches!(p.rules[i].when, Trigger::Start) && self.rule_ok(sim, i) { self.fire(sim, i, &Cx::default()); } }
        }
        if sim.events.get(from..).is_some_and(|e| e.iter().any(|e| matches!(e, GameEvent::Jumped))) { self.queue.push_back(Ev::Named("jump".into())); }
        if sim.events.get(from..).is_some_and(|e| e.iter().any(|e| matches!(e, GameEvent::Dashed))) { self.queue.push_back(Ev::Named("dash".into())); }
        for a in std::mem::take(&mut sim.pending_actions) { match a.as_str() { "action" => sim.pending_cut = true, "action2" => sim.pending_roll = true, _ => {} } self.queue.push_back(Ev::Named(a)); }
        self.step_fights(sim, dt);

        self.move_ents(sim, dt);

        // Timers.
        let mut fired = vec![];
        for (n, t) in self.timers.iter_mut() { *t -= dt; if *t <= 0.0 { fired.push(n.clone()); } }
        for n in &fired { self.timers.remove(n); }
        for n in fired { for i in 0..p.rules.len() { if matches!(&p.rules[i].when, Trigger::Timer { name } if *name == n) && self.rule_ok(sim, i) { self.fire(sim, i, &Cx::default()); } } }
        // Repeating rules.
        for i in 0..p.rules.len() { if let Trigger::Every { seconds } = p.rules[i].when {
            self.every_acc[i] += dt;
            if self.every_acc[i] >= seconds { self.every_acc[i] -= seconds; if self.every_acc[i] > seconds { self.every_acc[i] = 0.0; } if self.rule_ok(sim, i) { self.fire(sim, i, &Cx::default()); } }
        } }
        // State machines.
        let mut moves = vec![];
        for (mn, (cur, t)) in self.machines.iter_mut() { *t += dt;
            if let Some(a) = p.machines.get(mn).and_then(|m| m.states.get(cur)).and_then(|s| s.after.as_ref()) { if *t >= a.seconds { moves.push((mn.clone(), a.to.clone())); } } }
        for (m, s) in moves { self.goto(sim, &m, &s); }
        // Spawners.
        for (i, sp) in p.spawners.iter().enumerate() {
            self.spawn_acc[i] += dt;
            while self.spawn_acc[i] >= sp.every {
                self.spawn_acc[i] -= sp.every;
                if sp.total.is_some_and(|t| self.spawn_total[i] >= t) { continue; }
                if sp.state.as_ref().is_some_and(|s| !self.state_is(s)) || sp.cond.as_ref().is_some_and(|c| !self.cond(sim, c)) { continue; }
                if self.ents.iter().filter(|e| e.template == sp.template).count() >= sp.max_alive as usize { continue; }
                let pp = sim.player_pos();
                let mut at = Vec3::ZERO;
                for _ in 0..8 { at = Vec3::new(self.between(sp.min[0], sp.max[0]), self.between(sp.min[1], sp.max[1]), self.between(sp.min[2], sp.max[2])); if let Some(r) = sp.near_player { let r = r.clamp(2.0, 60.0); at.x = pp.x + self.between(-r, r); at.z = pp.z + self.between(-r, r); } if flat(at - pp).length() >= sp.avoid_player { break; } }
                if self.spawn_template(sim, &sp.template, self.arena_clamp(at), None).is_some() { self.spawn_total[i] += 1; }
            }
        }
        self.detect_touches(sim);
        if self.script.is_some() { if !self.script_started { self.script_started = true; self.script_call(sim, "start", vec![]); } self.script_call(sim, "tick", vec![(dt as f64).into()]); }
        // Edge-triggered conditions.
        for i in 0..p.rules.len() { if let Trigger::Becomes { cond } = &p.rules[i].when {
            let now = self.cond(sim, cond); let was = self.becomes_prev[i]; self.becomes_prev[i] = now;
            if now && !was && self.rule_ok(sim, i) { self.fire(sim, i, &Cx::default()); }
        } }
        let mut guard = 0;
        while let Some(ev) = self.queue.pop_front() { guard += 1; if guard > 96 { self.queue.clear(); break; } self.handle(sim, ev); }
        // Ending the game.
        if self.status == Status::Playing {
            if p.win_when.as_ref().is_some_and(|c| self.cond(sim, c)) { self.end(sim, Status::Won, ""); }
            else if sim.health <= 0.0 { if let Some(pl) = sim.player { let from = sim.player_pos() + sim.player_forward(); sim.fall(pl, from, 3.0); } self.end(sim, Status::Lost, ""); }
            else if p.lose_when.as_ref().is_some_and(|c| self.cond(sim, c)) { self.end(sim, Status::Lost, ""); }
            else if p.time_limit.is_some_and(|t| self.elapsed >= t) { self.end(sim, Status::Lost, "TIME UP"); }
        }
    }

    fn detect_touches(&mut self, sim: &mut Sim) {
        let p = self.p.clone();
        let mut now: BTreeSet<(usize, Who, Who)> = BTreeSet::new();
        let mut begin: Vec<(usize, Who, Who, Vec3, Vec3)> = vec![];
        let mut note = |key: (usize, Who, Who), pts: (Vec3, Vec3), prev: &BTreeSet<(usize, Who, Who)>, now: &mut BTreeSet<(usize, Who, Who)>, begin: &mut Vec<(usize, Who, Who, Vec3, Vec3)>| {
            now.insert(key); if !prev.contains(&key) { begin.push((key.0, key.1, key.2, pts.0, pts.1)); } };
        for (i, r) in p.rules.iter().enumerate() { if let Trigger::Touch { a, b } = &r.when {
            for wa in self.all_who(a) { for wb in self.all_who(b) { if wa == wb { continue; }
                if let Some(pts) = self.touches(sim, wa, wb) { note((i, wa, wb), pts, &self.touching, &mut now, &mut begin); } } }
        } }
        let tmpl_idx = p.rules.len();
        for e in &self.ents { if p.templates.get(&e.template).is_some_and(|t| !t.on_touch.is_empty()) {
            if let Some(pts) = self.touches(sim, who(e.id), Who::Player) { note((tmpl_idx, who(e.id), Who::Player), pts, &self.touching, &mut now, &mut begin); } } }
        let hears = self.script.as_ref().is_some_and(|s| s.wants("on_touch"));
        if hears { for e in &self.ents { if let Some(pts) = self.touches(sim, who(e.id), Who::Player) { note((tmpl_idx + 1, who(e.id), Who::Player), pts, &self.touching, &mut now, &mut begin); } } }
        self.touching = now;
        for (i, a, b, pa, pb) in begin {
            if i == tmpl_idx + 1 { let Who::Ent(ix, g) = a else { continue }; let Some(e) = self.ents.iter().find(|e| e.id.index == ix && e.id.generation == g) else { continue }; let tag = e.tags.first().cloned().unwrap_or(e.template.clone());
                let h = self.handles.iter().find(|(_, x)| **x == e.id).map_or(((g as i64) << 32 | ix as i64) + 1, |(h, _)| *h); self.script_call(sim, "on_touch", vec![tag.into(), h.into()]); continue; }
            let cx = Cx { me: Some(a), other: Some(b), me_pos: pa, other_pos: pb };
            if i == tmpl_idx {
                let Who::Ent(ix, g) = a else { continue };
                let Some(tn) = self.ents.iter().find(|e| e.id.index == ix && e.id.generation == g).map(|e| e.template.clone()) else { continue };
                if let Some(t) = p.templates.get(&tn) { self.run(sim, &t.on_touch, &cx, 1); }
            } else if self.rule_ok(sim, i) { self.fire(sim, i, &cx); }
        }
    }

    fn move_ents(&mut self, sim: &mut Sim, dt: f32) {
        let p = self.p.clone();
        let [hx, hz] = p.world.half;
        let pp = sim.player_pos();
        // Things built to break do so when something strikes them hard enough, or when they strike something.
        let struck: Vec<(EntityId, f32, Vec3)> = sim.phys.as_ref().map_or(vec![], |w| w.impacts.iter().flat_map(|i| [Some((i.who, i.speed, i.at)), i.hit.map(|h| (h, i.speed * (i.mass / 20.0).clamp(0.2, 1.5), i.at))]).flatten()
            .filter(|(e, s, _)| w.spec(*e).and_then(|b| b.breaks.as_ref()).and_then(|b| b.at_speed).is_some_and(|a| *s >= a)).collect());
        for (id, _, at) in struck { let was = self.hit_from.replace(at); self.remove(sim, id, Why::Death); self.hit_from = was; }
        let mut expire: Vec<EntityId> = vec![];
        for k in 0..self.ents.len() {
            let (id, tname) = (self.ents[k].id, self.ents[k].template.clone());
            let Some(t) = p.templates.get(&tname) else { continue };
            self.ents[k].age += dt; if sim.parked(id) { continue; }
            if self.ents[k].life.is_some_and(|l| self.ents[k].age >= l) { expire.push(id); continue; }
            if let Some(th) = &t.throws {
                self.ents[k].throw_t -= dt;
                if self.ents[k].throw_t <= 0.0 {
                    let from = sim.ecs.transforms.get(id).map(|t| t.position + Vec3::new(0.0, 1.3, 0.0));
                    if let Some(from) = from { if flat(pp - from).length() < th.range {
                        let pv = sim.player.and_then(|p| sim.ecs.velocities.get(p)).map(|v| v.linear).unwrap_or(Vec3::ZERO);
                        let mut aim = pp + Vec3::new(0.0, 0.6, 0.0);
                        for _ in 0..2 { let tt = (aim - from).length() / th.speed; aim = pp + Vec3::new(pv.x, 0.0, pv.z) * tt + Vec3::new(0.0, 0.6, 0.0); }
                        let mut vel = (aim - from).normalize_or_zero() * th.speed;
                        let ang = (self.rnd() - 0.5) * 2.0 * th.spread.clamp(0.0, 0.6); vel = Quat::from_rotation_y(ang) * vel;
                        self.spawn_template(sim, &th.template, from, Some(vel));
                        self.ents[k].throw_t = th.every * (0.8 + self.rnd() * 0.4);
                    } else { self.ents[k].throw_t = 0.3; } }
                }
            }
            if !self.ents[k].moves { continue; }
            let Some(pos) = sim.ecs.transforms.get(id).map(|t| t.position) else { continue };
            let (home_y, age) = (self.ents[k].hy, self.ents[k].age);
            let to = |from: Vec3, goal: Vec3, s: f32| { let d = flat(goal - from); if d.length() < 0.05 { Vec3::ZERO } else { d.normalize() * s } };
            let mut vel = Vec3::ZERO; let mut keep_y = true; let mut set_pos: Option<Vec3> = None;
            match &t.behavior {
                Behavior::Static => {}
                Behavior::Patrol { points, speed } => {
                    let wp = self.ents[k].wp % points.len(); let g = v3(points[wp]);
                    if flat(g - pos).length() < 0.4 { self.ents[k].wp = (wp + 1) % points.len(); }
                    vel = to(pos, g, *speed);
                }
                Behavior::Chase { speed, sight, patrol } => {
                    if flat(pp - pos).length() < *sight { vel = to(pos, pp, *speed); }
                    else if patrol.len() >= 2 { let wp = self.ents[k].wp % patrol.len(); let g = v3(patrol[wp]); if flat(g - pos).length() < 0.4 { self.ents[k].wp = (wp + 1) % patrol.len(); } vel = to(pos, g, *speed * 0.6); }
                }
                Behavior::Wander { speed, radius } => {
                    self.ents[k].regoal -= dt;
                    if self.ents[k].regoal <= 0.0 || flat(self.ents[k].goal - pos).length() < 0.4 {
                        let h = self.ents[k].home; let (a, d) = (self.rnd() * std::f32::consts::TAU, self.rnd() * radius);
                        self.ents[k].goal = Vec3::new(h.x + a.cos() * d, h.y, h.z + a.sin() * d); self.ents[k].regoal = 2.0 + self.rnd() * 3.0;
                    }
                    vel = to(pos, self.ents[k].goal, *speed);
                }
                Behavior::Flee { speed, sight } => { let d = flat(pos - pp); if d.length() < *sight { vel = d.normalize_or(Vec3::X) * *speed; } }
                Behavior::Projectile { .. } => { vel = self.ents[k].vel; keep_y = false; if pos.x.abs() > hx - 0.6 || pos.z.abs() > hz - 0.6 { expire.push(id); } }
                Behavior::Orbit { center, radius, speed } => {
                    let ph = self.ents[k].phase + speed / radius.max(0.1) * dt; self.ents[k].phase = ph;
                    set_pos = Some(v3(*center) + Vec3::new(ph.cos() * radius, 0.0, ph.sin() * radius));
                }
                Behavior::Fall { speed } => { vel = Vec3::new(0.0, -*speed, 0.0); keep_y = false; if pos.y <= t.size[1].max(0.3) + if p.world.open { ground(pos) } else { 0.0 } { expire.push(id); } }
            }
            if let Some(v) = self.ents[k].steer { vel = v; }
            if let Some((g, s)) = self.ents[k].order { vel = if flat(g - pos).length() < 0.15 { Vec3::ZERO } else { to(pos, g, s) }; keep_y = true; set_pos = None; }
            if let Some(v) = sim.ecs.velocities.get_mut(id) { v.linear = vel; }
            if let Some(tr) = sim.ecs.transforms.get_mut(id) {
                if let Some(sp) = set_pos { tr.position = sp; }
                if keep_y && sim.afloat.get(id).is_none() { tr.position.y = if p.world.open { ground(tr.position) } else { 0.0 } + home_y + if t.bob != 0.0 { (age * 3.0 + self.ents[k].phase).sin() * t.bob } else { 0.0 }; }
                tr.position.x = tr.position.x.clamp(-hx + 0.5, hx - 0.5); tr.position.z = tr.position.z.clamp(-hz + 0.5, hz - 0.5);
                if vel.length_squared() > 0.01 && !matches!(t.behavior, Behavior::Fall { .. }) { let ang = (-vel.x).atan2(-vel.z); tr.rotation = Quat::from_rotation_y(ang); }
            }
        }
        expire.sort_by_key(|e| (e.index, e.generation)); expire.dedup();
        for id in expire { self.remove(sim, id, Why::Expire); }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct SwapReport { pub kept: usize, pub spawned: usize, pub removed: usize, pub rules: usize }

impl GameRuntime {
    /// Show a banner for a few seconds (used for reload errors).
    pub fn notice(&mut self, text: &str, seconds: f32) { self.banner = Some((text.to_string(), seconds)); }

    /// Swap in an edited project while the game runs. Variables, the current state of every machine, rule cooldowns,
    /// elapsed time and every surviving thing keep their state; templates, rules, spawners, HUD and strings update
    /// immediately; new objects appear and deleted ones disappear. Changing the arena itself needs a restart.
    pub fn hot_swap(&mut self, sim: &mut Sim, new: Project) -> Result<SwapReport, String> {
        let old = self.p.clone();
        let world = |p: &Project| serde_json::to_string(&(p.world.half, p.world.walls, &p.world.obstacles, &p.world.houses)).unwrap_or_default();
        if world(&old) != world(&new) { return Err("the arena (size, walls or obstacles) changed: restart to apply".into()); }
        let mut rep = SwapReport::default();
        // rule runtime state follows the rule's id (or its position when it has none)
        let key = |p: &Project, i: usize| p.rules[i].id.clone().unwrap_or_else(|| format!("#{i}"));
        let old_state: BTreeMap<String, (f32, bool, f32, bool, u32)> = (0..old.rules.len()).map(|i| (key(&old, i), (self.rule_cd[i], self.rule_done[i], self.every_acc[i], self.becomes_prev[i], self.rules_fired[i]))).collect();
        let n = new.rules.len();
        self.rule_cd = vec![0.0; n]; self.rule_done = vec![false; n]; self.every_acc = vec![0.0; n]; self.becomes_prev = vec![false; n]; self.rules_fired = vec![0; n];
        for i in 0..n { if let Some((a, b, c, d, e)) = old_state.get(&key(&new, i)) { self.rule_cd[i] = *a; self.rule_done[i] = *b; self.every_acc[i] = *c; self.becomes_prev[i] = *d; self.rules_fired[i] = *e; } }
        rep.rules = n;
        let (oa, ot) = (std::mem::take(&mut self.spawn_acc), std::mem::take(&mut self.spawn_total));
        self.spawn_acc = vec![0.0; new.spawners.len()]; self.spawn_total = vec![0; new.spawners.len()];
        for (i, sp) in new.spawners.iter().enumerate() { if old.spawners.get(i).is_some_and(|o| o.template == sp.template) { self.spawn_acc[i] = oa[i]; self.spawn_total[i] = ot[i]; } }
        // variables: keep current values of names that still exist, add new ones, drop removed ones
        let cur = std::mem::take(&mut self.vars);
        self.vars = new.vars.iter().map(|(k, v)| (k.clone(), cur.get(k).copied().unwrap_or(*v))).collect();
        // machines keep their current state when it still exists
        let cur_m = std::mem::take(&mut self.machines);
        let old_objects = old.objects.clone();
        let new = Rc::new(new); self.p = new.clone();
        let mut fresh = vec![];
        for (mn, m) in &new.machines { match cur_m.get(mn) { Some((st, t)) if m.states.contains_key(st) => { self.machines.insert(mn.clone(), (st.clone(), *t)); } _ => fresh.push(mn.clone()) } }
        for mn in fresh { let m = &new.machines[&mn]; self.machines.insert(mn.clone(), (m.initial.clone(), 0.0)); self.run(sim, &m.states[&m.initial].on_enter, &Cx::default(), 1); }
        // live things
        sim.gravity = new.world.gravity;
        if let Some(pl) = sim.player { if let Some(pc) = sim.ecs.players.get_mut(pl) { pc.move_speed = new.player.speed; pc.jump_speed = new.player.jump; } }
        let gone: Vec<EntityId> = self.ents.iter().filter(|e| !new.templates.contains_key(&e.template)).map(|e| e.id).collect();
        for id in gone { self.remove(sim, id, Why::Despawn); rep.removed += 1; }
        for e in &mut self.ents {
            let t = &new.templates[&e.template];
            e.tags = t.tags.clone(); e.life = t.lifetime; e.health = match (e.health, t.health) { (Some(h), Some(m)) => Some(h.min(m)), (None, Some(m)) => Some(m), _ => None };
            let (shape, size) = dims(&new, t);
            e.radius = match shape { Shape::Sphere => size[0], Shape::Box => size[0].max(size[2]) } + t.reach.unwrap_or(0.3);
            if let Some(tr) = sim.ecs.transforms.get_mut(e.id) { tr.scale = match shape { Shape::Sphere => Vec3::splat(size[0] * 2.0), Shape::Box => v3(size) * 2.0 }; }
            dress(sim, e.id, &new, t);
            if let Some(c) = sim.ecs.colliders.get_mut(e.id) { *c = match shape { Shape::Sphere => Collider::Sphere { radius: size[0] }, Shape::Box => Collider::Aabb { half_extents: v3(size) } }; }
            if let Some(v) = sim.ecs.velocities.get_mut(e.id) { v.angular.y = t.spin; }
            rep.kept += 1;
        }
        // objects: spawn the new placements, remove the deleted ones (multiset diff by content)
        let ser = |o: &Placement| serde_json::to_string(o).unwrap_or_default();
        let mut remaining: Vec<String> = old_objects.iter().map(ser).collect();
        let mut added = vec![];
        for o in &new.objects { let s = ser(o); if let Some(i) = remaining.iter().position(|x| *x == s) { remaining.remove(i); } else { added.push(o.clone()); } }
        for s in remaining { let Some(o) = old_objects.iter().find(|o| ser(o) == s) else { continue };
            for k in 0..o.count { let at = v3(o.at) + Vec3::X * (o.spacing * k as f32);
                let near = self.ents.iter().filter(|e| e.template == o.template).map(|e| (self.ent_pos(sim, e).distance(at), e.id)).min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((d, id)) = near { if d < 4.0 { self.remove(sim, id, Why::Despawn); rep.removed += 1; } } } }
        for o in added { for k in 0..o.count { let at = v3(o.at) + Vec3::X * (o.spacing * k as f32); if self.place(sim, &o, at).is_some() { rep.spawned += 1; } } }
        Ok(rep)
    }
}

/// Build a playable Sim from a validated project.
pub fn instantiate(p: Project) -> Sim {
    let mut s = Sim::empty();
    s.gravity = p.world.gravity;
    let [hx, hz] = p.world.half;
    crate::stage::open_world(&p); s.open = p.world.open.then_some([hx, hz]); s.fence = (!p.world.walls && !p.world.open).then_some([hx - 0.5, hz - 0.5]);
    let slab = s.spawn_box(Vec3::new(0.0, if p.world.open { -900.0 } else { -0.5 }, 0.0), Vec3::new(hx, 0.5, hz), BodyType::Static, [0.36, 0.62, 0.32, 1.0]);
    { let r = s.ecs.renderables.get_mut(slab).unwrap(); r.material_id = crate::terrain::TERRAIN_MATERIAL; r.color = [1.0; 4]; }
    if p.world.walls && !p.world.open {
        for (c, h) in [(Vec3::new(0.0, 1.0, -hz), Vec3::new(hx, 1.0, 0.5)), (Vec3::new(0.0, 1.0, hz), Vec3::new(hx, 1.0, 0.5)),
                       (Vec3::new(-hx, 1.0, 0.0), Vec3::new(0.5, 1.0, hz)), (Vec3::new(hx, 1.0, 0.0), Vec3::new(0.5, 1.0, hz))] { s.spawn_box(c, h, BodyType::Static, [0.85, 0.78, 0.62, 1.0]); }
    }
    for o in &p.world.obstacles { s.spawn_box(v3(o.at) + Vec3::Y * if p.world.open { ground(v3(o.at)) } else { 0.0 }, v3(o.half), BodyType::Static, o.color); }
    for b in crate::building::pieces(&p) { let e = s.spawn_box(b.at, b.half, BodyType::Static, b.color); if let Some(r) = s.ecs.renderables.get_mut(e) { r.material_id = b.surface.material(); } if !b.solid { s.ecs.colliders.remove(e); s.ecs.bodies.remove(e); } }
    for (y, r) in crate::roof::things(&p) { let e = s.spawn_box(Vec3::Y * y, Vec3::splat(0.5), BodyType::Static, r.color); s.ecs.colliders.remove(e); s.ecs.bodies.remove(e); s.ecs.renderables.insert(e, r); }
    let st = p.player.start;
    let pl = s.spawn_box(Vec3::new(st[0], st[1].max(0.0) + 0.95 + if p.world.open { ground(v3(st)) } else { 0.0 }, st[2]), { let r = if p.player.character.is_some() { 0.3 } else { 0.4 }; Vec3::new(r, 0.9, r) }, BodyType::dynamic(70.0, 0.0, 0.0), [0.2, 0.45, 0.95, 1.0]);
    s.ecs.players.insert(pl, PlayerController { move_speed: p.player.speed, jump_speed: p.player.jump });
    s.anim = p.animation.as_ref().and_then(|a| crate::animdata::build(a).ok());
    s.moves = crate::sim::Moves { air_jumps: p.player.air_jumps, dash_speed: p.player.dash.map_or(0.0, |d| d.speed), dash_secs: p.player.dash.map_or(0.0, |d| d.secs), dash_cooldown: p.player.dash.map_or(0.0, |d| d.cooldown),
        lock: crate::perspective::resolve(&p.player.camera).lock, lock_at: match crate::perspective::resolve(&p.player.camera).lock { crate::perspective::LockAxis::Z => st[2], crate::perspective::LockAxis::X => st[0], crate::perspective::LockAxis::None => 0.0 }, ..Default::default() };
    s.ecs.renderables.insert(pl, Renderable { mesh_id: 3, material_id: 3, color: [0.23, 0.55, 0.96, 1.0] });
    s.rigs.insert(pl, crate::animation::Rig::humanoid());
    s.player = Some(pl);
    if let Some(l) = p.player.character.as_deref().and_then(|n| live(n, 0.9, 0)) { s.actors.insert(pl, l); }
    if let Some(f) = &p.player.fight { crate::combat::arm(&mut s, pl, f); }
    if let Some((n, l)) = p.player.holds.as_ref().zip(s.actors.get_mut(pl)) { let (h, k) = crate::prop::load(n).map_or((0.5, 1.0), |q| (q.hi.y, 0.46 / q.size().y)); l.gear = vec![crate::actormotion::Gear { prop: n.clone(), hand: 1, scale: k, grip: h * 0.97, spin: 0.0, shield: false, hang: true }]; s.lamps.push((pl, 0.70, WARM)); }
    if let (Some(c), true) = (&p.player.cape, s.actors.get(pl).is_some()) { let mut c = c.clone(); c.kind = crate::gamecloth::Kind::Cape; let at = s.ecs.transforms.get(pl).map_or(Vec3::ZERO, |t| t.position) + Vec3::Y * 0.55; s.hang(pl, c, at); }
    s.health = p.player.health;
    if let Some(v) = &p.player.vehicle { s.make_car(v); }
    let mut rt = GameRuntime::new(p);
    rt.populate(&mut s);
    s.game = Some(Box::new(rt));
    let focus = s.player_pos(); s.streamer.update(focus);
    s
}

/// Parse, validate and instantiate in one go.
pub fn load(text: &str) -> Result<(Sim, Project, Vec<Issue>), Vec<Issue>> {
    let (p, warn) = Project::from_json(text)?;
    Ok((instantiate(p.clone()), p, warn))
}

#[derive(Clone, Debug, Serialize)]
pub struct Report { pub outcome: &'static str, pub seconds: f32, pub score: u32, pub health: f32, pub vars: BTreeMap<String, f64>, pub peak_entities: usize,
    pub rules_never_fired: Vec<String>, pub rules_fired: u32, pub message: String }


#[derive(Clone, Debug, Serialize)]
pub struct ShopReport { pub ok: bool, pub items_tested: usize, pub ads_tested: usize, pub problems: Vec<String> }

/// Exercises a game's shop and ads against a simulated host: every sale and reward must change the game, a refused payment must change nothing,
/// a one-time item can't be bought twice, a rewarded ad respects its cooldown, and interstitials respect their minimum gap.
pub fn shop_test(p: &Project) -> ShopReport {
    use crate::monetize::{HostEvent, HostMsg, SimHost};
    let mut problems = vec![];
    let Some(m) = p.monetization.clone() else { return ShopReport { ok: false, items_tested: 0, ads_tested: 0, problems: vec!["the game has no monetization block".into()] } };
    let mut s = instantiate(p.clone());
    for _ in 0..30 { s.step(); }
    s.health = 30.0;
    let snap = |s: &Sim| { let g = s.game.as_ref().unwrap(); (s.health.round() as i64, s.score as i64, g.vars.iter().filter(|(k, _)| !k.starts_with("owned_")).map(|(k, v)| (k.clone(), *v)).collect::<BTreeMap<_, _>>()) };
    let drive = |s: &mut Sim, host: &mut SimHost| { let mut g = s.game.take().unwrap(); let msgs = g.drain_outbox(); let evs = host.answer(msgs); for e in evs { g.host_event(s, e); } s.game = Some(g); };
    for it in &m.shop {
        let mut declined = SimHost::new(false);
        let before = snap(&s);
        s.game.as_mut().unwrap().buy(&it.id); drive(&mut s, &mut declined);
        if snap(&s) != before || s.game.as_ref().unwrap().owned(&it.id) != 0 { problems.push(format!("'{}': a refused payment still changed the game", it.id)); }
        let mut host = SimHost::new(true);
        s.health = 30.0; let before = snap(&s);
        s.game.as_mut().unwrap().buy(&it.id); drive(&mut s, &mut host);
        if !host.log.iter().any(|x| matches!(x, HostMsg::Buy { item } if *item == it.id)) { problems.push(format!("'{}': buying did not ask the host to charge", it.id)); }
        if snap(&s) == before { problems.push(format!("'{}': a confirmed purchase changed nothing (health, score and variables are identical)", it.id)); }
        if s.game.as_ref().unwrap().owned(&it.id) != 1 { problems.push(format!("'{}': ownership was not recorded", it.id)); }
        // A host answering for something we never asked about must be ignored.
        let b = snap(&s); { let mut g = s.game.take().unwrap(); g.host_event(&mut s, HostEvent::Purchased { item: it.id.clone() }); s.game = Some(g); }
        if snap(&s) != b || s.game.as_ref().unwrap().owned(&it.id) != 1 { problems.push(format!("'{}': an unrequested purchase confirmation was accepted", it.id)); }
        if it.kind == crate::monetize::ItemKind::Once { s.game.as_mut().unwrap().buy(&it.id); if !s.game.as_mut().unwrap().drain_outbox().is_empty() { problems.push(format!("'{}': a one-time item can be bought twice", it.id)); } }
        for _ in 0..30 { s.step(); }
    }
    for r in &m.rewarded {
        let mut host = SimHost::new(false); s.health = 30.0; let before = snap(&s);
        s.game.as_mut().unwrap().offer_rewarded(&r.id); drive(&mut s, &mut host);
        if snap(&s) != before { problems.push(format!("ad '{}': a skipped ad still paid the reward", r.id)); }
        let mut host = SimHost::new(true); let before = snap(&s);
        s.game.as_mut().unwrap().offer_rewarded(&r.id); drive(&mut s, &mut host);
        if snap(&s) == before { problems.push(format!("ad '{}': a finished ad changed nothing", r.id)); }
        s.game.as_mut().unwrap().offer_rewarded(&r.id);
        if !s.game.as_mut().unwrap().drain_outbox().is_empty() { problems.push(format!("ad '{}': can be replayed instantly (cooldown ignored)", r.id)); }
    }
    if m.interstitial.is_some() {
        let g = s.game.as_mut().unwrap(); g.offer_interstitial(); g.offer_interstitial();
        let n = g.drain_outbox().iter().filter(|x| matches!(x, HostMsg::Ad { kind, .. } if kind == "interstitial")).count();
        if n != 1 { problems.push(format!("interstitial: expected exactly 1 request inside min_gap, got {n}")); }
    }
    ShopReport { ok: problems.is_empty(), items_tested: m.shop.len(), ads_tested: m.rewarded.len() + m.interstitial.is_some() as usize, problems }
}

/// Let the built-in bot play the game headlessly. A game that `bot` can win is provably winnable.
/// The built-in autoplayer: seeks, fights and avoids what the game's `bot` block says, one tick at a time.
/// Walls that people walk around: ground-level obstacles only (raised platforms are jumped onto, not avoided).
pub(crate) fn walkable(p: &Project) -> crate::nav::NavGrid {
   let (hx, hz) = (p.world.half[0].ceil() as i32, p.world.half[1].ceil() as i32);
            let fine = if p.world.houses.is_empty() { 1 } else { 4 }; let mut g = crate::nav::NavGrid::new(hx * 2 * fine, hz * 2 * fine, 1.0 / fine as f32, Vec2::new(-(hx as f32), -(hz as f32)));
            for b in crate::building::pieces(p) { let floor = b.half.y < 0.2 && b.half.x.min(b.half.z) > 0.5; if b.solid && !floor && b.at.y - b.half.y < 1.5 + if p.world.open { ground(b.at) } else { 0.0 } { g.add_box(b.at, b.half, 0.36); } }
            for o in &p.world.obstacles { if o.at[1] - o.half[2 - 1] < 1.2 { g.add_box(v3(o.at), v3(o.half), 0.5); } }
            // Solid things the game placed: buildings, benches, parked cars. Kerbs and roads (under knee height) are walked over.
            for o in &p.objects { let Some(t) = p.templates.get(&o.template) else { continue }; let h = v3(o.turned(dims(p, t).1)); if t.physics.is_none() || h.y * 2.0 < 0.5 || !matches!(t.behavior, Behavior::Static) { continue; } for k in 0..o.count { g.add_box(v3(o.at) + Vec3::new(o.spacing * k as f32, h.y, 0.0), h, if p.world.houses.is_empty() { 0.55 } else { 0.36 }); } } g
}
pub struct Bot { nav: crate::nav::NavGrid, bot: crate::game::BotSpec, n: u64 }
impl Bot {
    pub fn new(p: &Project) -> Self { Self { nav: walkable(p), bot: p.bot.clone().unwrap_or_default(), n: 0 } }
    /// Sets this tick's input; the caller then steps the sim.
    pub fn drive(&mut self, s: &mut Sim) {
        let pos = s.player_pos();
        let n = self.n; self.n += 1; let bot = &self.bot; let Some(g) = s.game.as_ref() else { return };
        let nearest = |tags: &[String]| -> Option<(f32, Vec3)> { tags.iter().filter_map(|t| g.positions(s, t).into_iter().map(|q| (flat(q - pos).length(), q)).min_by(|a, b| a.0.total_cmp(&b.0))).next() };
        let mut target: Option<Vec3> = None; let mut press = false;
        if let Some((d, q)) = nearest(&bot.fight) { if d < 14.0 || s.car.is_some() { target = Some(q); press = d < 2.4; } }
        if target.is_none() { for t in &bot.seek { if let Some((_, q)) = nearest(std::slice::from_ref(t)) { target = Some(q); break; } } }
        if target.is_none() { target = bot.goal.map(v3); }
        if target.is_none() && s.car.is_some() { target = Some(Vec3::new(0.0, pos.y, 0.0)); }
        if s.car.is_none() { if let Some(q) = target { if let Some(path) = self.nav.path(self.nav.beside(Vec2::new(pos.x, pos.z), 1.0), self.nav.beside(Vec2::new(q.x, q.z), 1.8)) { if let Some(w) = path.iter().find(|w| (**w - Vec2::new(pos.x, pos.z)).length() > self.nav.cell * 1.2) { target = Some(Vec3::new(w.x, q.y, w.y)); } } } }
        let mut dir = target.map(|q| { let d = flat(q - pos); if d.length() > 0.3 { d.normalize() } else { Vec3::ZERO } }).unwrap_or(Vec3::ZERO);
        for t in &bot.avoid { for q in g.positions(s, t) { let a = flat(pos - q); let d = a.length(); let r = if s.car.is_some() { 9.0 } else { 4.5 }; if d < r { dir += a.normalize_or(Vec3::X) * (r - d) / r * 2.5; } } }
        // Someone is talking to us: stand and hear them out, unless there is a fight on.
        let spoken_to = s.car.is_none() && !press && nearest(&bot.fight).is_none_or(|(d, _)| d > 14.0) && s.ecs.entities().any(|e| Some(e) != s.player && s.actors.get(e).is_some_and(|l| l.features.line.as_ref().is_some_and(|x| x.t < x.secs)) && s.ecs.transforms.get(e).is_some_and(|t| flat(t.position - pos).length() < 3.6));
        if spoken_to { dir = Vec3::ZERO; }
        let dir = dir.clamp_length_max(1.0);
        if let (Some(car), true) = (s.car, s.helm.is_some()) {
            // Captain: close in, then hold the enemy on the beam and fire; give land a wide berth.
            let mut want = car.heading; if let Some(q) = target { let d = flat(q - pos); let to = (-d.x).atan2(-d.z); let wrap = |a: f32| (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                want = if d.length() > 95.0 { to } else { let (l, r) = (to + 1.45, to - 1.45); if wrap(l - car.heading).abs() < wrap(r - car.heading).abs() { l } else { r } }; let off = wrap(to - car.heading).abs(); if d.length() < 170.0 && (0.9..2.3).contains(&off) && n % 20 == 0 { s.pending_actions.push("action".into()); } }
            let deep = |a: f32| (1..=6).all(|k| { let r = k as f32 * 22.0; crate::terrain::height(pos.x - a.sin() * r, pos.z - a.cos() * r) < crate::terrain::WATER_LEVEL - 4.0 }); if !deep(want) { for k in 1..=12 { let a = k as f32 * 0.26; if deep(want + a) { want += a; break; } if deep(want - a) { want -= a; break; } } }
            let diff = (want - car.heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI; s.input = Input { move_input: Vec2::new((-diff * 1.6).clamp(-1.0, 1.0), 1.0), ..Input::default() }; return;
        }
        if let Some(car) = s.car {
            // Driving bot: turn toward the wanted direction, back out when pinned against something.
            let mut mv = Vec2::ZERO;
            if dir.length() > 0.05 {
                let want = (-dir.x).atan2(-dir.z);
                let mut diff = (want - car.heading) % std::f32::consts::TAU; if diff > std::f32::consts::PI { diff -= std::f32::consts::TAU; } if diff < -std::f32::consts::PI { diff += std::f32::consts::TAU; }
                mv = Vec2::new((-diff * 1.8).clamp(-1.0, 1.0), if diff.abs() < 1.2 { 1.0 } else { 0.55 });
            } else { mv.y = 0.3; }
            if car.speed.abs() < 1.5 && n > 120 { if n % 120 < 50 { mv = Vec2::new(if n % 240 < 120 { 1.0 } else { -1.0 }, -1.0); } }
            s.input = Input { move_input: mv, cam_yaw: 0.0, ..Input::default() };
        } else {
            s.input = Input { move_input: Vec2::new(dir.x, -dir.z), cam_yaw: 0.0, jump_queued: !spoken_to && target.is_some_and(|q| { let land = |p: Vec3| if s.open.is_some() { crate::terrain::height(p.x, p.z) } else { 0.0 }; let up = (q.y - land(q)) - (pos.y - land(pos)); /* a goal up a hill is walked to */ let d = flat(q - pos).length(); if s.open.is_some() { up > 2.6 && d < 7.0 } else { up > 0.9 || (d < 4.5 && up > 0.5) } }) && n % 20 == 0, ..Input::default() };
            if press && n % 15 == 0 { s.pending_actions.push("action".into()); }
            if let (true, Some(me)) = (press, s.player.and_then(|p| s.fighter(p)).cloned()) { // swordplay: answer a coming blow with the guard or a roll, otherwise press on
                let near: Vec<f32> = s.fighters.iter().filter(|f| f.who != me.who).filter(|f| s.ecs.transforms.get(f.who).is_some_and(|t| flat(t.position - pos).length() < 2.9)).filter_map(|f| f.threat()).collect(); let soon = near.iter().copied().fold(9.0f32, f32::min);
                let heavy = s.fighters.iter().any(|f| f.who != me.who && f.doing == crate::combat::Move::Heavy && f.threat().is_some_and(|t| t < 0.3)); s.input.guard = soon < 0.5 || (me.guard && me.guard_t < 0.25); if s.input.guard { s.pending_actions.retain(|a| a != "action"); } if heavy && n % 9 == 0 { s.pending_actions.push("action2".into()); } s.input.move_input *= if near.is_empty() { 1.0 } else { 0.3 }; }
        }
    }
}
pub fn playtest(p: &Project, max_seconds: f32) -> Report {
    let mut s = instantiate(p.clone()); let mut bot = Bot::new(p);
    if std::env::var_os("SAILOR_MAP").is_some() { let g = &bot.nav; for y in 0..g.h { eprintln!("{}", (0..g.w).map(|x| if g.is_blocked(x, y) { '#' } else { '.' }).collect::<String>()); } }
    let limit = bot.bot.give_up.unwrap_or(max_seconds).min(max_seconds);
    for _ in 0..(limit / STEP as f32) as u64 {
        if s.game.as_ref().unwrap().status != Status::Playing { break; }
        bot.drive(&mut s); s.step(); if s.tick % 300 == 0 && std::env::var_os("SAILOR_TRACE").is_some() { let g = s.game.as_ref().unwrap(); eprintln!("{:.0}s at {:.1} vars {:?} hp {}", g.elapsed, s.player_pos(), g.vars, s.health); } if s.tick % 20 == 0 && std::env::var_os("SAILOR_HOVER").is_some() { let p = s.player_pos(); let v = s.player_velocity(); let c = p.y - 0.9 - if s.open.is_some() { crate::terrain::height(p.x, p.z) } else { 0.0 }; eprintln!("{} {:.1} clear {c:.2} vy {:.2} v {:.1}", s.tick, p, v.y, v.length()); }
    }
    let g = s.game.as_ref().unwrap();
    let never = g.rules_fired.iter().enumerate().filter(|(_, c)| **c == 0).map(|(i, _)| p.rules[i].id.clone().unwrap_or_else(|| format!("rules[{i}]"))).collect();
    let mut vars = g.vars.clone(); vars.insert("score".into(), s.score as f64);
    Report { outcome: match g.status { Status::Won => "won", Status::Lost => "lost", Status::Playing => "timeout" }, seconds: g.elapsed, score: s.score, health: s.health,
        vars, peak_entities: g.peak, rules_never_fired: never, rules_fired: g.rules_fired.iter().sum(), message: g.end_message.clone() }
}


// ---------- player progress: snapshot and restore ----------
impl GameRuntime {
    /// Everything that makes this moment of play unique, as plain JSON (see progress.rs for files, slots and cloud sync).
    pub fn snapshot(&self, sim: &Sim) -> serde_json::Value {
        use serde_json::json;
        let pp = sim.player_pos();
        let ents: Vec<_> = self.ents.iter().map(|e| { let t = sim.ecs.transforms.get(e.id).map(|t| t.position).unwrap_or(e.home);
            json!({ "template": e.template, "at": t.to_array(), "home": e.home.to_array(), "age": e.age, "health": e.health, "life": e.life, "wp": e.wp, "phase": e.phase, "vel": e.vel.to_array() }) }).collect();
        json!({
            "status": match self.status { Status::Playing => "playing", Status::Won => "won", Status::Lost => "lost" }, "end_message": self.end_message,
            "elapsed": self.elapsed, "score": sim.score, "health": sim.health, "player": pp.to_array(), "vars": self.vars,
            "timers": self.timers, "machines": self.machines.iter().map(|(k, (s, t))| (k.clone(), json!([s, t]))).collect::<BTreeMap<_, _>>(),
            "rule_cd": self.rule_cd, "rule_done": self.rule_done, "every_acc": self.every_acc, "rules_fired": self.rules_fired, "becomes_prev": self.becomes_prev,
            "spawn_acc": self.spawn_acc, "spawn_total": self.spawn_total, "rng": self.rng.get(), "ents": ents,
        })
    }

    /// Put a snapshot back onto a freshly instantiated sim of the same project. Anything that no longer fits (a deleted template,
    /// a removed variable, a different number of rules) is dropped rather than trusted: saves written by an older version of the game load.
    pub fn restore(&mut self, sim: &mut Sim, v: &serde_json::Value) -> Result<(), String> {
        let num = |k: &str| v.get(k).and_then(|x| x.as_f64());
        let arr3 = |x: &serde_json::Value| -> Option<Vec3> { let a = x.as_array()?; if a.len() != 3 { return None; } let v = Vec3::new(a[0].as_f64()? as f32, a[1].as_f64()? as f32, a[2].as_f64()? as f32); if v.is_finite() { Some(v) } else { None } };
        if !v.is_object() { return Err("progress is not an object".into()); }
        let p = self.p.clone();
        self.restoring = true;
        let ids: Vec<EntityId> = self.ents.iter().map(|e| e.id).collect();
        for id in ids { self.remove(sim, id, Why::Despawn); }
        for e in v.get("ents").and_then(|e| e.as_array()).into_iter().flatten() {
            let Some(name) = e["template"].as_str() else { continue };
            let Some(at) = arr3(&e["at"]) else { continue };
            if !p.templates.contains_key(name) { continue; }
            if let Some(id) = self.spawn_template(sim, name, at, None) {
                if let Some(ent) = self.ents.iter_mut().find(|x| x.id == id) {
                    if let Some(h) = arr3(&e["home"]) { ent.home = h; ent.goal = h; }
                    ent.age = e["age"].as_f64().unwrap_or(0.0) as f32; ent.wp = e["wp"].as_u64().unwrap_or(0) as usize; ent.phase = e["phase"].as_f64().unwrap_or(0.0) as f32;
                    if p.templates[name].health.is_some() { ent.health = e["health"].as_f64().map(|h| h as f32).or(ent.health); }
                    ent.life = if p.templates[name].lifetime.is_some() { e["life"].as_f64().map(|h| h as f32).or(ent.life) } else { None };
                    if let Some(vel) = arr3(&e["vel"]) { ent.vel = vel; }
                }
            }
        }
        self.queue.clear(); self.touching.clear();
        self.vars = p.vars.iter().map(|(k, d)| (k.clone(), v["vars"].get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite()).unwrap_or(*d))).collect();
        self.elapsed = num("elapsed").unwrap_or(0.0).max(0.0) as f32;
        sim.score = num("score").unwrap_or(0.0).max(0.0) as u32; sim.health = (num("health").unwrap_or(p.player.health as f64) as f32).clamp(0.0, MAX_HEALTH);
        if let Some(pl) = sim.player { if let (Some(at), Some(t)) = (arr3(&v["player"]), sim.ecs.transforms.get_mut(pl)) { t.position = at; } }
        self.timers = v["timers"].as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), x.as_f64()? as f32))).collect();
        self.machines.clear();
        for (mn, m) in &p.machines {
            let (st, t) = v["machines"].get(mn).and_then(|x| Some((x[0].as_str()?.to_string(), x[1].as_f64()? as f32))).filter(|(s, _)| m.states.contains_key(s)).unwrap_or((m.initial.clone(), 0.0));
            self.machines.insert(mn.clone(), (st, t));
        }
        let fit = |k: &str, n: usize| -> Option<Vec<serde_json::Value>> { v.get(k).and_then(|x| x.as_array()).filter(|a| a.len() == n).cloned() };
        let n = p.rules.len();
        self.rule_cd = fit("rule_cd", n).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect()).unwrap_or_else(|| vec![0.0; n]);
        self.every_acc = fit("every_acc", n).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect()).unwrap_or_else(|| vec![0.0; n]);
        self.rule_done = fit("rule_done", n).map(|a| a.iter().map(|x| x.as_bool().unwrap_or(false)).collect()).unwrap_or_else(|| vec![false; n]);
        self.becomes_prev = fit("becomes_prev", n).map(|a| a.iter().map(|x| x.as_bool().unwrap_or(false)).collect()).unwrap_or_else(|| vec![false; n]);
        self.rules_fired = fit("rules_fired", n).map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect()).unwrap_or_else(|| vec![0; n]);
        let ns = p.spawners.len();
        self.spawn_acc = fit("spawn_acc", ns).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect()).unwrap_or_else(|| vec![0.0; ns]);
        self.spawn_total = fit("spawn_total", ns).map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect()).unwrap_or_else(|| vec![0; ns]);
        if let Some(r) = v["rng"].as_u64() { self.rng.set(r | 1); }
        self.status = match v["status"].as_str() { Some("won") => Status::Won, Some("lost") => Status::Lost, _ => Status::Playing };
        self.end_message = v["end_message"].as_str().unwrap_or("").to_string();
        self.started = true; self.restoring = false; self.budget = ACTION_BUDGET;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn base(rules: Value, extra: Value) -> Value {
        let mut v = json!({
            "sailor": 1, "name": "t", "player": { "start": [0, 0, 0] }, "vars": { "n": 0 },
            "templates": {
                "orb": { "tags": ["orb"], "size": [0.3, 0.3, 0.3] },
                "mob": { "tags": ["mob"], "health": 10, "size": [0.3, 0.3, 0.3], "on_death": [ { "act": "add", "var": "n", "value": 5 } ] },
                "shot": { "tags": ["shot"], "size": [0.1, 0.1, 0.1], "behavior": { "kind": "projectile", "velocity": [0, 0, -1] }, "on_expire": [ { "act": "add", "var": "n", "value": 1 } ] }
            },
            "rules": rules, "win_when": { "test": "var", "name": "n", "op": ">=", "value": 1000 }, "hud": [ { "text": "N {n}" } ] });
        for (k, x) in extra.as_object().cloned().unwrap_or_default() { v[k] = x; }
        v
    }
    fn sim_of(v: Value) -> Sim { instantiate(Project::from_json(&v.to_string()).unwrap_or_else(|e| panic!("{e:?}")).0) }
    fn run(s: &mut Sim, secs: f32) { for _ in 0..(secs / STEP as f32) as usize { s.step(); } }
    fn n(s: &Sim) -> f64 { s.game.as_ref().unwrap().var(s, "n") }
    fn errors(v: Value) -> String { match Project::from_json(&v.to_string()) { Err(e) => e.iter().map(|i| format!("{}: {}", i.path, i.message)).collect::<Vec<_>>().join("\n"), Ok(_) => String::new() } }

    #[test] fn all_sample_games_validate_and_the_bot_wins_each() {
        for (name, text) in [("coin_dash", include_str!("../games/coin_dash.json")), ("slime_arena", include_str!("../games/slime_arena.json")), ("key_and_door", include_str!("../games/key_and_door.json"))] {
            let (p, issues) = Project::from_json(text).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert!(issues.iter().all(|i| i.severity != "error"));
            let r = playtest(&p, 150.0); assert_eq!(r.outcome, "won", "{name}: {r:?}");
        }
    }
    #[test] fn playtests_are_deterministic() {
        let (p, _) = Project::from_json(include_str!("../games/slime_arena.json")).unwrap();
        let a = serde_json::to_string(&playtest(&p, 150.0)).unwrap(); let b = serde_json::to_string(&playtest(&p, 150.0)).unwrap(); assert_eq!(a, b);
    }
    #[test] fn a_spawner_never_exceeds_max_alive_or_total() {
        let mut s = sim_of(base(json!([ { "when": { "on": "removed", "tag": "orb" }, "do": [ { "act": "add", "var": "n", "value": 1 } ] },
            { "when": { "on": "every", "seconds": 1.0 }, "do": [ { "act": "despawn", "target": "tag:orb" } ] } ]),
            json!({ "spawners": [ { "template": "orb", "every": 0.25, "min": [-3, 0.5, -3], "max": [3, 0.5, 3], "max_alive": 3, "total": 5 } ] })));
        for _ in 0..1200 { s.step(); assert!(s.game.as_ref().unwrap().count("orb") <= 3); }
        assert_eq!(n(&s), 5.0, "exactly `total` things ever spawned and each was removed once");
    }
    #[test] fn machines_time_transition_run_enter_hooks_and_enter_rules() {
        let mut s = sim_of(base(json!([ { "when": { "on": "enter", "machine": "m", "state": "b" }, "do": [ { "act": "add", "var": "n", "value": 100 } ] } ]),
            json!({ "machines": { "m": { "initial": "a", "states": {
                "a": { "on_enter": [ { "act": "add", "var": "n", "value": 1 } ], "after": { "seconds": 1.0, "to": "b" } },
                "b": { "on_enter": [ { "act": "add", "var": "n", "value": 10 } ] } } } } })));
        run(&mut s, 0.5); assert_eq!(n(&s), 1.0); run(&mut s, 1.0); assert_eq!(n(&s), 111.0);
    }
    #[test] fn events_drive_machine_transitions_and_state_gated_rules() {
        let mut s = sim_of(base(json!([ { "when": { "on": "every", "seconds": 0.5 }, "state": "m.b", "do": [ { "act": "add", "var": "n", "value": 1 } ] },
                                         { "when": { "on": "start" }, "do": [ { "act": "timer", "name": "go", "seconds": 1.0 } ] },
                                         { "when": { "on": "timer", "name": "go" }, "do": [ { "act": "emit", "name": "flip" } ] } ]),
            json!({ "machines": { "m": { "initial": "a", "states": { "a": { "transitions": [ { "event": "flip", "to": "b" } ] }, "b": {} } } } })));
        run(&mut s, 0.9); assert_eq!(n(&s), 0.0, "gated rule is silent in state a"); run(&mut s, 2.1); assert!(n(&s) >= 3.0 && n(&s) <= 5.0, "n = {}", n(&s));
    }
    #[test] fn once_and_cooldown_limit_firing() {
        let mut a = sim_of(base(json!([ { "when": { "on": "every", "seconds": 0.1 }, "once": true, "do": [ { "act": "add", "var": "n", "value": 1 } ] } ]), json!({})));
        run(&mut a, 2.0); assert_eq!(n(&a), 1.0);
        let mut b = sim_of(base(json!([ { "when": { "on": "every", "seconds": 0.1 }, "cooldown": 0.5, "do": [ { "act": "add", "var": "n", "value": 1 } ] } ]), json!({})));
        run(&mut b, 2.0); assert!((3.0..=4.0).contains(&n(&b)), "n = {}", n(&b));
    }
    #[test] fn damage_kills_run_on_death_and_removed_rules_see_where_it_died() {
        let mut s = sim_of(base(json!([ { "when": { "on": "every", "seconds": 0.2 }, "once": true, "do": [ { "act": "damage", "target": "tag:mob", "amount": 10 } ] },
                                         { "when": { "on": "removed", "tag": "mob" }, "do": [ { "act": "spawn", "template": "orb" } ] } ]),
            json!({ "objects": [ { "template": "mob", "at": [3, 0.5, 2] } ] })));
        run(&mut s, 1.0); assert_eq!(n(&s), 5.0, "on_death ran");
        let g = s.game.as_ref().unwrap(); let o = g.positions(&s, "orb"); assert_eq!(o.len(), 1); assert!((o[0] - Vec3::new(3.0, 0.5, 2.0)).length() < 0.01, "{:?}", o[0]);
    }
    #[test] fn shots_fly_straight_and_expire_when_they_leave_the_arena() {
        let mut s = sim_of(base(json!([ { "when": { "on": "start" }, "do": [ { "act": "spawn", "template": "shot", "aim": 25 } ] } ]), json!({})));
        run(&mut s, 0.3); let g = s.game.as_ref().unwrap(); let p = g.positions(&s, "shot"); assert_eq!(p.len(), 1); assert!(p[0].z < -3.0, "flew forward: {:?}", p[0]);
        run(&mut s, 2.0); assert_eq!(s.game.as_ref().unwrap().count("shot"), 0); assert_eq!(n(&s), 1.0, "on_expire ran");
    }
    #[test] fn touch_rules_fire_once_per_contact() {
        let mut s = sim_of(base(json!([ { "when": { "on": "touch", "a": "player", "b": "tag:orb" }, "do": [ { "act": "add", "var": "n", "value": 1 } ] } ]),
            json!({ "objects": [ { "template": "orb", "at": [0, 0.9, 0] } ] })));
        run(&mut s, 1.5); assert_eq!(n(&s), 1.0);
        // walk away and back: a second contact fires again
        let p = s.player.unwrap(); s.ecs.transforms.get_mut(p).unwrap().position = Vec3::new(10.0, 1.0, 10.0); run(&mut s, 0.2);
        s.ecs.transforms.get_mut(p).unwrap().position = Vec3::new(0.0, 1.0, 0.0); run(&mut s, 0.3); assert_eq!(n(&s), 2.0);
    }
    #[test] fn games_can_be_lost_by_time_and_by_health_and_won_by_condition() {
        let mut t = sim_of(base(json!([]), json!({ "time_limit": 2.0 }))); run(&mut t, 2.5);
        assert_eq!(t.game.as_ref().unwrap().status, Status::Lost); assert_eq!(t.game.as_ref().unwrap().hud(&t).banner, "TIME UP");
        let mut h = sim_of(base(json!([ { "when": { "on": "start" }, "do": [ { "act": "damage_player", "amount": 500 } ] } ]), json!({}))); run(&mut h, 0.2);
        assert_eq!(h.game.as_ref().unwrap().status, Status::Lost);
        let mut w = sim_of(base(json!([ { "when": { "on": "start" }, "do": [ { "act": "set", "var": "n", "value": 2000 } ] } ]), json!({}))); run(&mut w, 0.2);
        assert_eq!(w.game.as_ref().unwrap().status, Status::Won); assert!(w.game.as_ref().unwrap().hud(&w).ended);
        // after the game ends nothing else runs
        let before = n(&w); run(&mut w, 1.0); assert_eq!(before, n(&w));
    }
    #[test] fn hud_text_interpolates_vars_and_tag_counts() {
        let mut s = sim_of(base(json!([ { "when": { "on": "start" }, "do": [ { "act": "add", "var": "n", "value": 5 } ] } ]),
            json!({ "objects": [ { "template": "orb", "at": [4, 0.5, 4], "count": 3 } ], "hud": [ { "text": "N {n} ORBS {#orb}" }, { "text": "HIDDEN", "if": { "test": "var", "name": "n", "op": ">", "value": 99 } } ] })));
        run(&mut s, 0.1); let h = s.game.as_ref().unwrap().hud(&s); assert_eq!(h.lines, vec!["N 5 ORBS 3".to_string()]);
        assert!(crate::hud::HudState::from_sim(&s).layout(1280, 720).len() > 30, "game HUD draws quads");
    }
    #[test] fn the_entity_cap_holds_even_when_a_rule_spams_spawns() {
        let mut s = sim_of(base(json!([ { "when": { "on": "every", "seconds": 0.05 }, "do": [ { "act": "spawn", "template": "orb", "count": 50, "pos": { "area": [[-5, 0.5, -5], [5, 0.5, 5]] } } ] } ]), json!({})));
        run(&mut s, 3.0); assert!(s.game.as_ref().unwrap().count("orb") <= MAX_ENTITIES);
    }
    #[test] fn behaviours_move_things_and_respect_the_arena() {
        let mut s = sim_of(base(json!([]), json!({ "templates": {
            "orb": { "tags": ["orb"], "size": [0.3, 0.3, 0.3], "behavior": { "kind": "patrol", "speed": 3, "points": [[2, 0.5, 2], [-2, 0.5, 2]] } },
            "chaser": { "tags": ["chaser"], "size": [0.3, 0.3, 0.3], "behavior": { "kind": "chase", "speed": 3, "sight": 50 } },
            "runner": { "tags": ["runner"], "size": [0.3, 0.3, 0.3], "behavior": { "kind": "flee", "speed": 4, "sight": 50 } } },
            "objects": [ { "template": "orb", "at": [2, 0.5, 2] }, { "template": "chaser", "at": [8, 0.5, 8] }, { "template": "runner", "at": [3, 0.5, 3] } ] })));
        run(&mut s, 4.0); let g = s.game.as_ref().unwrap(); let pp = s.player_pos();
        assert!((g.positions(&s, "chaser")[0] - pp).length() < 3.0, "chaser reached the player");
        let r = g.positions(&s, "runner")[0]; assert!(r.x.abs() <= 19.6 && r.z.abs() <= 19.6 && (r - pp).length() > 6.0, "runner fled but stayed in the arena: {r:?}");
        assert!(g.positions(&s, "orb")[0].x < 2.0, "patrol turned around");
    }
    #[test] fn validation_explains_mistakes_in_plain_words() {
        let e = errors(base(json!([ { "when": { "on": "every", "seconds": 1 }, "do": [ { "act": "spawn", "template": "ghost" }, { "act": "add", "var": "typo", "value": 1 } ] } ]), json!({})));
        assert!(e.contains("unknown template 'ghost'") && e.contains("unknown var 'typo'"), "{e}");
        let e = errors(base(json!([ { "when": { "on": "event", "name": "nobody" }, "do": [ { "act": "emit", "name": "x" } ] } ]), json!({})));
        assert!(e.contains("no action ever emits an event named 'nobody'"), "{e}");
        let mut v = base(json!([]), json!({})); v.as_object_mut().unwrap().remove("win_when");
        assert!(errors(v).contains("can never be won"));
        let e = errors(base(json!([ { "when": { "on": "touch", "a": "player", "b": "tag:nope" }, "do": [ { "act": "emit", "name": "x" } ] } ]), json!({})));
        assert!(e.contains("no template has the tag 'nope'") && e.contains("Tags in use"), "{e}");
        let e = errors(base(json!([]), json!({ "machines": { "m": { "initial": "zz", "states": { "a": {} } } } }))); assert!(e.contains("initial state 'zz'"), "{e}");
        let e = errors(base(json!([]), json!({ "hud": [ { "text": "{missing}" } ] }))); assert!(e.contains("{missing} is not a declared var"), "{e}");
        let e = errors(base(json!([]), json!({ "objects": [ { "template": "orb", "at": [0, 0, 0], "count": 0 } ] }))); assert!(e.contains("count must be 1 to 100"), "{e}");
        let e = Project::from_json("{\"sailor\":1,\"name\":\"x\",\"playr\":{}}").unwrap_err(); assert!(e[0].message.contains("unknown field `playr`"), "{:?}", e[0]);
        let mut v = base(json!([]), json!({})); v["sailor"] = json!(2); assert!(errors(v).contains("contract version must be 1"));
    }
    #[test] fn the_full_sim_state_is_deterministic_for_the_same_inputs() {
        let go = || { let (p, _) = Project::from_json(include_str!("../games/coin_dash.json")).unwrap(); let mut s = instantiate(p);
            for i in 0..600 { s.input = Input { move_input: Vec2::new((i as f32 * 0.05).sin(), 0.6), ..Input::default() }; s.step(); }
            (s.player_pos().to_array(), s.score, s.game.as_ref().unwrap().count("coin")) };
        assert_eq!(go(), go());
    }

    fn moves_game(player: Value, ledge_top: f32) -> Sim {
        let mut v = base(json!([]), json!({ "player": player }));
        v["world"] = json!({ "half": [20, 20], "obstacles": [ { "at": [0, ledge_top / 2.0, -4], "half": [3, ledge_top / 2.0, 1.0] } ] });
        v["player"]["start"] = json!([0, 0, 0]);
        let (p, _) = Project::from_json(&v.to_string()).unwrap_or_else(|e| panic!("{e:?}")); instantiate(p)
    }
    /// Walk to the ledge and press jump repeatedly; report the best height reached.
    fn climb(s: &mut Sim, jumps: &[u32]) -> f32 {
        let mut best = 0.0f32;
        for i in 0..400u32 { s.input = Input { move_input: Vec2::new(0.0, if i < 120 { 1.0 } else { 0.3 }), jump_queued: jumps.contains(&i), jump_released: false, ..Input::default() }; s.step(); best = best.max(s.player_pos().y); }
        best
    }
    #[test] fn shape_recipes_become_meshes_glow_and_stand_on_the_ground() {
        let model = json!({ "half": [2, 2], "height": 8, "shape": { "t": "box", "half": [1, 4, 1] }, "lights": { "shape": { "t": "box", "half": [0.3, 4, 1.1] }, "color": [1, 0.2, 0.8], "glow": 4 } });
        let v = base(json!([]), json!({ "models": { "zz": model.clone(), "aa": model },
            "templates": { "orb": { "tags": ["orb"], "size": [0.3, 0.3, 0.3] }, "tower": { "model": "zz", "tags": ["t"], "physics": "static", "surface": "glossy" }, "lamp": { "tags": ["l"], "size": [0.2, 0.2, 0.2], "glow": 6 } },
            "objects": [ { "template": "tower", "at": [5, 0, 5] }, { "template": "lamp", "at": [1, 1, 1] } ] }));
        let _ = crate::sdfmodel::game_meshes(&Project::from_json(&v.to_string()).unwrap().0.models);
        let s = sim_of(v);
        let me = s.ecs.entities().find(|e| s.ecs.renderables.get(*e).map_or(false, |r| r.mesh_id >= crate::sdfmodel::FIRST_MODEL_MESH)).expect("a model entity");
        let r = s.ecs.renderables.get(me).unwrap();
        assert_eq!(r.mesh_id, crate::sdfmodel::FIRST_MODEL_MESH + 2, "zz sorts after aa, and each model takes two ids");
        assert_eq!(r.material_id, crate::material::GLOSSY_MATERIAL);
        assert!((s.ecs.transforms.get(me).unwrap().position.y - 4.0).abs() < 1e-4, "y is the ground point: the centre sits at half the height");
        let items = s.draw_list(); assert!(items.iter().any(|d| d.mesh_id == crate::sdfmodel::FIRST_MODEL_MESH + 3 && d.material_id == crate::material::GLOW_MATERIAL), "its lights are drawn emissive");
        assert!(items.iter().any(|d| d.material_id == crate::material::GLOW_MATERIAL && d.color[0] > 1.0), "a glowing template is brighter than paint");
        assert!(errors(base(json!([]), json!({ "templates": { "x": { "model": "nope", "tags": ["x"] } } }))).contains("unknown model"));
        assert!(errors(base(json!([]), json!({ "templates": { "x": { "glow": 50, "tags": ["x"] } } }))).contains("glow"));
    }
    #[test] fn double_jump_reaches_what_a_single_jump_cannot() {
        let one = climb(&mut moves_game(json!({ "start": [0, 0, 0] }), 2.6), &[100, 106, 112]);
        let two = climb(&mut moves_game(json!({ "start": [0, 0, 0], "air_jumps": 1 }), 2.6), &[100, 112]);
        assert!(one < 2.6 + 0.9, "a single jump stays below the ledge top: {one}");
        assert!(two > one + 0.8, "an air jump adds height: {one} vs {two}");
        // air jumps are limited
        let capped = climb(&mut moves_game(json!({ "start": [0, 0, 0], "air_jumps": 1 }), 20.0), &[100, 108, 116, 124, 132]);
        let three = climb(&mut moves_game(json!({ "start": [0, 0, 0], "air_jumps": 3 }), 20.0), &[100, 108, 116, 124, 132]);
        assert!(three > capped, "more air jumps, more height: {capped} vs {three}");
    }
    #[test] fn dash_bursts_then_cools_down() {
        let mut s = moves_game(json!({ "start": [0, 0, 0], "dash": { "speed": 24, "secs": 0.2, "cooldown": 1.0 } }), 0.1);
        for _ in 0..60 { s.step(); }
        let x0 = s.player_pos(); let mut dashes = 0;
        for i in 0..180u32 { s.input = Input { dash_queued: i % 10 == 0, ..Input::default() }; let from = s.events.len(); s.step(); dashes += s.events[from..].iter().filter(|e| matches!(e, GameEvent::Dashed)).count(); }
        let moved = (s.player_pos() - x0).length();
        assert!(dashes >= 2 && dashes <= 3, "cooldown limits dashes in 3 s: {dashes}");
        assert!(moved > 8.0, "each dash covers real distance: {moved}");
        let mut off = moves_game(json!({ "start": [0, 0, 0] }), 0.1); for _ in 0..60 { off.step(); }
        let p0 = off.player_pos(); for _ in 0..30 { off.input = Input { dash_queued: true, ..Input::default() }; off.step(); } assert!((off.player_pos() - p0).length() < 0.1, "no dash ability, no dash");
    }
    #[test] fn dash_event_triggers_rules_and_bad_values_are_rejected() {
        let v = base(json!([ { "when": { "on": "event", "name": "dash" }, "do": [ { "act": "add", "var": "n", "value": 1 } ] } ]), json!({ "player": { "start": [0, 0, 0], "dash": { "speed": 20, "secs": 0.2 } } }));
        assert!(Project::from_json(&v.to_string()).is_ok());
        for bad in [json!({ "start": [0,0,0], "air_jumps": 9 }), json!({ "start": [0,0,0], "dash": { "speed": 500, "secs": 0.2 } }), json!({ "start": [0,0,0], "dash": { "speed": 20, "secs": 5 } }), json!({ "start": [0,0,0], "camera": { "distance": 400 } })] {
            assert!(Project::from_json(&base(json!([]), json!({ "player": bad })).to_string()).is_err());
        }
        let cam = base(json!([]), json!({ "player": { "start": [0, 0, 0], "camera": { "mode": "isometric", "distance": 20 } } }));
        assert!(Project::from_json(&cam.to_string()).is_ok());
    }

    #[test] fn data_driven_animation_drives_the_player_rig() {
        let (p, _) = Project::from_json(include_str!("../breadth/visible/ledge_hopper_animated.json")).unwrap_or_else(|e| panic!("{e:?}")); let mut s = instantiate(p);
        for _ in 0..120 { s.step(); }
        assert_eq!(s.anim.as_ref().unwrap().state(), "ground");
        let pl = s.player.unwrap(); assert!(s.rigs.get(pl).unwrap().driven.is_some(), "the rig is driven by the animation block");
        s.input.jump_queued = true; s.step(); for _ in 0..6 { s.step(); }
        assert_eq!(s.anim.as_ref().unwrap().state(), "air", "a jump moves the state machine to the air state");
        for _ in 0..180 { s.step(); } assert_eq!(s.anim.as_ref().unwrap().state(), "ground", "landing returns to ground");
        s.anim_pending.push("cheer".into()); for _ in 0..8 { s.step(); } assert_eq!(s.anim.as_ref().unwrap().state(), "cheer", "the animate action's trigger plays the cheer");
        // no animation block: built-in locomotion, rig untouched
        let (p, _) = Project::from_json(include_str!("../breadth/visible/ledge_hopper.json")).unwrap(); let mut s = instantiate(p); for _ in 0..30 { s.step(); }
        assert!(s.anim.is_none() && s.rigs.get(s.player.unwrap()).unwrap().driven.is_none());
    }
    #[test] fn animate_without_an_animation_block_or_with_an_unknown_trigger_is_rejected() {
        let e = Project::from_json(&base(json!([ { "when": { "on": "event", "name": "jump" }, "do": [ { "act": "animate", "trigger": "slash" } ] } ]), json!({})).to_string()).unwrap_err();
        assert!(e.iter().any(|i| i.message.contains("no `animation` block")), "{e:?}");
        let anim = json!({ "clips": { "i": { "procedural": "idle" } }, "states": [ { "name": "s", "motion": { "clip": "i" } } ] });
        let e = Project::from_json(&base(json!([ { "when": { "on": "event", "name": "jump" }, "do": [ { "act": "animate", "trigger": "slash" } ] } ]), json!({ "animation": anim })).to_string()).unwrap_err();
        assert!(e.iter().any(|i| i.message.contains("no animation transition waits for 'slash'")), "{e:?}");
    }
}

/// The shape and half-size a template really uses: a model's own bounds, or the template's box/sphere.
/// The scanned model a template draws, if it names one that loads.
fn scanned(t: &Template) -> Option<std::sync::Arc<crate::prop::Prop>> { t.prop.as_deref().and_then(|n| crate::prop::load(n).ok()) }
fn dims(p: &Project, t: &Template) -> (Shape, [f32; 3]) {
    if let Some(s) = scanned(t) { return (Shape::Box, (s.solid() * t.scale.unwrap_or(1.0)).into()); }
    match t.model.as_ref().and_then(|m| p.models.get(m)) { Some(m) => (Shape::Box, [m.half[0], m.height * 0.5, m.half[1]]), None => (t.shape, t.size) }
}
/// A person for an entity whose centre is `foot` metres above its soles. A missing actor file leaves the plain shape (validation already warned).
fn live(name: &str, foot: f32, seed: u32) -> Option<crate::actormotion::Live> { crate::actor::load(name).and_then(|a| crate::actormotion::Live::new(a, foot, seed)).map_err(|e| eprintln!("{name}: {e}")).ok() }
/// Mesh, material and glow for a spawned thing (models, surfaces, emissive colour).
const WARM: Vec3 = Vec3::new(1.0, 0.74, 0.42);
fn lamp_colour(t: &Template) -> Vec3 { if t.color == [0.9, 0.9, 0.9, 1.0] { WARM } else { Vec3::new(t.color[0], t.color[1], t.color[2]) } }
fn dress(sim: &mut Sim, e: EntityId, p: &Project, t: &Template) {
    let mesh = t.model.as_ref().and_then(|m| crate::sdfmodel::mesh_id(&p.models, m));
    if let Some(l) = t.character.as_deref().and_then(|n| live(n, match t.shape { Shape::Box => t.size[1], Shape::Sphere => t.size[0] }, e.index + 1)) { sim.actors.insert(e, l); }
    if let (Some(s), Some(n)) = (scanned(t), t.prop.as_deref()) { // the mesh stands on its own ground point, which is half a height below the body's centre
        let k = t.scale.unwrap_or(1.0); let mid = (s.lo + s.hi) * 0.5; let off = Vec3::new(mid.x, s.solid().y, mid.z) * k;
        if t.physics == Some(Physics::Dynamic) { let c = Vec3::new(if s.stem.is_some() { 0.0 } else { mid.x }, s.solid().y, if s.stem.is_some() { 0.0 } else { mid.z }); let pts = s.hull.iter().map(|p| (*p - c) * k).collect(); sim.physics().hull(e, pts); }
sim.offsets.insert(e, (n.to_string(), -if s.stem.is_some() { Vec3::new(0.0, off.y, 0.0) } else { off }));
        if let Some(r) = sim.ecs.renderables.get_mut(e) { r.color = if t.color == [0.9, 0.9, 0.9, 1.0] { [1.0; 4] } else { t.color }; } if let Some(tr) = sim.ecs.transforms.get_mut(e) { tr.scale = Vec3::splat(k); }
        if let Some(d) = t.floats { let size = s.size() * k; sim.float_on(e, n, k, d); sim.afloat.insert(e, crate::ship::Afloat::new(glam::Vec2::new(size.z * 0.4, size.x * if size.y > 8.0 { 0.25 } else { 0.5 }), d, sim.rng_yaw(e))); }
        return;
    }
    let Some(r) = sim.ecs.renderables.get_mut(e) else { return };
    r.color = t.color;
    if let Some(id) = mesh { r.mesh_id = id; r.material_id = 1; }
    if let Some(s) = t.surface { r.material_id = s.material(); }
    if t.glow > 0.0 { let k = t.glow.powf(1.0 / 2.2); r.material_id = crate::material::GLOW_MATERIAL; r.color = [t.color[0] * k, t.color[1] * k, t.color[2] * k, t.color[3]]; }
    if mesh.is_some() { if let Some(tr) = sim.ecs.transforms.get_mut(e) { tr.scale = Vec3::ONE; } }
}

#[cfg(test)]
mod open_world_tests {
    use super::*;
    use serde_json::json;
    fn world() -> Sim { load(&json!({ "sailor": 1, "name": "t", "world": { "open": true, "half": [300, 300] }, "player": { "start": [-60, 0, 60], "speed": 6 }, "environment": { "biome": "forest", "mood": "noon" }, "vars": { "n": 0 },
        "templates": { "crate": { "prop": "crate", "physics": "dynamic", "tags": ["crate"] }, "walker": { "shape": "box", "size": [0.35, 0.9, 0.35], "tags": ["walker"], "behavior": { "kind": "patrol", "speed": 2, "points": [[-50, 0.9, 50], [-70, 0.9, 30]] } } },
        "objects": [{ "template": "crate", "at": [-58, 2, 56] }, { "template": "walker", "at": [-50, 0.9, 50] }], "win_when": { "test": "var", "name": "n", "op": ">=", "value": 9 } }).to_string()).unwrap().0 }
    #[test] fn people_and_things_stand_on_the_hills() {
        let mut s = world(); let mut far = 0.0f32; let start = s.player_pos();
        for i in 0..1500 { s.input.move_input = Vec2::new(0.0, 1.0); s.input.cam_yaw = 0.6; s.step(); let p = s.player_pos(); let gap = p.y - 0.9 - crate::terrain::height(p.x, p.z); if i > 60 { assert!((-0.02..1.2).contains(&gap), "tick {i}: feet {gap} m from the ground at {p}"); } far = far.max(p.distance(start)); }
        assert!(far > 40.0, "walked {far} m across country"); let g = s.game.as_ref().unwrap();
        let c = g.positions(&s, "crate")[0]; let h = crate::terrain::height(c.x, c.z); assert!((c.y - h).abs() < 0.6, "the crate rests on the slope: {c} over {h}"); let w = g.positions(&s, "walker")[0]; assert!((w.y - 0.9 - crate::terrain::height(w.x, w.z)).abs() < 0.05 || s.parked(s.ecs.entities().last().unwrap()), "{w}");
    }
    #[test] fn nobody_falls_off_an_arena_without_walls_and_kerbs_are_climbed() {
        let mut s = load(&json!({ "sailor": 1, "name": "t", "world": { "half": [10, 10], "walls": false, "obstacles": [{ "at": [0, 0.1, -3], "half": [3, 0.1, 1] }, { "at": [0, 0.5, -7], "half": [3, 0.5, 1] }] }, "player": { "start": [0, 0, 2] }, "vars": { "n": 0 }, "win_when": { "test": "var", "name": "n", "op": ">=", "value": 9 } }).to_string()).unwrap().0;
        let mut top = 0.0f32; for _ in 0..240 { s.input.move_input = Vec2::new(0.0, 1.0); s.step(); top = top.max(s.player_pos().y); } assert!((1.05..1.25).contains(&top), "stepped onto the 20 cm kerb: {top}"); assert!(s.player_pos().z > -6.0, "a 1 m block still stops you: {}", s.player_pos().z);
        for _ in 0..600 { s.input.move_input = Vec2::new(1.0, 0.0); s.step(); } assert!(s.player_pos().y > 0.5 && s.player_pos().x <= 9.6, "{}", s.player_pos());
    }
    #[test] fn trees_are_solid_where_you_see_them() {
        let _s = world(); let t = (0..400).find_map(|i| crate::vegetation::trunks_near(Vec3::new(-120.0 + i as f32, 0.0, 90.0), 6.0).into_iter().find(|t| t.1 < 0.6)).expect("a wood somewhere"); let mut s = world(); let p = s.player.unwrap();
        s.ecs.transforms.get_mut(p).unwrap().position = Vec3::new(t.0.x, t.0.y + 1.0, t.0.z + 2.5); for _ in 0..120 { s.input.move_input = Vec2::new(0.0, 1.0); s.input.cam_yaw = 0.0; s.step(); let q = s.player_pos(); assert!((q.x - t.0.x).hypot(q.z - t.0.z) > t.1 + 0.2, "inside the trunk"); }
    }
}
#[cfg(test)]
mod town_tests {
    use super::*;
    #[test] fn loose_props_rest_on_the_street_not_in_it() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/games/old_town.json")).unwrap(); let mut s = load(&text).unwrap().0; for _ in 0..180 { s.step(); }
        let g = s.game.as_ref().unwrap(); for n in ["car", "chair", "bin", "crate", "barrel"] { let t = &g.p.templates[n]; let half = dims(&g.p, t).1[1]; for e in g.ents.iter().filter(|e| e.template == n) { let p = g.ent_pos(&s, e); let gap = p.y - half - ground(p); eprintln!("{n} at {p}: {gap:.3} m above the terrain (half height {half:.2})"); assert!((-0.06..1.0).contains(&gap), "{n} sank: {gap}"); } }
    }
}
