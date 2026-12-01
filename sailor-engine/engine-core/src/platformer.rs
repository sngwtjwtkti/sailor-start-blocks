//! One small platformer: three platforms separated by gaps, goal zone at the end. Built on the same Sim as the demo.
use crate::{ecs::{BodyType, PlayerController, Renderable}, animation::Rig, sim::Sim};
use glam::Vec3;

/// (x_start, x_end) of each platform, top surface at y = 0.
pub const PLATFORMS: [(f32, f32); 4] = [(-4.0, 6.0), (8.5, 13.0), (16.5, 21.0), (24.0, 32.0)];
pub const GOAL_X: f32 = 29.0;

pub fn level() -> Sim {
    let mut s = Sim::empty();
    for (a, b) in PLATFORMS {
        let (cx, hx) = ((a + b) / 2.0, (b - a) / 2.0);
        s.spawn_box(Vec3::new(cx, -0.5, 0.0), Vec3::new(hx, 0.5, 2.0), BodyType::Static, [0.5, 0.62, 0.38, 1.0]);
    }
    let p = s.spawn_box(Vec3::new(0.0, 0.95, 0.0), Vec3::new(0.4, 0.9, 0.4), BodyType::dynamic(70.0, 0.0, 0.0), [0.2, 0.45, 0.95, 1.0]);
    s.ecs.players.insert(p, PlayerController { move_speed: 6.0, jump_speed: 8.5 });
    s.ecs.renderables.insert(p, Renderable { mesh_id: 3, material_id: 3, color: [0.23, 0.55, 0.96, 1.0] });
    s.rigs.insert(p, Rig::humanoid());
    s.player = Some(p);
    s.spawn_trigger(Vec3::new(GOAL_X, 1.0, 0.0), Vec3::new(1.0, 1.5, 2.0));
    s
}

/// Gaps between consecutive platforms, in metres.
pub fn gaps() -> Vec<f32> { PLATFORMS.windows(2).map(|w| w[1].0 - w[0].1).collect() }
/// Edge x of each platform that precedes a gap.
pub fn edges() -> Vec<f32> { PLATFORMS.windows(2).map(|w| w[0].1).collect() }
/// Flat-ground jump distance for the controller's speed and gravity (no assist), metres.
pub fn max_jump_distance(s: &Sim) -> f32 { 6.0 * 2.0 * 8.5 / s.gravity.abs() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn level_builds_and_player_stands() {
        let mut s = level(); for _ in 0..30 { s.step(); }
        assert!(s.player_pos().y > 0.8 && s.player_pos().y < 1.1, "{:?}", s.player_pos());
    }
    #[test]
    fn every_gap_is_clearable_with_margin() {
        let s = level(); let max = max_jump_distance(&s);
        for g in gaps() { assert!(g < 0.8 * max, "gap {g} vs reach {max}"); }
    }
}
