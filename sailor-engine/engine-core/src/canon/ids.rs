//! Deterministic identity: node ids are name-based UUIDs (v5 layout over SHA-256)
//! and content hashes are SHA-256 over canonical JSON, so the same asset always
//! produces the same ids and hashes on every machine.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(pub String);

impl NodeId {
    /// Stable id derived from a namespace (usually the asset id) and a local path.
    pub fn derive(namespace: &str, path: &str) -> Self {
        let mut h = Sha256::new();
        h.update(b"sailor.node\0");
        h.update(namespace.as_bytes());
        h.update([0u8]);
        h.update(path.as_bytes());
        let d = h.finalize();
        let mut b = [0u8; 16];
        b.copy_from_slice(&d[..16]);
        b[6] = (b[6] & 0x0f) | 0x50; // version 5 layout
        b[8] = (b[8] & 0x3f) | 0x80; // RFC 4122 variant
        let x: String = b.iter().map(|v| format!("{v:02x}")).collect();
        NodeId(format!("{}-{}-{}-{}-{}", &x[0..8], &x[8..12], &x[12..16], &x[16..20], &x[20..32]))
    }

    pub fn is_well_formed(&self) -> bool {
        let s = self.0.as_bytes();
        s.len() == 36
            && s.iter().enumerate().all(|(i, c)| match i {
                8 | 13 | 18 | 23 => *c == b'-',
                _ => c.is_ascii_hexdigit() && !c.is_ascii_uppercase(),
            })
    }
}

/// `sha256:<hex>` content hash of a value's canonical JSON.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ContentHash(pub String);

pub fn content_hash<T: Serialize>(value: &T) -> ContentHash {
    // serde_json::Value objects are BTreeMap-backed here (no preserve_order), so
    // round-tripping through Value sorts keys and gives a canonical byte form.
    let v = serde_json::to_value(value).expect("canonical value");
    let bytes = serde_json::to_vec(&v).expect("canonical bytes");
    let d = Sha256::digest(&bytes);
    ContentHash(format!("sha256:{}", d.iter().map(|b| format!("{b:02x}")).collect::<String>()))
}
