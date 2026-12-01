//! Input recording and exact replay. A recording plus the same build reproduces the same world, bit for bit.
use crate::sim::{Input, Sim};
use glam::Vec2;
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct InputFrame { pub mx: f32, pub my: f32, pub jump: bool, pub sprint: bool, pub yaw: f32 }
impl InputFrame {
    pub fn capture(i: &Input) -> Self { Self { mx: i.move_input.x, my: i.move_input.y, jump: i.jump_queued, sprint: i.sprint, yaw: i.cam_yaw } }
    pub fn apply(&self, i: &mut Input) { i.move_input = Vec2::new(self.mx, self.my); i.jump_queued = self.jump; i.sprint = self.sprint; i.cam_yaw = self.yaw; }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Recording { pub frames: Vec<InputFrame> }
impl Recording {
    pub fn to_json(&self) -> String { serde_json::to_string(self).unwrap_or_default() }
    pub fn from_json(s: &str) -> Result<Self, String> { serde_json::from_str(s).map_err(|e| e.to_string()) }
}

/// Run `make()` fresh and feed it the recording; returns the final world fingerprint.
pub fn replay(rec: &Recording, make: impl Fn() -> Sim) -> u64 {
    let mut s = make();
    for f in &rec.frames { f.apply(&mut s.input); s.step(); }
    crate::bot_qa::fingerprint(&s)
}
