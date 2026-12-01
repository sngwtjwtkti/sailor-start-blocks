//! Rollback netcode core (GGPO style): local input applies immediately, remote input is predicted, mismatches roll back and resimulate.
//! Works for any `Game` whose `step` is deterministic. Includes desync detection via periodic checksums.
use std::collections::{BTreeMap, VecDeque};

pub trait Game: Clone {
    type Input: Clone + Default + PartialEq + std::fmt::Debug;
    fn step(&mut self, inputs: &[Self::Input]);
    fn checksum(&self) -> u64;
}

#[derive(Debug, PartialEq)]
pub enum NetError { Stalled }

pub struct Rollback<G: Game> {
    players: usize, pub local: usize, pub max_rollback: u32,
    pub state: G, pub frame: u32,
    snaps: VecDeque<(u32, G)>,
    known: BTreeMap<(u32, usize), G::Input>,
    used: BTreeMap<(u32, usize), G::Input>,
    next_unknown: Vec<u32>,
    rollback_to: Option<u32>,
    pub rollbacks: u32,
    pub sums: BTreeMap<u32, u64>,
}
impl<G: Game> Rollback<G> {
    pub fn new(players: usize, local: usize, max_rollback: u32, initial: G) -> Self {
        Self { players, local, max_rollback, state: initial, frame: 0, snaps: VecDeque::new(), known: BTreeMap::new(), used: BTreeMap::new(),
            next_unknown: vec![0; players], rollback_to: None, rollbacks: 0, sums: BTreeMap::new() }
    }
    /// Number of leading frames for which every player's input is confirmed.
    pub fn confirmed_frames(&self) -> u32 { *self.next_unknown.iter().min().unwrap_or(&0) }
    fn predicted(&self, frame: u32, p: usize) -> G::Input {
        self.known.range((0, p)..=(frame, p)).filter(|((_, q), _)| *q == p).next_back().map(|(_, v)| v.clone()).unwrap_or_default()
    }
    fn gather(&mut self, frame: u32) -> Vec<G::Input> {
        (0..self.players).map(|p| {
            let v = self.known.get(&(frame, p)).cloned().unwrap_or_else(|| self.predicted(frame, p));
            self.used.insert((frame, p), v.clone()); v
        }).collect()
    }
    fn record_sums(&mut self) {
        let c = self.confirmed_frames();
        for (f, s) in &self.snaps { if *f <= c { self.sums.entry(*f).or_insert_with(|| s.checksum()); } }
        while self.snaps.len() > (self.max_rollback as usize + 2) { self.snaps.pop_front(); }
        let keep = self.frame.saturating_sub(self.max_rollback + 8);
        self.known.retain(|(f, _), _| *f >= keep.min(c)); self.used.retain(|(f, _), _| *f >= keep.min(c));
    }
    /// Advance one frame with this player's input. Never waits for the network unless too far ahead of the last confirmed frame.
    pub fn advance(&mut self, local: G::Input) -> Result<(), NetError> {
        if self.frame.saturating_sub(self.confirmed_frames()) >= self.max_rollback { return Err(NetError::Stalled); }
        self.known.insert((self.frame, self.local), local); self.bump(self.local);
        self.snaps.push_back((self.frame, self.state.clone()));
        let inputs = self.gather(self.frame); self.state.step(&inputs); self.frame += 1;
        self.record_sums(); Ok(())
    }
    fn bump(&mut self, p: usize) { while self.known.contains_key(&(self.next_unknown[p], p)) { self.next_unknown[p] += 1; } }
    pub fn receive(&mut self, player: usize, frame: u32, input: G::Input) {
        if self.known.contains_key(&(frame, player)) { return; }
        self.known.insert((frame, player), input.clone()); self.bump(player);
        if frame < self.frame && self.used.get(&(frame, player)) != Some(&input) { self.rollback_to = Some(self.rollback_to.map_or(frame, |r| r.min(frame))); }
    }
    /// Apply pending corrections. Call once per tick after receiving packets.
    pub fn resolve(&mut self) {
        if let Some(f) = self.rollback_to.take() {
            let Some(i) = self.snaps.iter().position(|(sf, _)| *sf == f) else { return };
            let target = self.frame; self.state = self.snaps[i].1.clone(); self.snaps.truncate(i); self.frame = f; self.rollbacks += 1;
            while self.frame < target {
                self.snaps.push_back((self.frame, self.state.clone()));
                let inputs = self.gather(self.frame); self.state.step(&inputs); self.frame += 1;
            }
        }
        self.record_sums();
    }
    /// Your most recent local inputs, for redundant sending (loss tolerant).
    pub fn recent_local(&self, n: u32) -> Vec<(u32, G::Input)> {
        (self.frame.saturating_sub(n)..self.frame).filter_map(|f| self.known.get(&(f, self.local)).map(|v| (f, v.clone()))).collect()
    }
    /// First frame where the other peer's checksum disagrees with ours.
    pub fn first_mismatch(&self, other: &BTreeMap<u32, u64>) -> Option<u32> {
        other.iter().find(|(f, s)| self.sums.get(f).is_some_and(|mine| mine != *s)).map(|(f, _)| *f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Clone, Debug, PartialEq)]
    struct Duel { pos: [i64; 2], hp: [i64; 2], mix: u64 }
    impl Game for Duel {
        type Input = (i8, bool);
        fn step(&mut self, inp: &[(i8, bool)]) {
            for p in 0..2 { self.pos[p] += inp[p].0 as i64; }
            for p in 0..2 { if inp[p].1 && (self.pos[0] - self.pos[1]).abs() <= 3 { self.hp[1 - p] -= 1; } }
            self.mix = self.mix.wrapping_mul(6364136223846793005).wrapping_add((self.pos[0] * 31 + self.pos[1] * 17 + self.hp[0] * 7 + self.hp[1]) as u64);
        }
        fn checksum(&self) -> u64 { self.mix ^ (self.hp[0] as u64).rotate_left(8) ^ (self.hp[1] as u64).rotate_left(24) }
    }
    fn input(p: usize, f: u32) -> (i8, bool) { (((f as usize * 7 + p * 13) % 3) as i8 - 1, (f as usize * 5 + p) % 11 == 0) }
    fn start() -> Duel { Duel { pos: [0, 5], hp: [100, 100], mix: 1 } }
    struct Net { q: Vec<(u32, usize, usize, u32, (i8, bool))>, rng: u64, loss: u64, latency: u32 }
    impl Net {
        fn send(&mut self, now: u32, to: usize, from: usize, f: u32, i: (i8, bool)) {
            self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            if (self.rng >> 33) % 100 >= self.loss { self.q.push((now + self.latency, to, from, f, i)); }
        }
    }
    fn simulate(latency: u32, loss: u64, ticks: u32) -> (Rollback<Duel>, Rollback<Duel>) {
        let mut peers = [Rollback::new(2, 0, 16, start()), Rollback::new(2, 1, 16, start())];
        let mut net = Net { q: vec![], rng: 7, loss, latency };
        for t in 0..ticks {
            for me in 0..2 { peers[me].advance(input(me, peers[me].frame)).expect("never stalls under this latency"); }
            for me in 0..2 { for (f, i) in peers[me].recent_local(8) { net.send(t, 1 - me, me, f, i); } }
            let due: Vec<_> = net.q.iter().filter(|m| m.0 <= t).cloned().collect(); net.q.retain(|m| m.0 > t);
            for (_, to, from, f, i) in due { peers[to].receive(from, f, i); }
            for p in &mut peers { p.resolve(); }
        }
        // Drain: lossless exchange of every input so both sides can confirm.
        for me in 0..2 { for f in 0..peers[me].frame { if let Some(i) = peers[me].known.get(&(f, me)).cloned() { peers[1 - me].receive(me, f, i); } } }
        for p in &mut peers { p.resolve(); }
        let [a, b] = peers; (a, b)
    }
    #[test]
    fn both_peers_converge_to_the_true_simulation_despite_latency_and_loss() {
        let (a, b) = simulate(4, 25, 300);
        let mut truth = start(); for f in 0..a.frame.min(b.frame) { truth.step(&[input(0, f), input(1, f)]); }
        assert_eq!(a.frame, b.frame);
        assert_eq!(a.state, truth, "peer A matches the ground truth"); assert_eq!(b.state, truth, "peer B matches the ground truth");
        assert!(a.rollbacks > 0 && b.rollbacks > 0, "prediction was wrong at least sometimes, so rollback really ran");
    }
    #[test]
    fn local_input_never_waits_and_checksums_agree() {
        let (a, b) = simulate(6, 10, 200);
        assert_eq!(a.first_mismatch(&b.sums), None); assert!(a.sums.len() > 50);
    }
    #[test]
    fn a_corrupted_peer_is_detected_as_desynced() {
        let (a, mut b) = simulate(3, 0, 120);
        let (f, s) = b.sums.iter().next_back().map(|(f, s)| (*f, *s)).unwrap(); b.sums.insert(f, s ^ 1);
        assert_eq!(a.first_mismatch(&b.sums), Some(f));
    }
    #[test]
    fn silence_from_the_other_side_stalls_after_max_rollback() {
        let mut p = Rollback::new(2, 0, 8, start()); let mut ok = 0;
        while p.advance((1, false)).is_ok() { ok += 1; assert!(ok < 100); }
        assert_eq!(ok, 8); assert_eq!(p.advance((1, false)), Err(NetError::Stalled));
        p.receive(1, 0, (0, false)); assert!(p.advance((1, false)).is_ok(), "one confirmed frame frees one slot");
    }
}
