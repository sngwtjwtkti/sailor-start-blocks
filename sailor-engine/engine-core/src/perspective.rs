//! Perspective presets: one name sets camera mode, projection, lens, occlusion rule and movement lock together.
//! A perspective is data in the game file (`player.camera`), never engine code: Horizon picks a preset and may override single fields,
//! so hybrids (an orthographic side-scroller, a fixed-camera game with a wide lens) need no new engine work.
use crate::{camera::{Camera, FollowCamera, Mode}, camrig::ray_aabb, game::{CameraMode, CameraSpec, Project}, sim::DrawItem};
use glam::{Vec3, Vec4};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Preset { SideScroller, TopDown, Isometric, ThirdPerson, FirstPerson, FixedCam, RacingChase }

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Projection { Perspective, Orthographic }

/// Which world axis the player may not leave. `Z` is a side view (walk left/right/jump), `X` the same seen from the side of the stage.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LockAxis { #[default] None, X, Z }

/// What the camera does when something stands between it and the player.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Occlusion { None, PullIn, Fade }

/// A camera spec with the preset and every override folded in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resolved { pub mode: Mode, pub distance: Option<f32>, pub ortho: bool, pub fov_deg: f32, pub fixed_eye: Option<Vec3>, pub lock: LockAxis, pub occlusion: Occlusion }

pub const FADE_ALPHA: f32 = 0.28;
pub const DEFAULT_FIXED_EYE: Vec3 = Vec3::new(0.0, 7.0, 14.0);

fn base(preset: Option<Preset>, mode: CameraMode) -> Resolved {
    let m = |mode, distance, ortho, fov_deg, lock, occlusion| Resolved { mode, distance, ortho, fov_deg, fixed_eye: None, lock, occlusion };
    match preset {
        Some(Preset::SideScroller) => m(Mode::Side, None, false, 45.0, LockAxis::Z, Occlusion::None),
        Some(Preset::TopDown) => m(Mode::TopDown, None, false, 40.0, LockAxis::None, Occlusion::Fade),
        Some(Preset::Isometric) => m(Mode::Isometric, None, true, 30.0, LockAxis::None, Occlusion::Fade),
        Some(Preset::ThirdPerson) => m(Mode::Follow, None, false, 55.0, LockAxis::None, Occlusion::PullIn),
        Some(Preset::FirstPerson) => m(Mode::FirstPerson, None, false, 75.0, LockAxis::None, Occlusion::None),
        Some(Preset::FixedCam) => Resolved { fixed_eye: Some(DEFAULT_FIXED_EYE), ..m(Mode::Fixed, None, false, 50.0, LockAxis::None, Occlusion::None) },
        Some(Preset::RacingChase) => m(Mode::Follow, Some(7.0), false, 70.0, LockAxis::None, Occlusion::PullIn),
        None => match mode {
            CameraMode::Follow => m(Mode::Follow, None, false, 55.0, LockAxis::None, Occlusion::PullIn),
            CameraMode::TopDown => m(Mode::TopDown, None, false, 55.0, LockAxis::None, Occlusion::Fade),
            CameraMode::Side => m(Mode::Side, None, false, 55.0, LockAxis::None, Occlusion::None),
            CameraMode::Isometric => m(Mode::Isometric, None, false, 55.0, LockAxis::None, Occlusion::Fade),
            CameraMode::FirstPerson => m(Mode::FirstPerson, None, false, 55.0, LockAxis::None, Occlusion::None),
            CameraMode::Fixed => Resolved { fixed_eye: Some(DEFAULT_FIXED_EYE), ..m(Mode::Fixed, None, false, 55.0, LockAxis::None, Occlusion::None) },
        },
    }
}

