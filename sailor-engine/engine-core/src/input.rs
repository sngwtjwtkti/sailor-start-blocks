//! Input: keyboard, gamepad, virtual touch stick and buttons, rebinding with conflict detection, conversion to sim input.
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Binding { Key(String), PadButton(String) }
#[derive(Clone, Copy, Debug, PartialEq)] pub enum Phase { Down, Move, Up }
#[derive(Clone, Debug)]
pub enum Raw { KeyDown(String), KeyUp(String), PadButton(String, bool), PadAxis(String, f32), Touch { id: u32, pos: Vec2, phase: Phase } }

/// Radial deadzone that rescales so the output still reaches 1.0.
pub fn radial_deadzone(v: Vec2, dz: f32) -> Vec2 { let l = v.length(); if l < dz { Vec2::ZERO } else { v / l * ((l - dz) / (1.0 - dz)).min(1.0) } }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InputMap { pub binds: BTreeMap<String, Vec<Binding>> }
impl Default for InputMap {
    fn default() -> Self {
        let k = |s: &str| Binding::Key(s.into()); let b = |s: &str| Binding::PadButton(s.into());
        Self { binds: [("move_up", vec![k("KeyW"), k("ArrowUp")]), ("move_down", vec![k("KeyS"), k("ArrowDown")]), ("move_left", vec![k("KeyA"), k("ArrowLeft")]), ("move_right", vec![k("KeyD"), k("ArrowRight")]),
            ("jump", vec![k("Space"), b("South")]), ("sprint", vec![k("ShiftLeft"), b("RightTrigger")])].into_iter().map(|(a, v)| (a.to_string(), v)).collect() }
    }
}
impl InputMap {
    /// Replace the action's binding of the same device kind. Refuses (naming the other action) if the key is already used.
    pub fn rebind(&mut self, action: &str, nb: Binding) -> Result<(), String> {
        if let Some((a, _)) = self.binds.iter().find(|(a, v)| a.as_str() != action && v.contains(&nb)) { return Err(format!("already bound to '{a}'")); }
        let list = self.binds.get_mut(action).ok_or_else(|| format!("unknown action '{action}'"))?;
        list.retain(|b| std::mem::discriminant(b) != std::mem::discriminant(&nb)); list.push(nb); Ok(())
    }
    pub fn to_json(&self) -> String { serde_json::to_string(self).unwrap_or_default() }
    pub fn from_json(s: &str) -> Result<Self, String> { serde_json::from_str(s).map_err(|e| e.to_string()) }
}

#[derive(Clone, Debug)]
pub struct VirtualStick { pub region_max_x: f32, pub radius: f32, id: Option<u32>, origin: Vec2, pub value: Vec2 }
impl VirtualStick {
    pub fn new(region_max_x: f32, radius: f32) -> Self { Self { region_max_x, radius, id: None, origin: Vec2::ZERO, value: Vec2::ZERO } }
    fn handle(&mut self, id: u32, pos: Vec2, ph: Phase) {
        match ph {
            Phase::Down if self.id.is_none() && pos.x <= self.region_max_x => { self.id = Some(id); self.origin = pos; self.value = Vec2::ZERO; }
            Phase::Move if self.id == Some(id) => { let d = ((pos - self.origin) / self.radius).clamp_length_max(1.0); self.value = Vec2::new(d.x, -d.y); }
            Phase::Up if self.id == Some(id) => { self.id = None; self.value = Vec2::ZERO; }
            _ => {}
        }
    }
}
#[derive(Clone, Debug)]
pub struct TouchButton { pub action: String, pub center: Vec2, pub r: f32, id: Option<u32> }
impl TouchButton { pub fn new(action: &str, center: Vec2, r: f32) -> Self { Self { action: action.into(), center, r, id: None } } }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame { pub move_vec: Vec2, pub pressed: BTreeSet<String>, pub just_pressed: BTreeSet<String> }

#[derive(Clone, Debug)]
pub struct InputState { pub map: InputMap, keys: BTreeSet<String>, pad: BTreeSet<String>, axes: BTreeMap<String, f32>, pub stick: VirtualStick, pub buttons: Vec<TouchButton>, prev: BTreeSet<String> }
impl InputState {
    pub fn new(map: InputMap, stick: VirtualStick, buttons: Vec<TouchButton>) -> Self {
        Self { map, keys: BTreeSet::new(), pad: BTreeSet::new(), axes: BTreeMap::new(), stick, buttons, prev: BTreeSet::new() }
    }
    pub fn feed(&mut self, r: Raw) {
        match r {
            Raw::KeyDown(k) => { self.keys.insert(k); } Raw::KeyUp(k) => { self.keys.remove(&k); }
            Raw::PadButton(b, down) => { if down { self.pad.insert(b); } else { self.pad.remove(&b); } }
            Raw::PadAxis(a, v) => { self.axes.insert(a, v); }
            Raw::Touch { id, pos, phase } => {
                self.stick.handle(id, pos, phase);
                for b in &mut self.buttons {
                    match phase { Phase::Down if b.id.is_none() && pos.distance(b.center) <= b.r => b.id = Some(id), Phase::Up if b.id == Some(id) => b.id = None, _ => {} }
                }
            }
        }
    }
    fn held(&self, b: &Binding) -> bool { match b { Binding::Key(k) => self.keys.contains(k), Binding::PadButton(p) => self.pad.contains(p) } }
    fn action_down(&self, a: &str) -> bool {
        self.map.binds.get(a).is_some_and(|v| v.iter().any(|b| self.held(b))) || self.buttons.iter().any(|b| b.action == a && b.id.is_some())
    }
    /// Snapshot for this tick; call once per fixed step.
    pub fn frame(&mut self) -> Frame {
        let axis = |p: &str, n: &str| self.action_down(p) as i32 as f32 - self.action_down(n) as i32 as f32;
        let kb = Vec2::new(axis("move_right", "move_left"), axis("move_up", "move_down")).clamp_length_max(1.0);
        let pad = radial_deadzone(Vec2::new(self.axes.get("LeftX").copied().unwrap_or(0.0), self.axes.get("LeftY").copied().unwrap_or(0.0)), 0.15);
        let move_vec = [kb, pad, self.stick.value].into_iter().max_by(|a, b| a.length().total_cmp(&b.length())).unwrap_or(Vec2::ZERO);
        let pressed: BTreeSet<String> = self.map.binds.keys().filter(|a| self.action_down(a)).cloned()
            .chain(self.buttons.iter().filter(|b| b.id.is_some()).map(|b| b.action.clone())).collect();
        let just_pressed = pressed.difference(&self.prev).cloned().collect(); self.prev = pressed.clone();
        Frame { move_vec, pressed, just_pressed }
    }
}

