//! UDP relay for multiplayer rooms: forwards packets between players who cannot reach each other directly.
//! The logic (`Relay`) is separate from the socket loop so it can be tested without a network.
use crate::transport::{Kind, Packet};
use std::{collections::{BTreeMap, HashMap}, net::{SocketAddr, UdpSocket}, sync::{atomic::{AtomicBool, Ordering}, Arc}, time::Duration};

struct Member { addr: SocketAddr, last_seen: f64, tokens: f32, refilled: f64 }
struct Room { members: BTreeMap<u8, Member>, max: usize }
pub struct Relay { rooms: HashMap<u32, Room>, pub max_players: usize, pub burst: f32, pub per_sec: f32, pub forwarded: u64, pub dropped: u64 }
type Out = Vec<(SocketAddr, Vec<u8>)>;

impl Relay {
    pub fn new() -> Self { Self { rooms: HashMap::new(), max_players: 8, burst: 60.0, per_sec: 120.0, forwarded: 0, dropped: 0 } }
    pub fn handle(&mut self, data: &[u8], from: SocketAddr, now: f64) -> Out {
        let Ok(p) = Packet::decode(data) else { self.dropped += 1; return vec![] };
        match p.kind {
            Kind::Join => {
                let room = self.rooms.entry(p.room).or_insert_with(|| Room { members: BTreeMap::new(), max: self.max_players });
                let ok = match room.members.get(&p.player) { Some(m) => m.addr == from, None => room.members.len() < room.max };
                if !ok { self.dropped += 1; return vec![]; }
                room.members.insert(p.player, Member { addr: from, last_seen: now, tokens: self.burst, refilled: now });
                vec![(from, data.to_vec())]
            }
            Kind::Leave => { if let Some(r) = self.rooms.get_mut(&p.room) { if r.members.get(&p.player).is_some_and(|m| m.addr == from) { r.members.remove(&p.player); } } vec![] }
            _ => {
                let (burst, per_sec) = (self.burst, self.per_sec);
                let Some(room) = self.rooms.get_mut(&p.room) else { self.dropped += 1; return vec![] };
                let Some(me) = room.members.get_mut(&p.player).filter(|m| m.addr == from) else { self.dropped += 1; return vec![] };
                me.tokens = (me.tokens + (now - me.refilled) as f32 * per_sec).min(burst); me.refilled = now; me.last_seen = now;
                if me.tokens < 1.0 { self.dropped += 1; return vec![]; } me.tokens -= 1.0;
                let out: Out = room.members.iter().filter(|(id, _)| **id != p.player).map(|(_, m)| (m.addr, data.to_vec())).collect();
                self.forwarded += out.len() as u64; out
            }
        }
    }
    /// Drop members idle longer than `idle` seconds, and empty rooms.
    pub fn sweep(&mut self, now: f64, idle: f64) { for r in self.rooms.values_mut() { r.members.retain(|_, m| now - m.last_seen < idle); } self.rooms.retain(|_, r| !r.members.is_empty()); }
    pub fn room_count(&self) -> usize { self.rooms.len() }
}