/// Plain `mode` games (no preset) resolve exactly as they did before presets existed, except that wall pull-in now protects Follow.
pub fn resolve(c: &CameraSpec) -> Resolved {
    let mut r = base(c.preset, c.mode);
    if c.distance.is_some() { r.distance = c.distance; }
    if let Some(p) = c.projection { r.ortho = p == Projection::Orthographic; }
    if let Some(f) = c.fov { r.fov_deg = f; }
    if let Some(a) = c.at { r.fixed_eye = Some(Vec3::from_array(a)); }
    if let Some(l) = c.lock { r.lock = l; }
    if let Some(o) = c.occlusion { r.occlusion = o; }
    if r.mode != Mode::Fixed { r.fixed_eye = None; }
    r
}

/// Solid boxes (centre, half-extent) the camera must not sit behind: the arena walls and every authored obstacle.
pub fn occluders(p: &Project) -> Vec<(Vec3, Vec3)> {
    let [hx, hz] = p.world.half; let mut v = vec![];
    if p.world.walls && !p.world.open { v.extend([(Vec3::new(0.0, 1.0, -hz), Vec3::new(hx, 1.0, 0.5)), (Vec3::new(0.0, 1.0, hz), Vec3::new(hx, 1.0, 0.5)), (Vec3::new(-hx, 1.0, 0.0), Vec3::new(0.5, 1.0, hz)), (Vec3::new(hx, 1.0, 0.0), Vec3::new(0.5, 1.0, hz))]); }
    v.extend(p.world.obstacles.iter().map(|o| (Vec3::from_array(o.at), Vec3::from_array(o.half))));
    v.extend(crate::building::pieces(p).into_iter().filter(|b| b.solid && b.color[3] > 0.9).map(|b| (b.at, b.half)));
    // Buildings and other tall solid props: the camera comes closer instead of going inside them.
    for o in &p.objects { let Some(t) = p.templates.get(&o.template) else { continue }; if t.physics != Some(crate::game::Physics::Static) { continue; } let Some(q) = t.prop.as_deref().and_then(|n| crate::prop::load(n).ok()) else { continue }; let h = q.solid() * t.scale.unwrap_or(1.0); if h.y < 1.0 || h.x.min(h.z) < 0.5 { continue; }
        for k in 0..o.count { let at = Vec3::from_array(o.at) + Vec3::X * (o.spacing * k as f32); let g = if p.world.open { crate::terrain::height(at.x, at.z) } else { 0.0 }; v.push((at + Vec3::Y * (g + h.y), h)); } }
    v
}

impl FollowCamera {
    /// Apply a resolved perspective. `obstacles` feed pull-in and fade.
    pub fn configure(&mut self, r: &Resolved, obstacles: Vec<(Vec3, Vec3)>) {
        self.set_mode(r.mode, r.distance);
        self.ortho = r.ortho; self.fov = r.fov_deg.to_radians(); self.fixed_eye = r.fixed_eye;
        self.pull_in = r.occlusion == Occlusion::PullIn && !r.ortho; self.fade = r.occlusion == Occlusion::Fade; self.obstacles = obstacles;
    }
}

/// Make every obstacle that blocks the eye→head line see-through (drawn in the blended pass). Returns how many draw items changed.
pub fn fade_occluders(items: &mut [DrawItem], eye: Vec3, head: Vec3, obstacles: &[(Vec3, Vec3)], alpha: f32) -> usize {
    let dist = eye.distance(head); if dist < 0.5 { return 0; } let dir = (head - eye) / dist; let mut n = 0;
    for (c, h) in obstacles {
        if ray_aabb(eye, dir, *c, *h, dist - 0.3).is_none() { continue; }
        for d in items.iter_mut() { if (d.model.w_axis.truncate() - *c).length() < 0.02 && d.color[3] > alpha { d.color[3] = alpha; n += 1; } }
    }
    n
}

#[derive(Clone, Debug, PartialEq)]
pub struct Audit { pub samples: usize, pub hidden: usize, pub offscreen: usize, pub first_bad: Option<[f32; 3]> }
impl Audit {
    pub fn hidden_frac(&self) -> f32 { self.hidden as f32 / self.samples.max(1) as f32 }
    pub fn offscreen_frac(&self) -> f32 { self.offscreen as f32 / self.samples.max(1) as f32 }
}

