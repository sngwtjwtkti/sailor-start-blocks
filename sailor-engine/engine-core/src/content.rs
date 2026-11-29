//! Content-addressed asset pack (sha256), tamper detection, and a priority + byte-budget streaming queue.
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub fn hash_hex(b: &[u8]) -> String { Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect() }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pak { names: BTreeMap<String, String>, blobs: BTreeMap<String, Vec<u8>> }
impl Pak {
    /// Store bytes under a name; identical bytes are stored once. Returns the content hash.
    pub fn put(&mut self, name: &str, bytes: &[u8]) -> String {
        let h = hash_hex(bytes); self.blobs.entry(h.clone()).or_insert_with(|| bytes.to_vec()); self.names.insert(name.into(), h.clone()); h
    }
    pub fn get(&self, name: &str) -> Option<&[u8]> { self.names.get(name).and_then(|h| self.blobs.get(h)).map(|v| v.as_slice()) }
    pub fn hash_of(&self, name: &str) -> Option<&str> { self.names.get(name).map(String::as_str) }
    pub fn blob_count(&self) -> usize { self.blobs.len() }
    pub fn size_of(&self, name: &str) -> usize { self.get(name).map_or(0, <[u8]>::len) }
    /// Layout: u64 manifest length, manifest text (`name hash` lines, then `#blob hash offset len` lines), blob bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut man = String::new(); let mut body = vec![];
        for (n, h) in &self.names { man.push_str(&format!("name {n} {h}\n")); }
        for (h, b) in &self.blobs { man.push_str(&format!("blob {h} {} {}\n", body.len(), b.len())); body.extend_from_slice(b); }
        let mut out = (man.len() as u64).to_le_bytes().to_vec(); out.extend(man.as_bytes()); out.extend(body); out
    }
    pub fn from_bytes(data: &[u8]) -> Result<Self, String> {
        if data.len() < 8 { return Err("too short".into()); }
        let ml = u64::from_le_bytes(data[..8].try_into().unwrap()) as usize;
        if data.len() < 8 + ml { return Err("truncated manifest".into()); }
        let man = std::str::from_utf8(&data[8..8 + ml]).map_err(|e| e.to_string())?; let body = &data[8 + ml..];
        let mut p = Pak::default();
        for l in man.lines() {
            let f: Vec<&str> = l.split(' ').collect();
            match f.as_slice() {
                ["name", n, h] => { p.names.insert((*n).into(), (*h).into()); }
                ["blob", h, o, len] => {
                    let (o, len): (usize, usize) = (o.parse().map_err(|_| "bad offset")?, len.parse().map_err(|_| "bad length")?);
                    let b = body.get(o..o + len).ok_or("blob out of range")?;
                    if hash_hex(b) != *h { return Err(format!("hash mismatch for blob {h}")); }
                    p.blobs.insert((*h).into(), b.to_vec());
                }
                _ => return Err(format!("bad manifest line '{l}'")),
            }
        }
        if let Some((n, _)) = p.names.iter().find(|(_, h)| !p.blobs.contains_key(*h)) { return Err(format!("name '{n}' has no data")); }
        Ok(p)
    }
}

/// Loads nearest-first within a per-frame byte budget; always makes progress on at least one asset.
#[derive(Clone, Debug, Default)]
pub struct StreamQueue { pending: Vec<(f32, String)>, loaded: BTreeSet<String> }
impl StreamQueue {
    pub fn request(&mut self, name: &str, priority: f32) {
        if self.loaded.contains(name) { return; }
        if let Some(e) = self.pending.iter_mut().find(|e| e.1 == name) { e.0 = e.0.min(priority); } else { self.pending.push((priority, name.into())); }
    }
    pub fn pump(&mut self, pak: &Pak, budget: usize) -> Vec<String> {
        self.pending.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let (mut used, mut done) = (0usize, vec![]);
        while let Some((_, n)) = self.pending.first().cloned() {
            let sz = pak.size_of(&n);
            if used > 0 && used + sz > budget { break; }
            used += sz; self.pending.remove(0); self.loaded.insert(n.clone()); done.push(n);
        }
        done
    }
    pub fn is_loaded(&self, n: &str) -> bool { self.loaded.contains(n) }
    pub fn evict(&mut self, n: &str) { self.loaded.remove(n); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identical_content_is_stored_once_and_hash_is_stable() {
        let mut p = Pak::default(); let a = p.put("a.png", b"same"); let b = p.put("copy.png", b"same"); p.put("b.glb", b"other");
        assert_eq!(a, b); assert_eq!(p.blob_count(), 2); assert_eq!(p.get("copy.png").unwrap(), b"same");
        assert_eq!(a, hash_hex(b"same"));
    }
    #[test]
    fn pack_round_trips_and_detects_tampering() {
        let mut p = Pak::default(); p.put("a", b"hello world"); p.put("b", &vec![7u8; 1000]);
        let bytes = p.to_bytes(); assert_eq!(Pak::from_bytes(&bytes).unwrap(), p);
        let mut bad = bytes.clone(); let last = bad.len() - 1; bad[last] ^= 1;
        assert!(Pak::from_bytes(&bad).unwrap_err().contains("hash mismatch"));
        assert!(Pak::from_bytes(&bytes[..bytes.len() - 5]).is_err()); assert!(Pak::from_bytes(&[1, 2]).is_err());
    }
    #[test]
    fn packing_is_deterministic() {
        let mk = || { let mut p = Pak::default(); p.put("z", b"1"); p.put("a", b"2"); p.to_bytes() };
        assert_eq!(mk(), mk());
    }
    #[test]
    fn streaming_is_nearest_first_and_budgeted() {
        let mut p = Pak::default(); for (n, s) in [("near", 100), ("mid", 100), ("far", 100)] { p.put(n, &vec![n.len() as u8 + s as u8; s]); }
        let mut q = StreamQueue::default(); q.request("far", 90.0); q.request("near", 5.0); q.request("mid", 40.0);
        assert_eq!(q.pump(&p, 250), ["near", "mid"]);
        assert_eq!(q.pump(&p, 250), ["far"]); assert!(q.is_loaded("far"));
    }
    #[test]
    fn oversized_asset_still_loads_alone() {
        let mut p = Pak::default(); p.put("huge", &vec![1u8; 1000]);
        let mut q = StreamQueue::default(); q.request("huge", 1.0);
        assert_eq!(q.pump(&p, 10), ["huge"]);
    }
}