/// Run the relay on a UDP socket until `stop` is set. Returns the bound address through `ready`.
pub fn serve(bind: &str, stop: Arc<AtomicBool>, ready: impl FnOnce(SocketAddr)) -> std::io::Result<()> {
    let sock = UdpSocket::bind(bind)?; sock.set_read_timeout(Some(Duration::from_millis(20)))?; ready(sock.local_addr()?);
    let (mut relay, t0, mut buf, mut last_sweep) = (Relay::new(), std::time::Instant::now(), [0u8; 2048], 0.0f64);
    while !stop.load(Ordering::Relaxed) {
        let now = t0.elapsed().as_secs_f64();
        if let Ok((n, from)) = sock.recv_from(&mut buf) { for (to, bytes) in relay.handle(&buf[..n], from, now) { let _ = sock.send_to(&bytes, to); } }
        if now - last_sweep > 1.0 { relay.sweep(now, 30.0); last_sweep = now; }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn a(port: u16) -> SocketAddr { format!("10.0.0.1:{port}").parse().unwrap() }
    fn pk(kind: Kind, room: u32, player: u8) -> Vec<u8> { Packet { kind, room, player, seq: 1, ack: 0, payload: vec![9] }.encode().unwrap() }
    fn two_players() -> Relay { let mut r = Relay::new(); r.handle(&pk(Kind::Join, 1, 0), a(1), 0.0); r.handle(&pk(Kind::Join, 1, 1), a(2), 0.0); r }
    #[test] fn input_reaches_the_other_players_only() {
        let mut r = two_players(); let out = r.handle(&pk(Kind::Input, 1, 0), a(1), 0.1);
        assert_eq!(out.len(), 1); assert_eq!(out[0].0, a(2));
    }
    #[test] fn a_spoofed_sender_is_ignored() { let mut r = two_players(); assert!(r.handle(&pk(Kind::Input, 1, 0), a(99), 0.1).is_empty()); assert_eq!(r.dropped, 1); }
    #[test] fn full_rooms_refuse_new_players_and_stolen_slots_are_refused() {
        let mut r = Relay::new(); r.max_players = 2; for (i, p) in [(0u8, 1u16), (1, 2)] { r.handle(&pk(Kind::Join, 5, i), a(p), 0.0); }
        assert!(r.handle(&pk(Kind::Join, 5, 2), a(3), 0.0).is_empty()); assert!(r.handle(&pk(Kind::Join, 5, 0), a(3), 0.0).is_empty());
    }
    #[test] fn flooding_is_rate_limited_then_recovers() {
        let mut r = two_players(); r.burst = 10.0; r.handle(&pk(Kind::Join, 1, 0), a(1), 0.0);
        let sent = (0..100).filter(|_| !r.handle(&pk(Kind::Input, 1, 0), a(1), 0.0).is_empty()).count(); assert!(sent <= 10, "{sent}");
        assert!(!r.handle(&pk(Kind::Input, 1, 0), a(1), 1.0).is_empty(), "tokens refill");
    }
    #[test] fn idle_players_and_empty_rooms_are_swept() { let mut r = two_players(); r.sweep(100.0, 30.0); assert_eq!(r.room_count(), 0); }
    #[test] fn garbage_is_dropped_not_crashed_on() { let mut r = Relay::new(); assert!(r.handle(&[1, 2, 3], a(1), 0.0).is_empty()); assert!(r.handle(&[0; 100], a(1), 0.0).is_empty()); }
    #[test] fn real_udp_sockets_relay_between_two_clients() {
        let stop = Arc::new(AtomicBool::new(false)); let (tx, rx) = std::sync::mpsc::channel(); let s2 = stop.clone();
        let h = std::thread::spawn(move || serve("127.0.0.1:0", s2, |addr| { tx.send(addr).unwrap(); }).unwrap());
        let relay = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let (c0, c1) = (UdpSocket::bind("127.0.0.1:0").unwrap(), UdpSocket::bind("127.0.0.1:0").unwrap());
        for c in [&c0, &c1] { c.set_read_timeout(Some(Duration::from_secs(3))).unwrap(); }
        let mut buf = [0u8; 2048];
        c0.send_to(&pk(Kind::Join, 9, 0), relay).unwrap(); c0.recv_from(&mut buf).unwrap();
        c1.send_to(&pk(Kind::Join, 9, 1), relay).unwrap(); c1.recv_from(&mut buf).unwrap();
        c0.send_to(&pk(Kind::Input, 9, 0), relay).unwrap();
        let (n, _) = c1.recv_from(&mut buf).unwrap(); let got = Packet::decode(&buf[..n]).unwrap();
        assert_eq!((got.kind, got.player, got.payload), (Kind::Input, 0, vec![9]));
        stop.store(true, Ordering::Relaxed); h.join().unwrap();
    }
}
