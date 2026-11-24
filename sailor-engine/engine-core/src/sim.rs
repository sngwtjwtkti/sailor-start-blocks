//! Fixed-timestep clock: game logic always advances in 1/60 s steps.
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
}
