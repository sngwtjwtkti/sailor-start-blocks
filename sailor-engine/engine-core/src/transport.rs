//! Wire format for multiplayer packets: small header, payload, checksum. Inputs are packed with redundancy so a lost packet costs nothing.
pub const MAGIC: u16 = 0x5A11; pub const VERSION: u8 = 1; pub const MAX_PAYLOAD: usize = 1200; const HEADER: usize = 19;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Join = 0, Input = 1, Ping = 2, Leave = 3, State = 4 }
impl Kind { fn from(b: u8) -> Option<Self> { Some(match b { 0 => Self::Join, 1 => Self::Input, 2 => Self::Ping, 3 => Self::Leave, 4 => Self::State, _ => return None }) } }

#[derive(Clone, Debug, PartialEq)]
pub struct Packet { pub kind: Kind, pub room: u32, pub player: u8, pub seq: u32, pub ack: u32, pub payload: Vec<u8> }
#[derive(Debug, PartialEq, Eq)]
pub enum TransportError { TooLarge, Truncated, BadMagic, BadVersion, BadKind, BadChecksum }

fn fnv(b: &[u8]) -> u32 { let mut h = 0x811c9dc5u32; for x in b { h ^= *x as u32; h = h.wrapping_mul(0x01000193); } h }

impl Packet {
    pub fn encode(&self) -> Result<Vec<u8>, TransportError> {
        if self.payload.len() > MAX_PAYLOAD { return Err(TransportError::TooLarge); }
        let mut v = Vec::with_capacity(HEADER + self.payload.len() + 4);
        v.extend(MAGIC.to_be_bytes()); v.push(VERSION); v.push(self.kind as u8); v.extend(self.room.to_be_bytes()); v.push(self.player);
        v.extend(self.seq.to_be_bytes()); v.extend(self.ack.to_be_bytes()); v.extend((self.payload.len() as u16).to_be_bytes()); v.extend(&self.payload);
        let c = fnv(&v); v.extend(c.to_be_bytes()); Ok(v)
    }
    pub fn decode(b: &[u8]) -> Result<Self, TransportError> {
        if b.len() < HEADER + 4 { return Err(TransportError::Truncated); }
        if u16::from_be_bytes([b[0], b[1]]) != MAGIC { return Err(TransportError::BadMagic); }
        if b[2] != VERSION { return Err(TransportError::BadVersion); }
        let len = u16::from_be_bytes([b[17], b[18]]) as usize;
        if len > MAX_PAYLOAD || b.len() != HEADER + len + 4 { return Err(TransportError::Truncated); }
        let sum = u32::from_be_bytes([b[HEADER + len], b[HEADER + len + 1], b[HEADER + len + 2], b[HEADER + len + 3]]);
        if fnv(&b[..HEADER + len]) != sum { return Err(TransportError::BadChecksum); }
        let u = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        Ok(Self { kind: Kind::from(b[3]).ok_or(TransportError::BadKind)?, room: u(4), player: b[8], seq: u(9), ack: u(13), payload: b[HEADER..HEADER + len].to_vec() })
    }
}

/// Pack the last few frames of input into one payload: (frame, bytes) pairs.
pub fn pack_inputs(items: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut v = vec![items.len().min(255) as u8];
    for (f, d) in items.iter().take(255) { v.extend(f.to_be_bytes()); v.push(d.len().min(255) as u8); v.extend(&d[..d.len().min(255)]); } v
}
pub fn unpack_inputs(b: &[u8]) -> Option<Vec<(u32, Vec<u8>)>> {
    let (n, mut i, mut out) = (*b.first()? as usize, 1usize, vec![]);
    for _ in 0..n { let f = u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?); let l = *b.get(i + 4)? as usize; out.push((f, b.get(i + 5..i + 5 + l)?.to_vec())); i += 5 + l; }
    (i == b.len()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pkt() -> Packet { Packet { kind: Kind::Input, room: 42, player: 3, seq: 7, ack: 5, payload: pack_inputs(&[(10, vec![1, 2]), (11, vec![3])]) } }
    #[test] fn roundtrip() { let p = pkt(); assert_eq!(Packet::decode(&p.encode().unwrap()).unwrap(), p); assert_eq!(unpack_inputs(&p.payload).unwrap(), vec![(10, vec![1, 2]), (11, vec![3])]); }
    #[test] fn corruption_truncation_and_foreign_traffic_are_rejected() {
        let mut b = pkt().encode().unwrap(); let last = b.len() - 6; b[last] ^= 0xFF; assert_eq!(Packet::decode(&b), Err(TransportError::BadChecksum));
        let good = pkt().encode().unwrap(); assert_eq!(Packet::decode(&good[..10]), Err(TransportError::Truncated));
        let mut m = good.clone(); m[0] = 0; assert_eq!(Packet::decode(&m), Err(TransportError::BadMagic));
        assert_eq!(Packet::decode(&[0u8; 64]), Err(TransportError::BadMagic));
    }
    #[test] fn oversize_payload_is_refused() { let mut p = pkt(); p.payload = vec![0; MAX_PAYLOAD + 1]; assert_eq!(p.encode(), Err(TransportError::TooLarge)); }
    #[test] fn malformed_input_bundles_are_rejected() { assert!(unpack_inputs(&[2, 0, 0, 0, 1, 1, 9]).is_none()); assert!(unpack_inputs(&[]).is_none()); }
}
