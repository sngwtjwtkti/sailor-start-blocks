//! Conversation camera: when somebody speaks to the player (or the player speaks), the view glides over the listener's shoulder onto the speaker's face with
//! a portrait lens, and back again when the talk is over or the player walks off.
use crate::{camera::Camera, sim::Sim};
use glam::Vec3;
#[derive(Clone, Debug, Default)]
pub struct Dialogue { lens: Option<f32>, blend: f32, shot: Option<(Vec3, Vec3)>, hold: f32 }
pub const LENS: f32 = 21.0;
impl Dialogue {
    /// Where to stand and what to frame for a speaker and a listener (eye positions).
    pub fn frame(speaker: Vec3, listener: Vec3) -> (Vec3, Vec3) {
        let d = Vec3::new(speaker.x - listener.x, 0.0, speaker.z - listener.z); let gap = d.length(); let d = d.normalize_or(Vec3::NEG_Z); let side = d.cross(Vec3::Y);
        let back = 0.75 + (1.9 - gap).max(0.0); (listener - d * back + side * 0.46 + Vec3::Y * 0.06, speaker + side * 0.08 - Vec3::Y * 0.10)
    }
    /// Call after the follow camera has placed `cam`.
    pub fn update(&mut self, s: &Sim, dt: f32, cam: &mut Camera) {
        let Some(me) = s.player else { return }; let eye = |e| { let l = s.actors.get(e)?; Some(s.ecs.transforms.get(e)?.position + Vec3::Y * (l.actor.eye_height() - l.foot)) }; let Some(mine) = eye(me) else { return };
        let other = s.ecs.entities().filter(|&e| e != me).filter_map(|e| Some((s.actors.get(e)?.features.line.is_some(), eye(e)?))).filter(|(_, p)| p.distance(mine) < 5.0);
        let i_speak = s.actors.get(me).is_some_and(|l| l.features.line.is_some()); let busy = { let v = s.player_velocity(); Vec3::new(v.x, 0.0, v.z).length() > 1.2 };
        let near = other.filter(|o| o.0 || i_speak).min_by(|a, b| (!a.0, a.1.distance(mine)).partial_cmp(&(!b.0, b.1.distance(mine))).unwrap_or(std::cmp::Ordering::Equal));
        match near { Some((they, p)) if !busy => { let want = if they { Self::frame(p, mine) } else { Self::frame(mine, p) };
                self.shot = Some(match self.shot { Some((a, b)) if a.distance(want.0) < 1.2 => { let k = 1.0 - (-6.0 * dt).exp(); (a.lerp(want.0, k), b.lerp(want.1, k)) } _ => want }); self.hold = 0.7; }
            _ => self.hold = if busy { 0.0 } else { self.hold - dt } }
        let to = (self.hold > 0.0) as u32 as f32; self.blend += (to - self.blend).clamp(-dt / 0.55, dt / 0.75); if self.blend <= 0.0 { self.shot = None; if let Some(f) = self.lens.take() { cam.fov_y = f; } return; }
        let wide = *self.lens.get_or_insert(cam.fov_y);
        if let Some((e, t)) = self.shot { let k = self.blend * self.blend * (3.0 - 2.0 * self.blend); cam.eye = cam.eye.lerp(e, k); cam.target = cam.target.lerp(t, k); cam.fov_y = wide + (LENS.to_radians() - wide) * k; }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn the_speaker_is_framed_past_the_listener() {
        for (s, l) in [(Vec3::new(0.0, 1.6, -2.0), Vec3::new(0.0, 1.6, 0.0)), (Vec3::new(3.0, 1.7, 1.0), Vec3::new(1.5, 1.5, 0.0))] { let (e, t) = Dialogue::frame(s, l); let f = (t - e).normalize(); let a = f.dot((s - e).normalize()).acos().to_degrees(); assert!(a < 6.0, "speaker {a} degrees off centre");
            let b = f.dot((l - e).normalize()).acos().to_degrees(); assert!(b > 15.0, "listener {b} degrees off centre would block the view"); assert!((1.7..4.0).contains(&e.distance(s))); }
    }
}
