//! Phase 7 / patcher: content-defined chunking so a 20 KB tweak downloads ~one chunk, plus the
//! protocol/schema version gate that turns a mandatory update into a clean prompt, not a desync.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

#[derive(Debug, Clone, Copy)]
pub struct ChunkParams { pub min: usize, pub avg_mask: u32, pub max: usize }
impl Default for ChunkParams { fn default() -> Self { Self { min: 2048, avg_mask: (1 << 13) - 1, max: 65536 } } }

/// Gear-hash content-defined chunking: boundaries follow the data, so inserting bytes near the start
/// only changes nearby chunks instead of shifting every fixed-size block after it.
pub fn chunk(data: &[u8], p: ChunkParams) -> Vec<(usize, usize)> {
    let mut table = [0u32; 256]; let mut x = 0x9E37_79B9u32;
    for t in table.iter_mut() { x ^= x << 13; x ^= x >> 17; x ^= x << 5; *t = x; }
    let (mut out, mut start, mut h) = (Vec::new(), 0usize, 0u32);
    for (i, &b) in data.iter().enumerate() {
        h = (h << 1).wrapping_add(table[b as usize]);
        let len = i + 1 - start;
        if (len >= p.min && h & p.avg_mask == 0) || len >= p.max { out.push((start, i + 1)); start = i + 1; h = 0; }
    }
    if start < data.len() { out.push((start, data.len())); }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest { pub total: usize, pub chunks: Vec<(String, usize)> }
pub fn manifest(data: &[u8], p: ChunkParams) -> Manifest {
    Manifest { total: data.len(), chunks: chunk(data, p).into_iter().map(|(a, b)| (hex(&Sha256::digest(&data[a..b])), b - a)).collect() }
}
/// What the client must download: chunks of `new` it does not already hold from `old`.
pub fn delta(old: &Manifest, new: &Manifest) -> (Vec<String>, usize) {
    let have: BTreeSet<&str> = old.chunks.iter().map(|(h, _)| h.as_str()).collect();
    let mut need = BTreeMap::new();
    for (h, n) in &new.chunks { if !have.contains(h.as_str()) { need.insert(h.clone(), *n); } }
    let bytes = need.values().sum();
    (need.into_keys().collect(), bytes)
}
/// Rebuilds the new file from the old file plus downloaded chunks; verifies every chunk hash.
pub fn apply(old: &[u8], old_m: &Manifest, new_m: &Manifest, downloaded: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, String> {
    let mut local = BTreeMap::new(); let mut off = 0;
    for (h, n) in &old_m.chunks { local.insert(h.clone(), old[off..off + n].to_vec()); off += n; }
    let mut out = Vec::with_capacity(new_m.total);
    for (h, n) in &new_m.chunks {
        let bytes = local.get(h).or_else(|| downloaded.get(h)).ok_or_else(|| format!("missing chunk {h}"))?;
        if bytes.len() != *n || hex(&Sha256::digest(bytes)) != *h { return Err(format!("chunk {h} failed verification")); }
        out.extend_from_slice(bytes);
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Versions { pub engine_protocol: u32, pub game_schema: u32 }
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Handshake { Ok, UpgradeRequired { reason: String, min: Versions }, ServerBehind }
pub fn handshake(client: Versions, server_min: Versions, server: Versions) -> Handshake {
    if client.engine_protocol > server.engine_protocol || client.game_schema > server.game_schema { return Handshake::ServerBehind; }
    if client.engine_protocol < server_min.engine_protocol { return Handshake::UpgradeRequired { reason: "engine protocol too old".into(), min: server_min }; }
    if client.game_schema < server_min.game_schema { return Handshake::UpgradeRequired { reason: "game data version too old".into(), min: server_min }; }
    Handshake::Ok
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blob(n: usize, seed: u32) -> Vec<u8> { let mut x = seed; (0..n).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; (x >> 8) as u8 }).collect() }
    #[test]
    fn small_edit_downloads_a_sliver_and_rebuilds_exactly() {
        let old = blob(2_000_000, 7); let mut new = old.clone();
        for b in &mut new[1_000_000..1_000_020] { *b ^= 0xFF; }
        let p = ChunkParams::default(); let (om, nm) = (manifest(&old, p), manifest(&new, p));
        let (need, bytes) = delta(&om, &nm);
        assert!(bytes < 200_000, "downloaded {bytes} of {}", new.len());
        let mut dl = BTreeMap::new(); let mut off = 0;
        for (h, n) in &nm.chunks { if need.contains(h) { dl.insert(h.clone(), new[off..off + n].to_vec()); } off += n; }
        assert_eq!(apply(&old, &om, &nm, &dl).unwrap(), new);
    }
    #[test]
    fn insertion_near_start_does_not_invalidate_the_rest() {
        let old = blob(1_000_000, 3); let mut new = vec![1, 2, 3, 4, 5]; new.extend_from_slice(&old);
        let p = ChunkParams::default(); let (_, bytes) = delta(&manifest(&old, p), &manifest(&new, p));
        assert!(bytes < 150_000, "content-defined chunks must resync; downloaded {bytes}");
    }
    #[test]
    fn corrupted_download_is_rejected() {
        let old = blob(100_000, 1); let new = blob(100_000, 2); let p = ChunkParams::default();
        let (om, nm) = (manifest(&old, p), manifest(&new, p)); let mut dl = BTreeMap::new(); let mut off = 0;
        for (h, n) in &nm.chunks { let mut c = new[off..off + n].to_vec(); c[0] ^= 1; dl.insert(h.clone(), c); off += n; }
        assert!(apply(&old, &om, &nm, &dl).is_err());
    }
    #[test]
    fn version_gate_returns_structured_upgrade_not_a_desync() {
        let min = Versions { engine_protocol: 3, game_schema: 5 }; let srv = Versions { engine_protocol: 4, game_schema: 6 };
        assert_eq!(handshake(Versions { engine_protocol: 4, game_schema: 6 }, min, srv), Handshake::Ok);
        assert!(matches!(handshake(Versions { engine_protocol: 2, game_schema: 6 }, min, srv), Handshake::UpgradeRequired { .. }));
        assert!(matches!(handshake(Versions { engine_protocol: 4, game_schema: 4 }, min, srv), Handshake::UpgradeRequired { .. }));
        assert_eq!(handshake(Versions { engine_protocol: 9, game_schema: 6 }, min, srv), Handshake::ServerBehind);
    }
}