pub fn to_sim_input(f: &Frame, cam_yaw: f32) -> crate::sim::Input {
    crate::sim::Input { guard: f.pressed.contains("guard"), move_input: f.move_vec, jump_queued: f.just_pressed.contains("jump"), sprint: f.pressed.contains("sprint"), cam_yaw, jump_released: !f.pressed.contains("jump"), dash_queued: f.just_pressed.contains("dash") }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> InputState { InputState::new(InputMap::default(), VirtualStick::new(400.0, 80.0), vec![TouchButton::new("jump", Vec2::new(700.0, 300.0), 50.0)]) }
    #[test]
    fn wasd_makes_a_unit_vector_and_diagonals_are_not_faster() {
        let mut s = state(); s.feed(Raw::KeyDown("KeyW".into())); assert_eq!(s.frame().move_vec, Vec2::Y);
        s.feed(Raw::KeyDown("KeyD".into())); let v = s.frame().move_vec; assert!((v.length() - 1.0).abs() < 1e-5 && v.x > 0.0 && v.y > 0.0);
    }
    #[test]
    fn deadzone_removes_drift_and_still_reaches_full_range() {
        assert_eq!(radial_deadzone(Vec2::new(0.1, 0.05), 0.15), Vec2::ZERO); assert!((radial_deadzone(Vec2::X, 0.15).length() - 1.0).abs() < 1e-5);
        let mut s = state(); s.feed(Raw::PadAxis("LeftX".into(), 0.1)); assert_eq!(s.frame().move_vec, Vec2::ZERO);
    }
    #[test]
    fn virtual_stick_follows_the_thumb_and_releases() {
        let mut s = state();
        s.feed(Raw::Touch { id: 1, pos: Vec2::new(100.0, 300.0), phase: Phase::Down }); s.feed(Raw::Touch { id: 1, pos: Vec2::new(140.0, 260.0), phase: Phase::Move });
        let v = s.frame().move_vec; assert!((v.x - 0.5).abs() < 1e-5 && (v.y - 0.5).abs() < 1e-5, "{v:?}");
        s.feed(Raw::Touch { id: 1, pos: Vec2::new(900.0, 0.0), phase: Phase::Move }); assert!((s.frame().move_vec.length() - 1.0).abs() < 1e-5, "clamped to radius");
        s.feed(Raw::Touch { id: 1, pos: Vec2::ZERO, phase: Phase::Up }); assert_eq!(s.frame().move_vec, Vec2::ZERO);
        s.feed(Raw::Touch { id: 2, pos: Vec2::new(600.0, 300.0), phase: Phase::Down }); assert_eq!(s.stick.value, Vec2::ZERO, "right-side touches never grab the stick");
    }
    #[test]
    fn just_pressed_is_an_edge_and_touch_buttons_work() {
        let mut s = state(); s.feed(Raw::Touch { id: 3, pos: Vec2::new(710.0, 310.0), phase: Phase::Down });
        let a = s.frame(); assert!(a.just_pressed.contains("jump") && a.pressed.contains("jump"));
        let b = s.frame(); assert!(!b.just_pressed.contains("jump") && b.pressed.contains("jump"));
        s.feed(Raw::Touch { id: 3, pos: Vec2::ZERO, phase: Phase::Up }); assert!(s.frame().pressed.is_empty());
    }
    #[test]
    fn keyboard_and_pad_both_trigger_jump_and_convert_to_sim_input() {
        let mut s = state(); s.feed(Raw::PadButton("South".into(), true)); let f = s.frame(); let i = to_sim_input(&f, 0.5);
        assert!(i.jump_queued && !i.sprint && i.cam_yaw == 0.5);
        s.feed(Raw::PadButton("South".into(), false)); s.feed(Raw::KeyDown("ShiftLeft".into())); assert!(to_sim_input(&s.frame(), 0.0).sprint);
    }
    #[test]
    fn rebinding_detects_conflicts_and_survives_json() {
        let mut m = InputMap::default();
        assert!(m.rebind("jump", Binding::Key("KeyW".into())).unwrap_err().contains("move_up"));
        m.rebind("jump", Binding::Key("KeyJ".into())).unwrap();
        assert!(m.binds["jump"].contains(&Binding::Key("KeyJ".into())) && !m.binds["jump"].contains(&Binding::Key("Space".into())) && m.binds["jump"].contains(&Binding::PadButton("South".into())));
        assert_eq!(InputMap::from_json(&m.to_json()).unwrap(), m); assert!(m.rebind("fly", Binding::Key("KeyF".into())).is_err());
    }
}