/// Put the player on a grid of walkable spots, settle the real camera on each, and count the spots where the player is hidden behind
/// scenery or outside the frame. First-person always passes. Honest limit: only authored obstacles and arena walls are tested, not props.
pub fn audit(p: &Project) -> Audit {
    let r = resolve(&p.player.camera); let obs = occluders(p);
    let mut a = Audit { samples: 0, hidden: 0, offscreen: 0, first_bad: None };
    if r.mode == Mode::FirstPerson { return a; }
    let [hx, hz] = p.world.half; let inset = 1.5f32;
    let inside = |q: Vec3| p.world.obstacles.iter().any(|o| (q.x - o.at[0]).abs() < o.half[0] + 0.5 && (q.z - o.at[2]).abs() < o.half[2] + 0.5 && o.at[1] + o.half[1] > 0.5);
    let n = 9; let lock_at = p.player.start;
    for i in 0..n { for j in 0..n {
        let mut q = Vec3::new(-hx + inset + (2.0 * hx - 2.0 * inset) * i as f32 / (n - 1) as f32, 0.0, -hz + inset + (2.0 * hz - 2.0 * inset) * j as f32 / (n - 1) as f32);
        match r.lock { LockAxis::Z => q.z = lock_at[2], LockAxis::X => q.x = lock_at[0], LockAxis::None => {} }
        if inside(q) { continue; }
        let mut f = FollowCamera::new(q); f.configure(&r, obs.clone()); let mut cam = Camera::new(16.0 / 9.0);
        for _ in 0..4 { f.update(q, 1.0, &mut cam); }
        a.samples += 1; let head = q + Vec3::Y;
        let dist = cam.eye.distance(head); let dir = (head - cam.eye) / dist.max(1e-4);
        let blocked = r.occlusion != Occlusion::Fade && dist > 0.5 && obs.iter().any(|(c, h)| ray_aabb(cam.eye, dir, *c, *h, dist - 0.3).is_some());
        let clip = cam.view_proj() * Vec4::new(head.x, head.y, head.z, 1.0);
        let off = clip.w <= 1e-4 || (clip.x / clip.w).abs() > 0.98 || (clip.y / clip.w).abs() > 0.98;
        if blocked { a.hidden += 1; } if off { a.offscreen += 1; }
        if (blocked || off) && a.first_bad.is_none() { a.first_bad = Some(q.to_array()); }
    } }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamerules::instantiate;
    use glam::Vec2;

    fn spec(j: &str) -> CameraSpec { serde_json::from_str(j).unwrap() }

    #[test]
    fn every_preset_resolves_to_a_distinct_complete_rig() {
        let all = [Preset::SideScroller, Preset::TopDown, Preset::Isometric, Preset::ThirdPerson, Preset::FirstPerson, Preset::FixedCam, Preset::RacingChase];
        let rigs: Vec<Resolved> = all.iter().map(|p| resolve(&CameraSpec { preset: Some(*p), ..Default::default() })).collect();
        for (i, a) in rigs.iter().enumerate() { for b in &rigs[i + 1..] { assert_ne!(a, b); } assert!((20.0..=110.0).contains(&a.fov_deg)); }
        assert_eq!(rigs[0].lock, LockAxis::Z); assert!(rigs[2].ortho && rigs[2].occlusion == Occlusion::Fade); assert_eq!(rigs[5].mode, Mode::Fixed); assert!(rigs[5].fixed_eye.is_some());
        assert_eq!(rigs[6].distance, Some(7.0)); assert!(rigs[1].lock == LockAxis::None);
    }
    #[test]
    fn old_games_resolve_as_before_and_overrides_win_over_presets() {
        let old = resolve(&spec(r#"{"mode":"isometric","distance":20}"#)); assert!(!old.ortho && old.lock == LockAxis::None && old.distance == Some(20.0) && old.mode == Mode::Isometric);
        assert_eq!(resolve(&CameraSpec::default()).mode, Mode::Follow);
        let hybrid = resolve(&spec(r#"{"preset":"side_scroller","projection":"orthographic","fov":30,"lock":"none","occlusion":"fade"}"#));
        assert!(hybrid.ortho && hybrid.fov_deg == 30.0 && hybrid.lock == LockAxis::None && hybrid.occlusion == Occlusion::Fade && hybrid.mode == Mode::Side);
        let fixed = resolve(&spec(r#"{"preset":"fixed_cam","at":[3,5,9]}"#)); assert_eq!(fixed.fixed_eye, Some(Vec3::new(3.0, 5.0, 9.0)));
        assert!(serde_json::from_str::<CameraSpec>(r#"{"preset":"hologram"}"#).is_err() && serde_json::from_str::<CameraSpec>(r#"{"nope":1}"#).is_err());
    }
    #[test]
    fn orthographic_has_no_foreshortening_and_perspective_does() {
        let mut c = Camera::new(1.0); c.eye = Vec3::new(0.0, 0.0, 20.0); c.target = Vec3::ZERO;
        let (near, far) = (Vec3::new(1.0, 0.0, 10.0), Vec3::new(1.0, 0.0, -10.0));
        let persp = (c.view_proj().project_point3(near).x - c.view_proj().project_point3(far).x).abs(); assert!(persp > 0.05);
        c.ortho_h = Some(10.0); let vp = c.view_proj(); assert!((vp.project_point3(near).x - vp.project_point3(far).x).abs() < 1e-5, "same size at any depth");
        assert!(vp.to_cols_array().iter().all(|v| v.is_finite()) && vp.project_point3(Vec3::ZERO).z.is_finite());
    }
    #[test]
    fn fixed_camera_stays_put_and_tracks_the_player() {
        let r = resolve(&spec(r#"{"preset":"fixed_cam","at":[0,6,12]}"#)); let mut f = FollowCamera::new(Vec3::ZERO); f.configure(&r, vec![]); let mut c = Camera::new(1.0);
        for p in [Vec3::new(-5.0, 0.0, 0.0), Vec3::new(5.0, 0.0, -3.0)] { for _ in 0..240 { f.update(p, 1.0 / 60.0, &mut c); } assert!((c.eye - Vec3::new(0.0, 6.0, 12.0)).length() < 1e-4 && (c.target - Vec3::Y.lerp(p + Vec3::Y, crate::camera::FIXED_PAN)).length() < 0.02, "composed on the room, leaning a little toward the player"); }
    }
    #[test]
    fn follow_pulls_in_for_a_wall_and_ortho_modes_do_not() {
        let wall = (Vec3::new(0.0, 1.5, 3.0), Vec3::new(5.0, 5.0, 0.5)); let mut c = Camera::new(1.0);
        let mut f = FollowCamera::new(Vec3::ZERO); f.configure(&resolve(&CameraSpec::default()), vec![wall]); f.yaw = 0.0; f.set_mode(Mode::Follow, Some(8.0)); f.pitch = 0.1;
        for _ in 0..240 { f.update(Vec3::ZERO, 1.0 / 60.0, &mut c); }
        assert!(c.eye.z < 2.5, "camera stays in front of the wall: {:?}", c.eye); assert!(c.ortho_h.is_none());
        let mut g = FollowCamera::new(Vec3::ZERO); g.configure(&resolve(&spec(r#"{"preset":"isometric"}"#)), vec![wall]); for _ in 0..240 { g.update(Vec3::ZERO, 1.0 / 60.0, &mut c); }
        assert!(c.ortho_h.is_some_and(|h| h > 1.0 && h.is_finite()));
    }
    #[test]
    fn fade_only_touches_the_blocking_obstacle() {
        let mk = |p: Vec3| DrawItem { mesh_id: 1, material_id: 0, model: glam::Mat4::from_translation(p), color: [1.0; 4], skin: vec![] };
        let (a, b) = ((Vec3::new(0.0, 1.0, 5.0), Vec3::new(1.0, 1.0, 0.5)), (Vec3::new(9.0, 1.0, 5.0), Vec3::new(1.0, 1.0, 0.5)));
        let mut items = vec![mk(a.0), mk(b.0)];
        let n = fade_occluders(&mut items, Vec3::new(0.0, 1.0, 12.0), Vec3::new(0.0, 1.0, 0.0), &[a, b], FADE_ALPHA);
        assert_eq!(n, 1); assert_eq!(items[0].color[3], FADE_ALPHA); assert_eq!(items[1].color[3], 1.0);
    }
    #[test]
    fn blur_is_off_by_default_and_a_validated_choice() {
        assert_eq!(spec("{}").dof, None); assert_eq!(spec("{}").motion_blur, None);
        let mk = |c: &str| format!(r#"{{"sailor":1,"name":"t","world":{{"half":[16,16]}},"player":{{"start":[0,0,8],"camera":{c}}},"win_when":{{"test":"var","name":"x","op":">=","value":1}},"vars":{{"x":0}}}}"#);
        assert!(Project::from_json(&mk(r#"{"dof":0.5,"motion_blur":0.3}"#)).is_ok());
        assert!(Project::from_json(&mk(r#"{"dof":2.0}"#)).is_err() && Project::from_json(&mk(r#"{"motion_blur":-0.1}"#)).is_err());
    }
    fn project(camera: &str, obstacles: &str) -> Project {
        let j = format!(r#"{{"sailor":1,"name":"t","world":{{"half":[16,16],"walls":false,"obstacles":[{obstacles}]}},"player":{{"start":[0,0,8],"camera":{camera}}},"win_when":{{"test":"var","name":"x","op":">=","value":1}},"vars":{{"x":0}}}}"#);
        Project::from_json(&j).unwrap_or_else(|e| panic!("{e:?}")).0
    }
    #[test]
    fn side_scroller_locks_depth_but_walks_and_jumps() {
        let p = project(r#"{"preset":"side_scroller"}"#, ""); let mut s = instantiate(p);
        let z0 = s.player_pos().z; let x0 = s.player_pos().x;
        for _ in 0..120 { s.input.move_input = Vec2::new(1.0, 1.0); s.input.cam_yaw = 0.0; s.step(); }
        let q = s.player_pos(); assert!((q.z - z0).abs() < 0.01, "depth locked: {} -> {}", z0, q.z); assert!(q.x > x0 + 2.0, "still walks sideways: {}", q.x - x0);
        let mut free = instantiate(project(r#"{"mode":"side"}"#, "")); for _ in 0..120 { free.input.move_input = Vec2::new(0.0, 1.0); free.step(); } assert!((free.player_pos().z - z0).abs() > 2.0, "unlocked games are unchanged");
    }
    #[test]
    fn audit_passes_a_clear_view_and_catches_a_hidden_or_offscreen_player() {
        assert_eq!(audit(&project(r#"{"preset":"third_person"}"#, "")).hidden, 0);
        assert_eq!(audit(&project(r#"{"preset":"first_person"}"#, r#"{"at":[0,2,0],"half":[8,2,8]}"#)).samples, 0);
        let wall = r#"{"at":[0,3,0],"half":[16,3,1.5]}"#;
        let bad = audit(&project(r#"{"preset":"fixed_cam","at":[0,5,15]}"#, wall)); assert!(bad.hidden_frac() > 0.1, "wall across the stage hides the far side: {bad:?}");
        let fade = audit(&project(r#"{"preset":"isometric"}"#, wall)); assert_eq!(fade.hidden, 0, "fade rule keeps the player visible");
        let off = audit(&project(r#"{"preset":"fixed_cam","at":[0,6,40],"fov":20}"#, "")); assert!(off.offscreen_frac() > 0.1, "narrow lens far away cannot frame the whole stage: {off:?}");
    }
}
