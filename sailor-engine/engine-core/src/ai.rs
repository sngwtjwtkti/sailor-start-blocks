//! Fixed-step NPC brains (Idle → Patrol → Chase → Cooldown) plus pickups and trigger zones.
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiState { Idle, Patrol, Chase, Cooldown }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Brain {
    pub state: AiState, pub timer: f32, pub patrol: Vec<Vec3>, pub waypoint: usize,
    pub sight: f32, pub speed: f32, pub catch_radius: f32, pub catches: u32,
}
impl Brain {
    pub fn guard(patrol: Vec<Vec3>) -> Self {
        Self { state: AiState::Idle, timer: 0.0, patrol, waypoint: 0, sight: 7.0, speed: 3.2, catch_radius: 1.1, catches: 0 }
    }
    fn enter(&mut self, s: AiState) { self.state = s; self.timer = 0.0; }
    /// Advance one fixed step; returns the desired horizontal velocity.
    pub fn think(&mut self, me: Vec3, player: Option<Vec3>, dt: f32) -> Vec3 {
        self.timer += dt;
        let flat = |v: Vec3| Vec2::new(v.x, v.z);
        let seen = player.map(|p| flat(p - me).length());
        match self.state {
            AiState::Idle => {
                if seen.is_some_and(|d| d < self.sight) { self.enter(AiState::Chase); }
                else if self.timer > 1.0 && !self.patrol.is_empty() { self.enter(AiState::Patrol); }
            }
            AiState::Patrol => {
                if seen.is_some_and(|d| d < self.sight) { self.enter(AiState::Chase); }
                else if let Some(&wp) = self.patrol.get(self.waypoint) {
                    if flat(wp - me).length() < 0.6 { self.waypoint = (self.waypoint + 1) % self.patrol.len(); }
                }
            }
            AiState::Chase => match seen {
                Some(d) if d < self.catch_radius => { self.catches += 1; self.enter(AiState::Cooldown); }
                Some(d) if d < self.sight * 1.5 => {}
                _ => self.enter(AiState::Cooldown),
            },
            AiState::Cooldown => if self.timer > 2.0 { self.enter(if self.patrol.is_empty() { AiState::Idle } else { AiState::Patrol }); },
        }
        let target = match self.state {
            AiState::Chase => player,
            AiState::Patrol => self.patrol.get(self.waypoint).copied(),
            _ => None,
        };
        let speed = if self.state == AiState::Chase { self.speed * 1.4 } else { self.speed };
        target.map(|t| { let d = flat(t - me); if d.length() > 1e-3 { let d = d.normalize() * speed; Vec3::new(d.x, 0.0, d.y) } else { Vec3::ZERO } })
            .unwrap_or(Vec3::ZERO)
    }
    pub fn tint(&self) -> [f32; 4] {
        match self.state { AiState::Idle => [0.6, 0.6, 0.65, 1.0], AiState::Patrol => [0.95, 0.6, 0.15, 1.0],
            AiState::Chase => [0.95, 0.15, 0.12, 1.0], AiState::Cooldown => [0.6, 0.3, 0.9, 1.0] }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pickup { pub radius: f32, pub value: u32 }

#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trigger { pub half_extents: Vec3, pub inside: bool, pub entered: u32 }
impl Trigger {
    pub fn new(half_extents: Vec3) -> Self { Self { half_extents, inside: false, entered: 0 } }
    /// Returns true on the step the point enters the zone.
    pub fn update(&mut self, centre: Vec3, p: Vec3) -> bool {
        let d = (p - centre).abs();
        let now = d.x <= self.half_extents.x && d.y <= self.half_extents.y && d.z <= self.half_extents.z;
        let entered = now && !self.inside;
        if entered { self.entered += 1; }
        self.inside = now; entered
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum GameEvent { PickedUp { value: u32 }, ZoneEntered, Caught, GuardAlert, Jumped, Footstep, Dashed, /// A loose thing struck something: where, and how fast.
    Impact { at: [f32; 3], speed: f32 }, /// Something shattered or blew up.
    Blast { at: [f32; 3], radius: f32, fire: bool }, /// A gun went off: muzzle, direction, size.
    Shot { at: [f32; 3], dir: [f32; 3], size: f32 }, /// Something fell into the water.
    Splash { at: [f32; 3], size: f32 }, /// Blade on blade or shield, thrown back along `dir`.
    Clash { at: [f32; 3], dir: [f32; 3], size: f32 }, /// A weapon bit.
    Struck { at: [f32; 3], dir: [f32; 3], size: f32 } }

#[cfg(test)]
mod tests {
    use super::*;
    const DT: f32 = 1.0 / 60.0;
    #[test]
    fn guard_idles_patrols_chases_then_cools_down() {
        let mut b = Brain::guard(vec![Vec3::new(5.0, 0.0, 0.0), Vec3::ZERO]);
        for _ in 0..30 { b.think(Vec3::ZERO, None, DT); }
        assert_eq!(b.state, AiState::Idle);
        for _ in 0..40 { b.think(Vec3::ZERO, None, DT); }
        assert_eq!(b.state, AiState::Patrol);
        let v = b.think(Vec3::ZERO, None, DT);
        assert!(v.x > 0.0, "walks toward first waypoint");
        b.think(Vec3::ZERO, Some(Vec3::new(3.0, 0.0, 0.0)), DT);
        assert_eq!(b.state, AiState::Chase);
        b.think(Vec3::ZERO, Some(Vec3::new(50.0, 0.0, 0.0)), DT);
        assert_eq!(b.state, AiState::Cooldown);
        for _ in 0..130 { b.think(Vec3::ZERO, None, DT); }
        assert_eq!(b.state, AiState::Patrol);
    }
    #[test]
    fn chase_that_reaches_player_counts_a_catch() {
        let mut b = Brain::guard(vec![]);
        b.think(Vec3::ZERO, Some(Vec3::new(2.0, 0.0, 0.0)), DT);
        b.think(Vec3::ZERO, Some(Vec3::new(0.5, 0.0, 0.0)), DT);
        assert_eq!((b.state, b.catches), (AiState::Cooldown, 1));
    }
    #[test]
    fn trigger_fires_once_per_entry() {
        let mut t = Trigger::new(Vec3::splat(1.0));
        assert!(!t.update(Vec3::ZERO, Vec3::splat(3.0)));
        assert!(t.update(Vec3::ZERO, Vec3::ZERO));
        assert!(!t.update(Vec3::ZERO, Vec3::ZERO));
        t.update(Vec3::ZERO, Vec3::splat(3.0));
        assert!(t.update(Vec3::ZERO, Vec3::ZERO));
        assert_eq!(t.entered, 2);
    }
}
