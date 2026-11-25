//! Versioned, deterministic world snapshots (JSON) that save and restore a `Sim`.
use crate::{ai::{Brain, Pickup, Trigger}, animation::Rig, ecs::*, sim::Sim, streaming::{ChunkCoord, Streamer}};
use serde::{Deserialize, Serialize};

pub const SCENE_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntitySpec {
    pub transform: Option<Transform>, pub velocity: Option<Velocity>, pub collider: Option<Collider>, pub body: Option<BodyType>,
    pub renderable: Option<Renderable>, pub player: Option<PlayerController>, pub rig: bool,
    pub brain: Option<Brain>, pub pickup: Option<Pickup>, pub trigger: Option<Trigger>, pub chunk: Option<ChunkCoord>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraSpec { pub yaw: f32 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StreamSpec { pub chunk_size: f32, pub radius: i32 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneSpec {
    pub version: u32, pub gravity: f32, pub time_scale: f32, pub score: u32,
    /// Index into `entities` of the controlled player.
    pub player: Option<usize>, pub camera: CameraSpec, pub streaming: StreamSpec, pub entities: Vec<EntitySpec>,
    /// Optional verified economy snapshot (wallets, entitlements, ledger); validated by ledger replay on load.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub economy: Option<serde_json::Value>,
}

#[derive(Debug)]
pub enum SceneError { Json(serde_json::Error), Version(u32), BadPlayer(usize), Economy(String) }
impl std::fmt::Display for SceneError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self { Self::Json(e) => write!(f, "invalid scene json: {e}"), Self::Version(v) => write!(f, "unsupported scene version {v}"),
            Self::BadPlayer(i) => write!(f, "player index {i} out of range"), Self::Economy(e) => write!(f, "invalid scene economy: {e}") }
    }
}

impl SceneSpec {
    /// Entities are written in slot order, so the same world always produces the same bytes.
    pub fn capture(s: &Sim) -> Self {
        let mut player = None;
        let entities = s.ecs.entities().enumerate().map(|(i, e)| {
            if s.player == Some(e) { player = Some(i); }
            EntitySpec {
                transform: s.ecs.transforms.get(e).copied(), velocity: s.ecs.velocities.get(e).copied(),
                collider: s.ecs.colliders.get(e).copied(), body: s.ecs.bodies.get(e).copied(),
                renderable: s.ecs.renderables.get(e).copied(), player: s.ecs.players.get(e).copied(), rig: s.rigs.get(e).is_some(),
                brain: s.brains.get(e).cloned(), pickup: s.pickups.get(e).copied(), trigger: s.triggers.get(e).copied(), chunk: s.chunks.get(e).copied(),
            }
        }).collect();
        Self { version: SCENE_VERSION, gravity: s.gravity, time_scale: s.time_scale, score: s.score, player,
            camera: CameraSpec { yaw: s.input.cam_yaw }, streaming: StreamSpec { chunk_size: s.streamer.chunk_size, radius: s.streamer.radius }, entities, economy: None }
    }
    pub fn instantiate(&self) -> Result<Sim, SceneError> {
        if self.version != SCENE_VERSION { return Err(SceneError::Version(self.version)); }
        if let Some(p) = self.player { if p >= self.entities.len() { return Err(SceneError::BadPlayer(p)); } }
        let mut s = Sim::empty();
        s.gravity = self.gravity; s.time_scale = self.time_scale; s.score = self.score; s.input.cam_yaw = self.camera.yaw;
        s.streamer = Streamer::new(self.streaming.chunk_size, self.streaming.radius);
        for (i, spec) in self.entities.iter().enumerate() {
            let e = s.ecs.spawn();
            if let Some(v) = spec.transform { s.ecs.transforms.insert(e, v); }
            if let Some(v) = spec.velocity { s.ecs.velocities.insert(e, v); }
            if let Some(v) = spec.collider { s.ecs.colliders.insert(e, v); }
            if let Some(v) = spec.body { s.ecs.bodies.insert(e, v); }
            if let Some(v) = spec.renderable { s.ecs.renderables.insert(e, v); }
            if let Some(v) = spec.player { s.ecs.players.insert(e, v); }
            if spec.rig { s.rigs.insert(e, Rig::humanoid()); }
            if let Some(v) = spec.brain.clone() { s.brains.insert(e, v); }
            if let Some(v) = spec.pickup { s.pickups.insert(e, v); }
            if let Some(v) = spec.trigger { s.triggers.insert(e, v); }
            if let Some(v) = spec.chunk { s.chunks.insert(e, v); }
            if self.player == Some(i) { s.player = Some(e); }
        }
        let focus = s.player_pos(); s.streamer.update(focus);
        Ok(s)
    }
    pub fn to_json(&self) -> String { serde_json::to_string_pretty(self).expect("scene serializes") }
    pub fn from_json(text: &str) -> Result<Self, SceneError> {
        let spec: Self = serde_json::from_str(text).map_err(SceneError::Json)?;
        spec.economy()?; // a tampered wallet rejects the whole scene
        Ok(spec)
    }
    pub fn with_economy(mut self, e: &crate::monetization::Economy) -> Self {
        self.economy = Some(serde_json::from_str(&e.snapshot()).expect("economy snapshot is json")); self
    }
    /// Restores the embedded economy through ledger replay; None when the scene carries none.
    pub fn economy(&self) -> Result<Option<crate::monetization::Economy>, SceneError> {
        match &self.economy {
            None => Ok(None),
            Some(v) => crate::monetization::Economy::restore(&v.to_string()).map(Some).map_err(|e| SceneError::Economy(format!("{e:?}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn save_load_round_trip_preserves_world_and_future() {
        let mut a = Sim::demo();
        a.input.move_input = glam::Vec2::new(0.3, 1.0);
        for _ in 0..40 { a.step(); }
        let json = SceneSpec::capture(&a).to_json();
        let mut b = SceneSpec::from_json(&json).unwrap().instantiate().unwrap();
        assert_eq!(SceneSpec::capture(&b), SceneSpec::capture(&a));
        assert_eq!(SceneSpec::capture(&b).to_json(), json, "byte-identical re-save");
        b.input = a.input;
        for _ in 0..60 { a.step(); b.step(); }
        assert_eq!(SceneSpec::capture(&a), SceneSpec::capture(&b), "deterministic after reload");
    }
    #[test]
    fn rejects_unknown_version_and_bad_player() {
        let mut spec = SceneSpec::capture(&Sim::demo());
        spec.version = 99;
        assert!(matches!(spec.instantiate(), Err(SceneError::Version(99))));
        spec.version = SCENE_VERSION; spec.player = Some(10_000);
        assert!(matches!(spec.instantiate(), Err(SceneError::BadPlayer(_))));
        assert!(SceneSpec::from_json("{not json").is_err());
    }

    #[test]
    fn scene_carries_verified_economy_and_rejects_tampered_wallets() {
        use crate::monetization::{Economy, Item};
        let mut e = Economy::new(vec![Item { id: "cape".into(), price_coins: 50 }], 3000);
        e.grant_ad_reward("ava", "tok1", 1).unwrap();
        let json = SceneSpec::capture(&Sim::demo()).with_economy(&e).to_json();
        let back = SceneSpec::from_json(&json).unwrap();
        assert_eq!(back.to_json(), json, "byte-identical re-save with economy");
        let eco = back.economy().unwrap().unwrap();
        assert_eq!(eco.balance("ava"), e.balance("ava"));
        let bal = e.balance("ava");
        let forged = json.replacen(&format!("\"ava\": {bal}"), "\"ava\": 999999", 1);
        assert_ne!(forged, json);
        assert!(matches!(SceneSpec::from_json(&forged), Err(SceneError::Economy(_))));
        assert!(SceneSpec::capture(&Sim::demo()).economy().unwrap().is_none());
        assert!(!SceneSpec::capture(&Sim::demo()).to_json().contains("economy"), "old scenes unchanged");
    }
}
