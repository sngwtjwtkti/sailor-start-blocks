//! Authoritative server core: owns the true game state, takes inputs from clients, validates them, and steps the simulation.
//! A missing input never stalls the match: after a short grace period the last input is repeated.
use crate::{anticheat::{Limits, Monitor}, netcode::Game};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq)]
pub enum Reject { Late, TooFarAhead, Kicked, Invalid }
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot { pub frame: u32, pub checksum: u64 }

pub struct AuthServer<G: Game> {
    pub state: G, pub frame: u32, pub grace: u32, pub max_ahead: u32,
    pending: BTreeMap<(u32, usize), G::Input>, last: Vec<G::Input>, monitors: Vec<Monitor>, stalled: u32,
    axes: fn(&G::Input) -> (f32, f32, bool), pub log: Vec<Snapshot>,
}
impl<G: Game> AuthServer<G> {
    pub fn new(state: G, players: usize, axes: fn(&G::Input) -> (f32, f32, bool), limits: Limits) -> Self {
        Self { state, frame: 0, grace: 3, max_ahead: 30, pending: BTreeMap::new(), last: vec![G::Input::default(); players],
            monitors: (0..players).map(|_| Monitor::new(limits.clone())).collect(), stalled: 0, axes, log: vec![] }
    }
    pub fn kicked(&self, p: usize) -> bool { self.monitors[p].kicked() }
    pub fn submit(&mut self, player: usize, frame: u32, input: G::Input, t: f64) -> Result<(), Reject> {
        if self.monitors[player].kicked() { return Err(Reject::Kicked); }
        let (x, y, j) = (self.axes)(&input); if self.monitors[player].input(t, x, y, j).is_some() { return Err(Reject::Invalid); }
        if frame < self.frame { return Err(Reject::Late); } if frame > self.frame + self.max_ahead { return Err(Reject::TooFarAhead); }
        self.pending.insert((frame, player), input); Ok(())
    }
    /// Step the match if every live player's input is in, or the grace period ran out.
    pub fn tick(&mut self) -> Option<Snapshot> {
        let live: Vec<usize> = (0..self.last.len()).filter(|p| !self.monitors[*p].kicked()).collect();
        let ready = live.iter().all(|p| self.pending.contains_key(&(self.frame, *p)));
        if !ready { self.stalled += 1; if self.stalled < self.grace { return None; } }
        self.stalled = 0;
        let inputs: Vec<G::Input> = (0..self.last.len()).map(|p| {
            if self.monitors[p].kicked() { return G::Input::default(); }
            let v = self.pending.remove(&(self.frame, p)).unwrap_or_else(|| self.last[p].clone()); self.last[p] = v.clone(); v }).collect();
        self.state.step(&inputs); let snap = Snapshot { frame: self.frame, checksum: self.state.checksum() }; self.frame += 1; self.log.push(snap.clone());
        self.pending.retain(|(f, _), _| *f >= self.frame); Some(snap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Clone)] struct G { pos: [i64; 2], mix: u64 }
    impl Game for G { type Input = (i8, bool);
        fn step(&mut self, i: &[(i8, bool)]) { for p in 0..2 { self.pos[p] += i[p].0 as i64; } self.mix = self.mix.wrapping_mul(31).wrapping_add((self.pos[0] * 7 + self.pos[1]) as u64); }
        fn checksum(&self) -> u64 { self.mix } }
    fn axes(i: &(i8, bool)) -> (f32, f32, bool) { (i.0 as f32, 0.0, i.1) }
    fn server() -> AuthServer<G> { AuthServer::new(G { pos: [0, 0], mix: 1 }, 2, axes, Limits::default()) }
    #[test] fn honest_clients_get_the_exact_ground_truth() {
        let mut s = server(); let mut truth = G { pos: [0, 0], mix: 1 };
        for f in 0..120u32 { let (a, b) = (((f % 3) as i8 - 1, false), (((f * 5) % 3) as i8 - 1, false)); s.submit(0, f, a, f as f64 / 60.0).unwrap(); s.submit(1, f, b, f as f64 / 60.0).unwrap(); assert!(s.tick().is_some()); truth.step(&[a, b]); }
        assert_eq!(s.state.checksum(), truth.checksum()); assert_eq!(s.log.len(), 120);
    }
    #[test] fn a_silent_player_never_stalls_the_match() {
        let mut s = server(); let mut steps = 0;
        for f in 0..30u32 { let cur = s.frame; s.submit(0, cur, (1, false), f as f64 / 60.0).unwrap(); for _ in 0..4 { if s.tick().is_some() { steps += 1; } } }
        assert!(steps >= 20, "{steps}"); assert_eq!(s.state.pos[1], 0);
    }
    #[test] fn missing_inputs_repeat_the_last_one() {
        let mut s = server(); s.submit(0, 0, (0, false), 0.0).unwrap(); s.submit(1, 0, (1, false), 0.0).unwrap(); s.tick();
        s.submit(0, 1, (0, false), 0.02).unwrap(); for _ in 0..4 { s.tick(); } assert_eq!(s.state.pos[1], 2, "player 1's last input repeated for the missed frame");
    }
    #[test] fn late_and_far_future_inputs_are_refused() { let mut s = server(); for p in 0..2 { s.submit(p, 0, (0, false), 0.0).unwrap(); } s.tick(); assert_eq!(s.submit(0, 0, (0, false), 0.1), Err(Reject::Late)); assert_eq!(s.submit(0, 500, (0, false), 0.1), Err(Reject::TooFarAhead)); }
    #[test] fn a_cheater_is_kicked_and_ignored_while_the_match_continues() {
        let mut s = server(); let mut r = vec![];
        for i in 0..10 { r.push(s.submit(1, 0, (100, false), i as f64 * 0.01)); } assert!(s.kicked(1)); assert_eq!(*r.last().unwrap(), Err(Reject::Kicked));
        s.submit(0, 0, (1, false), 0.2).unwrap(); assert!(s.tick().is_some(), "match continues without the kicked player"); assert_eq!(s.state.pos[1], 0);
    }
}
