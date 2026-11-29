//! Phase 0: deterministic simulation core. Fixed-timestep accumulator, ChaCha8 PRNG, an event bus,
//! a physics + scripted-entity world on Rapier, and a canonical state hash used by the exit gate.
//! Coordinates are right-handed Y-up, 1 unit = 1 metre.
use rand_chacha::ChaCha8Rng;
use rand_core::{RngCore, SeedableRng};
use rapier3d::prelude::{ColliderBuilder, PhysicsWorld, RigidBodyBuilder, RigidBodyHandle, Vector};
use sha2::{Digest, Sha256};

/// Strict accumulator loop: simulation advances in whole fixed steps, rendering interpolates by `alpha`.
#[derive(Debug, Clone)]
pub struct FixedClock { pub dt_nanos: u64, accumulator: u64, pub tick: u64 }
impl FixedClock {
    pub fn new(hz: u32) -> Self { assert!(hz > 0); Self { dt_nanos: 1_000_000_000 / hz as u64, accumulator: 0, tick: 0 } }
    /// Feeds wall-clock time; returns how many fixed steps to run and the render interpolation alpha.
    pub fn advance(&mut self, frame_nanos: u64) -> (u32, f32) {
        // Clamp so a long hitch cannot cause a death spiral of catch-up steps.
        self.accumulator += frame_nanos.min(self.dt_nanos * 8);
        let mut steps = 0;
        while self.accumulator >= self.dt_nanos { self.accumulator -= self.dt_nanos; self.tick += 1; steps += 1; }
        (steps, self.accumulator as f32 / self.dt_nanos as f32)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event { Spawned(u32), Kicked { entity: u32, impulse: [f32; 3] }, Landed(u32) }

#[derive(Default)]
pub struct EventBus { queue: Vec<(u64, Event)> }
impl EventBus {
    pub fn push(&mut self, tick: u64, e: Event) { self.queue.push((tick, e)); }
    pub fn drain(&mut self) -> Vec<(u64, Event)> { std::mem::take(&mut self.queue) }
    pub fn len(&self) -> usize { self.queue.len() }
}

pub struct Entity { pub id: u32, pub body: RigidBodyHandle, pub kick_every: u64, pub grounded: bool }

/// Physics + scripted entities. The "script" is a deterministic behaviour that periodically kicks its
/// entity with a PRNG-chosen impulse, standing in for gameplay logic until Phase 3 scripting lands.
pub struct SimWorld {
    pub physics: PhysicsWorld,
    pub entities: Vec<Entity>,
    pub rng: ChaCha8Rng,
    pub tick: u64,
    pub bus: EventBus,
}

impl SimWorld {
    pub fn new(seed: u64, entity_count: u32, hz: u32) -> Self {
        let mut physics = PhysicsWorld::new();
        physics.gravity = Vector::new(0.0, -9.81, 0.0);
        physics.integration_parameters.dt = 1.0 / hz as f32;
        let ground = physics.insert_body(RigidBodyBuilder::fixed());
        physics.insert_collider(ColliderBuilder::cuboid(100.0, 0.5, 100.0).translation(Vector::new(0.0, -0.5, 0.0)), Some(ground));
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let mut entities = Vec::new();
        let mut bus = EventBus::default();
        for id in 0..entity_count {
            let x = (rng.next_u32() % 2000) as f32 / 100.0 - 10.0;
            let z = (rng.next_u32() % 2000) as f32 / 100.0 - 10.0;
            let y = 1.0 + (rng.next_u32() % 500) as f32 / 100.0;
            let body = physics.insert_body(RigidBodyBuilder::dynamic().translation(Vector::new(x, y, z)));
            physics.insert_collider(ColliderBuilder::ball(0.5).restitution(0.4), Some(body));
            entities.push(Entity { id, body, kick_every: 30 + (rng.next_u32() % 90) as u64, grounded: false });
            bus.push(0, Event::Spawned(id));
        }
        Self { physics, entities, rng, tick: 0, bus }
    }

    pub fn step(&mut self) {
        self.tick += 1;
        for i in 0..self.entities.len() {
            let (id, handle, every) = (self.entities[i].id, self.entities[i].body, self.entities[i].kick_every);
            if self.tick % every == 0 {
                let impulse = [
                    (self.rng.next_u32() % 200) as f32 / 100.0 - 1.0,
                    (self.rng.next_u32() % 300) as f32 / 100.0,
                    (self.rng.next_u32() % 200) as f32 / 100.0 - 1.0,
                ];
                if let Some(body) = self.physics.bodies.get_mut(handle) {
                    body.apply_impulse(Vector::new(impulse[0], impulse[1], impulse[2]), true);
                }
                self.bus.push(self.tick, Event::Kicked { entity: id, impulse });
            }
        }
        self.physics.step();
        for i in 0..self.entities.len() {
            let y = self.physics.bodies.get(self.entities[i].body).map_or(0.0, |b| b.translation().y);
            let grounded = y < 0.55;
            if grounded && !self.entities[i].grounded { let id = self.entities[i].id; self.bus.push(self.tick, Event::Landed(id)); }
            self.entities[i].grounded = grounded;
        }
    }

    /// Canonical hash of everything that defines simulation state: tick, PRNG position, every body's
    /// exact bit pattern. Two runs with the same seed must produce identical hashes.
    pub fn state_hash(&self) -> String {
        let mut h = Sha256::new();
        h.update(self.tick.to_le_bytes());
        h.update(self.rng.get_word_pos().to_le_bytes());
        for e in &self.entities {
            if let Some(b) = self.physics.bodies.get(e.body) {
                let (t, r, v, w) = (b.translation(), b.rotation(), b.linvel(), b.angvel());
                for f in [t.x, t.y, t.z, r.x, r.y, r.z, r.w, v.x, v.y, v.z, w.x, w.y, w.z] { h.update(f.to_bits().to_le_bytes()); }
            }
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// Phase 0 exit gate: run `ticks` twice from the same seed and compare the final and periodic hashes.
pub struct GateReport { pub ticks: u64, pub run_a: String, pub run_b: String, pub checkpoints_equal: bool, pub identical: bool, pub events: usize }

pub fn determinism_gate(seed: u64, ticks: u64, entities: u32, hz: u32) -> GateReport {
    let run = |seed: u64| {
        let mut w = SimWorld::new(seed, entities, hz);
        let mut cps = Vec::new();
        for t in 1..=ticks { w.step(); if t % 500 == 0 { cps.push(w.state_hash()); } }
        (w.state_hash(), cps, w.bus.len())
    };
    let (a, ca, ev) = run(seed); let (b, cb, _) = run(seed);
    GateReport { ticks, identical: a == b, checkpoints_equal: ca == cb, run_a: a, run_b: b, events: ev }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_runs_whole_steps_and_clamps_hitches() {
        let mut c = FixedClock::new(60);
        let (s, a) = c.advance(c.dt_nanos * 2 + c.dt_nanos / 2);
        assert_eq!(s, 2); assert!((a - 0.5).abs() < 0.01);
        let (s, _) = c.advance(10_000_000_000); assert_eq!(s, 8, "a hitch must not cause a catch-up spiral");
    }
    #[test]
    fn same_seed_is_byte_identical_and_different_seed_differs() {
        let r = determinism_gate(42, 2000, 24, 60);
        assert!(r.identical && r.checkpoints_equal, "{} vs {}", r.run_a, r.run_b);
        let other = { let mut w = SimWorld::new(43, 24, 60); for _ in 0..2000 { w.step(); } w.state_hash() };
        assert_ne!(other, r.run_a);
    }
    #[test]
    fn events_are_ordered_by_tick() {
        let mut w = SimWorld::new(1, 8, 60); for _ in 0..300 { w.step(); }
        let ev = w.bus.drain(); assert!(ev.windows(2).all(|p| p[0].0 <= p[1].0)); assert!(!ev.is_empty());
    }
}
