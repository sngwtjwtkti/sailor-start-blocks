//! Motion matching: instead of hand-built state machines, search a database of poses for the frame that best fits
//! the current feet and the movement the player is asking for, and jump there when it beats staying on the current clip.
use crate::mocap::*;
use glam::Vec3;

pub const LOOKAHEAD: [usize; 2] = [10, 20];
const DIMS: usize = 18;

#[derive(Clone, Debug)]
pub struct Entry { pub clip: usize, pub frame: usize, pub f: [f32; DIMS] }
pub struct Db { pub entries: Vec<Entry>, pub weights: [f32; DIMS], pub lens: Vec<usize> }

fn horiz(v: Vec3) -> [f32; 2] { [v.x, v.z] }
/// Pose and trajectory features of frame `i`: foot positions and velocities relative to the hips, hip velocity, and where the hips will be soon.
pub fn features(s: &Skel, m: &Motion, i: usize) -> [f32; DIMS] {
    let (a, b) = (fk(s, &m.frames[i]), fk(s, &m.frames[i + 1])); let mut f = [0.0; DIMS]; let mut k = 0;
    let mut put = |v: &[f32]| { for x in v { f[k] = *x; k += 1; } };
    for foot in [L_FOOT, R_FOOT] { put(&(a.pos[foot] - a.pos[HIPS]).to_array()); }
    for foot in [L_FOOT, R_FOOT] { put(&(((b.pos[foot] - b.pos[HIPS]) - (a.pos[foot] - a.pos[HIPS])) * m.fps).to_array()); }
    put(&horiz((m.frames[i + 1].root - m.frames[i].root) * m.fps));
    for la in LOOKAHEAD { put(&horiz(m.frames[(i + la).min(m.frames.len() - 1)].root - m.frames[i].root)); }
    f
}

impl Db {
    pub fn build(s: &Skel, clips: &[Motion]) -> Self {
        let need = LOOKAHEAD[1] + 1; let mut entries = vec![]; let mut lens = vec![];
        for (c, m) in clips.iter().enumerate() { let n = m.frames.len().saturating_sub(need); lens.push(n);
            for i in 0..n { entries.push(Entry { clip: c, frame: i, f: features(s, m, i) }); } }
        let mut weights = [1.0f32; DIMS];
        for d in 0..DIMS { let mean = entries.iter().map(|e| e.f[d]).sum::<f32>() / entries.len().max(1) as f32;
            let var = entries.iter().map(|e| (e.f[d] - mean).powi(2)).sum::<f32>() / entries.len().max(1) as f32;
            let group = if d < 6 { 1.0 } else if d < 12 { 1.0 } else { 1.5 }; weights[d] = group / var.sqrt().max(0.05); }
        Self { entries, weights, lens }
    }
    pub fn cost(&self, q: &[f32; DIMS], e: &Entry) -> f32 { (0..DIMS).map(|d| ((q[d] - e.f[d]) * self.weights[d]).powi(2)).sum() }
    fn index(&self, clip: usize, frame: usize) -> Option<usize> { self.entries.iter().position(|e| e.clip == clip && e.frame == frame) }
}

