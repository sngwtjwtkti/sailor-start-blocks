//! Content updates for phones: a manifest of content hashes, a diff that lists only what must be downloaded, and hash checks on arrival.
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub fn hash(bytes: &[u8]) -> String { Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect() }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest { pub version: u32, pub files: BTreeMap<String, (String, u64)> }
impl Manifest {
    pub fn add(&mut self, name: &str, bytes: &[u8]) { self.files.insert(name.into(), (hash(bytes), bytes.len() as u64)); }
    pub fn to_text(&self) -> String { let mut s = format!("v{}\n", self.version); for (n, (h, z)) in &self.files { s += &format!("{h} {z} {n}\n"); } s }
    pub fn from_text(t: &str) -> Option<Self> {
        let mut l = t.lines(); let version = l.next()?.strip_prefix('v')?.parse().ok()?; let mut files = BTreeMap::new();
        for line in l { let mut p = line.splitn(3, ' '); let (h, z, n) = (p.next()?, p.next()?.parse().ok()?, p.next()?); if h.len() != 64 { return None; } files.insert(n.to_string(), (h.to_string(), z)); }
        Some(Self { version, files })
    }
}
#[derive(Debug, PartialEq)]
pub struct Plan { pub download: Vec<String>, pub remove: Vec<String>, pub bytes: u64 }
/// What a phone with `installed` must fetch and delete to match `new`. Unchanged files are never re-downloaded.
pub fn diff(installed: &Manifest, new: &Manifest) -> Plan {
    let download: Vec<String> = new.files.iter().filter(|(n, v)| installed.files.get(*n) != Some(v)).map(|(n, _)| n.clone()).collect();
    let bytes = download.iter().map(|n| new.files[n].1).sum();
    Plan { download, remove: installed.files.keys().filter(|n| !new.files.contains_key(*n)).cloned().collect(), bytes }
}
/// True only when the downloaded bytes are exactly what the manifest promised.
pub fn verify(m: &Manifest, name: &str, bytes: &[u8]) -> bool { m.files.get(name).is_some_and(|(h, z)| *z == bytes.len() as u64 && *h == hash(bytes)) }

#[cfg(test)]
mod tests {
    use super::*;
    fn m(v: u32, f: &[(&str, &str)]) -> Manifest { let mut m = Manifest { version: v, ..Default::default() }; for (n, c) in f { m.add(n, c.as_bytes()); } m }
    #[test] fn only_changed_and_new_files_download_and_stale_files_go() {
        let (a, b) = (m(1, &[("hero.glb", "aaa"), ("level.ron", "bbb"), ("old.wav", "c")]), m(2, &[("hero.glb", "aaa"), ("level.ron", "bbbb"), ("new.png", "dd")]));
        let p = diff(&a, &b); assert_eq!(p.download, vec!["level.ron", "new.png"]); assert_eq!(p.remove, vec!["old.wav"]); assert_eq!(p.bytes, 4 + 2);
        assert_eq!(diff(&b, &b), Plan { download: vec![], remove: vec![], bytes: 0 });
    }
    #[test] fn manifests_roundtrip_and_reject_garbage() { let a = m(3, &[("x y.glb", "q")]); assert_eq!(Manifest::from_text(&a.to_text()), Some(a)); assert!(Manifest::from_text("nonsense").is_none()); assert!(Manifest::from_text("v1\nshort 3 f").is_none()); }
    #[test] fn tampered_or_truncated_downloads_fail_verification() { let a = m(1, &[("f", "hello")]); assert!(verify(&a, "f", b"hello")); assert!(!verify(&a, "f", b"hellp")); assert!(!verify(&a, "f", b"hell")); assert!(!verify(&a, "g", b"hello")); }
}
