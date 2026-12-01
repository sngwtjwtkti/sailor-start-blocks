//! Gameplay ability system: hierarchical tags, attributes with modifier stacks, abilities with cost/cooldown, cues.
use std::collections::BTreeMap;

/// Tags are dotted ("State.Stunned"). `has("State")` is true when any child tag is present. Counted, so overlapping grants nest.
#[derive(Clone, Debug, Default)]
pub struct TagSet { counts: BTreeMap<String, u32> }
impl TagSet {
    pub fn add(&mut self, t: &str) { *self.counts.entry(t.to_string()).or_insert(0) += 1; }
    pub fn remove(&mut self, t: &str) {
        let gone = match self.counts.get_mut(t) { Some(c) => { *c -= 1; *c == 0 } None => false };
        if gone { self.counts.remove(t); }
    }
    pub fn has(&self, t: &str) -> bool { let p = format!("{t}."); self.counts.keys().any(|k| k == t || k.starts_with(&p)) }
    pub fn has_all(&self, ts: &[String]) -> bool { ts.iter().all(|t| self.has(t)) }
    pub fn first_present<'a>(&self, ts: &'a [String]) -> Option<&'a String> { ts.iter().find(|t| self.has(t)) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModOp { Add, Mul, Override }

#[derive(Clone, Debug)]
pub struct Modifier { pub id: u32, pub attr: String, pub op: ModOp, pub value: f32, pub remaining: Option<f32> }