pub struct Matcher { pub clip: usize, pub frame: usize, since_search: u32, pub interval: u32, pub switch_penalty: f32, pub switches: u32 }
impl Matcher {
    pub fn new(clip: usize, frame: usize) -> Self { Self { clip, frame, since_search: 0, interval: 5, switch_penalty: 1.0, switches: 0 } }
    /// Advance one frame while steering toward `desired` horizontal velocity (m/s). Returns the (clip, frame) to display.
    pub fn step(&mut self, db: &Db, fps: f32, desired: Vec3) -> (usize, usize) {
        let at_end = self.frame + 1 >= db.lens[self.clip];
        if !at_end { self.frame += 1; }
        self.since_search += 1;
        if self.since_search >= self.interval || at_end {
            self.since_search = 0;
            let cur = db.index(self.clip, self.frame);
            let mut q = cur.map(|i| db.entries[i].f).unwrap_or([0.0; DIMS]);
            q[12] = desired.x; q[13] = desired.z;
            for (k, la) in LOOKAHEAD.iter().enumerate() { q[14 + 2 * k] = desired.x * *la as f32 / fps; q[15 + 2 * k] = desired.z * *la as f32 / fps; }
            let cur_cost = cur.map(|i| db.cost(&q, &db.entries[i])).unwrap_or(f32::MAX);
            if let Some(best) = db.entries.iter().filter(|e| !(at_end && e.clip == self.clip && e.frame == self.frame))
                .min_by(|a, b| db.cost(&q, a).total_cmp(&db.cost(&q, b))) {
                if at_end || db.cost(&q, best) + self.switch_penalty < cur_cost {
                    if (best.clip, best.frame) != (self.clip, self.frame) { self.switches += 1; } self.clip = best.clip; self.frame = best.frame; }
            }
        }
        (self.clip, self.frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (Skel, Vec<Motion>, Db) {
        let p = Proportions::default(); let s = Skel::humanoid(&p);
        let clips: Vec<Motion> = [0.4f32, 0.8, 1.1].iter().map(|v| gen_walk(&s, &p, 3.0, 30.0, *v, 1.0)).collect(); let db = Db::build(&s, &clips); (s, clips, db)
    }
    fn run(db: &Db, start: usize, desired: f32, frames: usize) -> Matcher { let mut m = Matcher::new(start, 0); for _ in 0..frames { m.step(db, 30.0, Vec3::new(0.0, 0.0, desired)); } m }
    #[test] fn the_database_covers_every_clip_without_running_off_the_end() { let (_, clips, db) = setup(); assert_eq!(db.lens.len(), 3); assert!(db.entries.iter().all(|e| e.frame + LOOKAHEAD[1] < clips[e.clip].frames.len())); }
    #[test] fn asking_for_a_speed_selects_the_clip_recorded_at_that_speed() {
        let (_, _, db) = setup();
        for (want, clip) in [(0.4, 0), (0.8, 1), (1.1, 2)] { let m = run(&db, (clip + 1) % 3, want, 60); assert_eq!(m.clip, clip, "wanted {want}"); }
    }
    #[test] fn changing_the_request_changes_clip_within_a_fraction_of_a_second() {
        let (_, _, db) = setup(); let mut m = Matcher::new(0, 0); for _ in 0..30 { m.step(&db, 30.0, Vec3::new(0.0, 0.0, 0.4)); } assert_eq!(m.clip, 0);
        let mut frames = 0; while m.clip != 2 && frames < 30 { m.step(&db, 30.0, Vec3::new(0.0, 0.0, 1.1)); frames += 1; } assert_eq!(m.clip, 2); assert!(frames <= 12, "{frames}");
    }
    #[test] fn steady_demand_does_not_thrash() { let (_, _, db) = setup(); let m = run(&db, 1, 0.8, 300); assert!(m.switches <= 4, "{}", m.switches); }
    #[test] fn switches_land_on_a_matching_foot_phase() {
        let (s, clips, db) = setup(); let mut m = Matcher::new(0, 5); let mut worst = 0.0f32;
        for i in 0..90 { let before = (m.clip, m.frame); let want = if i < 30 { 0.4 } else { 1.1 }; let after = m.step(&db, 30.0, Vec3::new(0.0, 0.0, want));
            if before.0 != after.0 { let (a, b) = (fk(&s, &clips[before.0].frames[before.1 + 1]), fk(&s, &clips[after.0].frames[after.1]));
                for foot in [L_FOOT, R_FOOT] { worst = worst.max(((a.pos[foot] - a.pos[HIPS]) - (b.pos[foot] - b.pos[HIPS])).length()); } } }
        assert!(worst < 0.25, "feet jump {worst} m at a switch");
    }
}
