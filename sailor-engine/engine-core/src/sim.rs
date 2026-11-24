//! Fixed-timestep clock and simulation state: logic always advances in 1/60 s steps.
pub const STEP: f64 = 1.0 / 60.0;

pub struct Clock { acc: f64, pub ticks: u64 }

impl Clock {
    pub fn new() -> Self { Self { acc: 0.0, ticks: 0 } }
    /// Feed real elapsed seconds; returns how many fixed steps to run (capped to avoid spiral of death).
    pub fn advance(&mut self, dt: f64) -> u32 {
        self.acc += dt.min(0.25);
        let mut n = 0;
        while self.acc >= STEP { self.acc -= STEP; self.ticks += 1; n += 1; }
        n
    }
}

/// Test object: spins at a fixed rate per step.
pub struct World { pub angle: f32 }
impl World {
    pub const SPIN: f32 = 1.0; // radians per second
    pub fn new() -> Self { Self { angle: 0.0 } }
    pub fn step(&mut self) { self.angle = (self.angle + Self::SPIN * STEP as f32) % std::f32::consts::TAU; }
    pub fn model(&self) -> glam::Mat4 { glam::Mat4::from_rotation_y(self.angle) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_second_is_sixty_steps() {
        let mut c = Clock::new();
        let mut n = 0;
        for _ in 0..100 { n += c.advance(0.01); }
        assert_eq!(n, 60);
    }
    #[test]
    fn huge_hitch_is_capped() {
        let mut c = Clock::new();
        assert_eq!(c.advance(5.0), 15);
    }
    #[test]
    fn spin_advances_one_radian_per_second_and_stays_finite() {
        let mut w = World::new();
        for _ in 0..60 { w.step(); }
        assert!((w.angle - 1.0).abs() < 1e-4);
        for _ in 0..100_000 { w.step(); }
        assert!(w.angle.is_finite() && w.angle < std::f32::consts::TAU);
        assert!(w.model().to_cols_array().iter().all(|v| v.is_finite()));
    }
}
