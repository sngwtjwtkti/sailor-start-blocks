//! Minimal typed-component ECS with generational entity handles.
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, PartialEq, Eq, Debug, Hash)]
pub struct EntityId { pub index: u32, pub generation: u32 }

#[derive(Copy, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Transform { pub position: Vec3, pub rotation: Quat, pub scale: Vec3 }
impl Transform {
    pub fn at(position: Vec3) -> Self { Self { position, rotation: Quat::IDENTITY, scale: Vec3::ONE } }
    pub fn scaled(mut self, s: Vec3) -> Self { self.scale = s; self }
    pub fn model_matrix(&self) -> Mat4 { Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.position) }
}

#[derive(Copy, Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Velocity { pub linear: Vec3, pub angular: Vec3 }

#[derive(Copy, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Collider { Aabb { half_extents: Vec3 }, Sphere { radius: f32 } }

#[derive(Copy, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum BodyType { Static, Kinematic, Dynamic { mass: f32, restitution: f32, friction: f32, grounded: bool } }
impl BodyType {
    pub fn dynamic(mass: f32, restitution: f32, friction: f32) -> Self { Self::Dynamic { mass, restitution, friction, grounded: false } }
    pub fn grounded(&self) -> bool { matches!(self, Self::Dynamic { grounded: true, .. }) }
}

#[derive(Copy, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Renderable { pub mesh_id: u32, pub material_id: u32, pub color: [f32; 4] }

#[derive(Copy, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PlayerController { pub move_speed: f32, pub jump_speed: f32 }

/// Dense per-component storage indexed by entity slot; generation guards stale handles.
pub struct Storage<T> { slots: Vec<Option<(u32, T)>> }
impl<T> Default for Storage<T> { fn default() -> Self { Self { slots: Vec::new() } } }
impl<T> Storage<T> {
    pub fn insert(&mut self, e: EntityId, v: T) {
        let i = e.index as usize;
        if self.slots.len() <= i { self.slots.resize_with(i + 1, || None); }
        self.slots[i] = Some((e.generation, v));
    }
    pub fn get(&self, e: EntityId) -> Option<&T> {
        match self.slots.get(e.index as usize) { Some(Some((g, v))) if *g == e.generation => Some(v), _ => None }
    }
    pub fn get_mut(&mut self, e: EntityId) -> Option<&mut T> {
        match self.slots.get_mut(e.index as usize) { Some(Some((g, v))) if *g == e.generation => Some(v), _ => None }
    }
    pub fn remove(&mut self, e: EntityId) -> Option<T> {
        let s = self.slots.get_mut(e.index as usize)?;
        if matches!(s, Some((g, _)) if *g == e.generation) { s.take().map(|(_, v)| v) } else { None }
    }
}

#[derive(Default)]
pub struct Ecs {
    generations: Vec<u32>,
    alive: Vec<bool>,
    free: Vec<u32>,
    pub transforms: Storage<Transform>,
    pub velocities: Storage<Velocity>,
    pub colliders: Storage<Collider>,
    pub bodies: Storage<BodyType>,
    pub renderables: Storage<Renderable>,
    pub players: Storage<PlayerController>,
}

impl Ecs {
    pub fn new() -> Self { Self::default() }
    pub fn spawn(&mut self) -> EntityId {
        if let Some(i) = self.free.pop() {
            self.alive[i as usize] = true;
            EntityId { index: i, generation: self.generations[i as usize] }
        } else {
            self.generations.push(0); self.alive.push(true);
            EntityId { index: self.generations.len() as u32 - 1, generation: 0 }
        }
    }
    pub fn is_alive(&self, e: EntityId) -> bool {
        self.alive.get(e.index as usize).copied().unwrap_or(false) && self.generations[e.index as usize] == e.generation
    }
    pub fn despawn(&mut self, e: EntityId) -> bool {
        if !self.is_alive(e) { return false; }
        self.transforms.remove(e); self.velocities.remove(e); self.colliders.remove(e);
        self.bodies.remove(e); self.renderables.remove(e); self.players.remove(e);
        let i = e.index as usize;
        self.alive[i] = false; self.generations[i] += 1; self.free.push(e.index);
        true
    }
    pub fn entities(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.alive.iter().enumerate().filter(|(_, a)| **a)
            .map(|(i, _)| EntityId { index: i as u32, generation: self.generations[i] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_handles_cannot_touch_reused_slots() {
        let mut ecs = Ecs::new();
        let a = ecs.spawn();
        ecs.transforms.insert(a, Transform::at(Vec3::X));
        assert!(ecs.despawn(a));
        let b = ecs.spawn();
        assert_eq!(a.index, b.index);
        assert!(ecs.transforms.get(a).is_none() && ecs.transforms.get(b).is_none());
        assert!(!ecs.is_alive(a) && ecs.is_alive(b));
        assert_eq!(ecs.entities().count(), 1);
    }
}