/// Value = override if any, else (base + sum of Add) * product of Mul, clamped to the attribute's limits.
#[derive(Clone, Debug, Default)]
pub struct Attributes { base: BTreeMap<String, f32>, limits: BTreeMap<String, (f32, f32)>, mods: Vec<Modifier>, next: u32 }
impl Attributes {
    pub fn define(&mut self, name: &str, base: f32, min: f32, max: f32) { self.base.insert(name.into(), base); self.limits.insert(name.into(), (min, max)); }
    fn clamp(&self, name: &str, v: f32) -> f32 { let (lo, hi) = self.limits.get(name).copied().unwrap_or((f32::MIN, f32::MAX)); v.clamp(lo, hi) }
    pub fn base(&self, name: &str) -> f32 { self.base.get(name).copied().unwrap_or(0.0) }
    pub fn set_base(&mut self, name: &str, v: f32) { let v = self.clamp(name, v); self.base.insert(name.into(), v); }
    pub fn add_base(&mut self, name: &str, d: f32) { let b = self.base(name); self.set_base(name, b + d); }
    pub fn value(&self, name: &str) -> f32 {
        let (mut add, mut mul, mut ov) = (0.0, 1.0, None);
        for m in self.mods.iter().filter(|m| m.attr == name) {
            match m.op { ModOp::Add => add += m.value, ModOp::Mul => mul *= m.value, ModOp::Override => ov = Some(m.value) }
        }
        self.clamp(name, ov.unwrap_or((self.base(name) + add) * mul))
    }
    pub fn add_modifier(&mut self, attr: &str, op: ModOp, value: f32, secs: Option<f32>) -> u32 {
        self.next += 1; self.mods.push(Modifier { id: self.next, attr: attr.into(), op, value, remaining: secs }); self.next
    }
    pub fn remove_modifier(&mut self, id: u32) { self.mods.retain(|m| m.id != id); }
    pub fn tick(&mut self, dt: f32) {
        for m in &mut self.mods { if let Some(r) = &mut m.remaining { *r -= dt; } }
        self.mods.retain(|m| m.remaining.map_or(true, |r| r > 0.0));
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target { User, Other }

#[derive(Clone, Debug)]
pub struct EffectSpec { pub attr: String, pub op: ModOp, pub value: f32, pub duration: Option<f32>, pub target: Target }

#[derive(Clone, Debug)]
pub struct AbilitySpec {
    pub name: String, pub cost_attr: String, pub cost: f32, pub cooldown: f32,
    pub required: Vec<String>, pub blocked: Vec<String>, pub grants: Vec<String>, pub active_secs: f32,
    pub effects: Vec<EffectSpec>, pub cues: Vec<String>,
}
impl AbilitySpec {
    pub fn new(name: &str) -> Self {
        Self { name: name.into(), cost_attr: String::new(), cost: 0.0, cooldown: 0.0, required: vec![], blocked: vec![], grants: vec![], active_secs: 0.0, effects: vec![], cues: vec![] }
    }
}

#[derive(Debug, PartialEq)]
pub enum Denied { Unknown, OnCooldown(f32), NotEnough(String), MissingTag(String), BlockedByTag(String), NoTarget }

#[derive(Clone, Debug, Default)]
pub struct Actor {
    pub tags: TagSet, pub attrs: Attributes,
    abilities: BTreeMap<String, AbilitySpec>, cooldowns: BTreeMap<String, f32>, active: Vec<(String, f32)>,
}
impl Actor {
    pub fn grant(&mut self, spec: AbilitySpec) { self.abilities.insert(spec.name.clone(), spec); }
    pub fn cooldown_left(&self, name: &str) -> f32 { self.cooldowns.get(name).copied().unwrap_or(0.0) }
    fn apply_effect(&mut self, e: &EffectSpec) {
        match e.duration {
            None => match e.op {
                ModOp::Add => self.attrs.add_base(&e.attr, e.value),
                ModOp::Mul => { let b = self.attrs.base(&e.attr); self.attrs.set_base(&e.attr, b * e.value) }
                ModOp::Override => self.attrs.set_base(&e.attr, e.value),
            },
            Some(d) => { self.attrs.add_modifier(&e.attr, e.op, e.value, Some(d)); }
        }
    }
    /// Try an ability. On success returns the gameplay cues to broadcast (sound, visual, haptics are mapped from them).
    pub fn activate(&mut self, name: &str, mut target: Option<&mut Actor>) -> Result<Vec<String>, Denied> {
        let spec = self.abilities.get(name).cloned().ok_or(Denied::Unknown)?;
        let cd = self.cooldown_left(name);
        if cd > 0.0 { return Err(Denied::OnCooldown(cd)); }
        if let Some(t) = spec.required.iter().find(|t| !self.tags.has(t)) { return Err(Denied::MissingTag(t.clone())); }
        if let Some(t) = self.tags.first_present(&spec.blocked) { return Err(Denied::BlockedByTag(t.clone())); }
        if !spec.cost_attr.is_empty() && self.attrs.value(&spec.cost_attr) < spec.cost { return Err(Denied::NotEnough(spec.cost_attr.clone())); }
        if target.is_none() && spec.effects.iter().any(|e| e.target == Target::Other) { return Err(Denied::NoTarget); }
        if !spec.cost_attr.is_empty() { self.attrs.add_base(&spec.cost_attr, -spec.cost); }
        if spec.cooldown > 0.0 { self.cooldowns.insert(name.into(), spec.cooldown); }
        for g in &spec.grants { self.tags.add(g); self.active.push((g.clone(), spec.active_secs)); }
        for e in &spec.effects {
            match e.target { Target::User => self.apply_effect(e), Target::Other => target.as_mut().unwrap().apply_effect(e) }
        }
        Ok(spec.cues)
    }
    pub fn tick(&mut self, dt: f32) {
        for v in self.cooldowns.values_mut() { *v -= dt; }
        self.cooldowns.retain(|_, v| *v > 0.0);
        for a in &mut self.active { a.1 -= dt; }
        let expired: Vec<String> = self.active.iter().filter(|a| a.1 <= 0.0).map(|a| a.0.clone()).collect();
        self.active.retain(|a| a.1 > 0.0);
        for t in expired { self.tags.remove(&t); }
        self.attrs.tick(dt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fighter() -> Actor {
        let mut a = Actor::default();
        a.attrs.define("Health", 100.0, 0.0, 100.0); a.attrs.define("Stamina", 50.0, 0.0, 50.0); a.attrs.define("Speed", 5.0, 0.0, 100.0);
        a.tags.add("State.Grounded");
        let mut slash = AbilitySpec::new("Slash");
        slash.cost_attr = "Stamina".into(); slash.cost = 20.0; slash.cooldown = 1.0; slash.required = vec!["State.Grounded".into()];
        slash.blocked = vec!["State.Stunned".into()]; slash.grants = vec!["State.Attacking".into()]; slash.active_secs = 0.4; slash.cues = vec!["Cue.Slash".into()];
        slash.effects = vec![EffectSpec { attr: "Health".into(), op: ModOp::Add, value: -30.0, duration: None, target: Target::Other }];
        a.grant(slash);
        a
    }
    #[test]
    fn tags_are_hierarchical_and_counted() {
        let mut t = TagSet::default(); t.add("State.Stunned"); t.add("State.Stunned");
        assert!(t.has("State") && t.has("State.Stunned") && !t.has("State.Grounded") && !t.has("Stat"));
        t.remove("State.Stunned"); assert!(t.has("State.Stunned")); t.remove("State.Stunned"); assert!(!t.has("State"));
    }
    #[test]
    fn modifier_stack_order_and_expiry() {
        let mut a = Attributes::default(); a.define("Damage", 100.0, 0.0, 1000.0);
        a.add_modifier("Damage", ModOp::Add, 20.0, None); a.add_modifier("Damage", ModOp::Mul, 1.5, Some(2.0));
        assert_eq!(a.value("Damage"), 180.0);
        a.tick(2.1); assert_eq!(a.value("Damage"), 120.0);
        let o = a.add_modifier("Damage", ModOp::Override, 5.0, None); assert_eq!(a.value("Damage"), 5.0);
        a.remove_modifier(o); assert_eq!(a.value("Damage"), 120.0);
    }
    #[test]
    fn ability_pays_cost_damages_target_and_cools_down() {
        let (mut a, mut b) = (fighter(), fighter());
        let cues = a.activate("Slash", Some(&mut b)).unwrap();
        assert_eq!(cues, vec!["Cue.Slash".to_string()]);
        assert_eq!((a.attrs.value("Stamina"), b.attrs.value("Health")), (30.0, 70.0));
        assert!(a.tags.has("State.Attacking"));
        assert!(matches!(a.activate("Slash", Some(&mut b)), Err(Denied::OnCooldown(_))));
        a.tick(0.5); assert!(!a.tags.has("State.Attacking"), "granted tag expires");
        a.tick(0.6); assert!(a.activate("Slash", Some(&mut b)).is_ok());
        assert_eq!(a.attrs.value("Stamina"), 10.0);
    }
    #[test]
    fn denial_reasons_are_precise() {
        let (mut a, mut b) = (fighter(), fighter());
        assert_eq!(a.activate("Nope", None), Err(Denied::Unknown));
        assert_eq!(a.activate("Slash", None), Err(Denied::NoTarget));
        a.tags.add("State.Stunned"); assert_eq!(a.activate("Slash", Some(&mut b)), Err(Denied::BlockedByTag("State.Stunned".into())));
        a.tags.remove("State.Stunned"); a.tags.remove("State.Grounded");
        assert_eq!(a.activate("Slash", Some(&mut b)), Err(Denied::MissingTag("State.Grounded".into())));
        a.tags.add("State.Grounded"); a.attrs.set_base("Stamina", 5.0);
        assert_eq!(a.activate("Slash", Some(&mut b)), Err(Denied::NotEnough("Stamina".into())));
    }
    #[test]
    fn health_never_goes_below_zero() {
        let (mut a, mut b) = (fighter(), fighter());
        for _ in 0..6 { a.attrs.set_base("Stamina", 50.0); a.tick(2.0); let _ = a.activate("Slash", Some(&mut b)); }
        assert_eq!(b.attrs.value("Health"), 0.0);
    }
}
