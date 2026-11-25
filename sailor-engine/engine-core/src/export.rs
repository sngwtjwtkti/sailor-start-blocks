//! Deterministic build bundles: `--export-bundle <dir> [--target desktop|web|mobile]`.
//! Writes the scene, quality preset, referenced assets and a `sailor-build.json` manifest with SHA-256 checksums.
//! Same inputs always produce byte-identical bundles (sorted files, no timestamps, no host paths).
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const MANIFEST: &str = "sailor-build.json";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target { Desktop, Web, Mobile }
impl Target {
    pub fn parse(s: &str) -> Option<Self> { match s { "desktop" => Some(Self::Desktop), "web" => Some(Self::Web), "mobile" => Some(Self::Mobile), _ => None } }
    /// Per-target quality preset baked into the bundle.
    pub fn quality(self) -> Quality {
        match self {
            Self::Desktop => Quality { shadow_map: 2048, texture_size: 64, max_instances: 4096, msaa: 4, target_fps: 60, hdr: true },
            Self::Web => Quality { shadow_map: 1024, texture_size: 64, max_instances: 2048, msaa: 1, target_fps: 60, hdr: true },
            Self::Mobile => Quality { shadow_map: 1024, texture_size: 32, max_instances: 1024, msaa: 1, target_fps: 60, hdr: false },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quality { pub shadow_map: u32, pub texture_size: u32, pub max_instances: u32, pub msaa: u32, pub target_fps: u32, pub hdr: bool }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileEntry { pub path: String, pub kind: String, pub bytes: u64, pub sha256: String }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32, pub engine: String, pub engine_version: String, pub target: Target, pub quality: Quality,
    /// Royalty owed to the engine on any revenue the bundle earns: always zero.
    pub engine_royalty_bps: u32,
    pub entry_scene: String, pub files: Vec<FileEntry>,
    /// SHA-256 over every file's "path:sha256\n" in sorted order — one fingerprint for the whole build.
    pub bundle_sha256: String,
}

/// Inputs to a bundle, as (relative path, kind, bytes). Paths are normalised and must stay inside the bundle.
pub struct BundleInput { pub target: Target, pub files: Vec<(String, String, Vec<u8>)> }

#[derive(Debug)]
pub enum ExportError { BadPath(String), Duplicate(String), Io(std::io::Error), Checksum(String) }
impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self { Self::BadPath(p) => write!(f, "unsafe bundle path {p}"), Self::Duplicate(p) => write!(f, "duplicate bundle path {p}"),
            Self::Io(e) => write!(f, "bundle io: {e}"), Self::Checksum(p) => write!(f, "checksum mismatch for {p}") }
    }
}

pub fn sha256_hex(b: &[u8]) -> String { Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect() }

fn safe_path(p: &str) -> Result<String, ExportError> {
    let p = p.replace('\\', "/");
    if p.is_empty() || p.starts_with('/') || p.split('/').any(|s| s.is_empty() || s == "." || s == "..") || p.contains(':') { return Err(ExportError::BadPath(p)); }
    Ok(p)
}

/// Build the manifest and the sorted file list without touching disk.
pub fn plan(input: BundleInput) -> Result<(Manifest, Vec<(String, Vec<u8>)>), ExportError> {
    let mut files = vec![];
    for (p, kind, bytes) in input.files { files.push((safe_path(&p)?, kind, bytes)); }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    for w in files.windows(2) { if w[0].0 == w[1].0 { return Err(ExportError::Duplicate(w[0].0.clone())); } }
    let entries: Vec<FileEntry> = files.iter().map(|(p, k, b)| FileEntry { path: p.clone(), kind: k.clone(), bytes: b.len() as u64, sha256: sha256_hex(b) }).collect();
    let fingerprint: String = entries.iter().map(|e| format!("{}:{}\n", e.path, e.sha256)).collect();
    let manifest = Manifest {
        format: FORMAT_VERSION, engine: "sailor-engine".into(), engine_version: env!("CARGO_PKG_VERSION").into(), target: input.target,
        quality: input.target.quality(), engine_royalty_bps: 0,
        entry_scene: entries.iter().find(|e| e.kind == "scene").map(|e| e.path.clone()).unwrap_or_default(),
        bundle_sha256: sha256_hex(fingerprint.as_bytes()), files: entries,
    };
    Ok((manifest, files.into_iter().map(|(p, _, b)| (p, b)).collect()))
}

pub fn write(dir: &Path, input: BundleInput) -> Result<Manifest, ExportError> {
    let (m, files) = plan(input)?;
    for (p, b) in &files {
        let out = dir.join(p);
        if let Some(parent) = out.parent() { std::fs::create_dir_all(parent).map_err(ExportError::Io)?; }
        std::fs::write(out, b).map_err(ExportError::Io)?;
    }
    std::fs::write(dir.join(MANIFEST), serde_json::to_string_pretty(&m).expect("manifest serializes")).map_err(ExportError::Io)?;
    Ok(m)
}

/// Re-hash every listed file; any missing or altered file fails the bundle.
pub fn verify(dir: &Path) -> Result<Manifest, ExportError> {
    let m: Manifest = serde_json::from_str(&std::fs::read_to_string(dir.join(MANIFEST)).map_err(ExportError::Io)?)
        .map_err(|e| ExportError::Io(std::io::Error::other(e)))?;
    for f in &m.files {
        let b = std::fs::read(dir.join(safe_path(&f.path)?)).map_err(|_| ExportError::Checksum(f.path.clone()))?;
        if sha256_hex(&b) != f.sha256 || b.len() as u64 != f.bytes { return Err(ExportError::Checksum(f.path.clone())); }
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input(t: Target) -> BundleInput {
        BundleInput { target: t, files: vec![
            ("audio/cues.wav".into(), "audio".into(), vec![1, 2, 3]),
            ("scene.json".into(), "scene".into(), b"{\"version\":1}".to_vec()),
            ("assets/model.glb".into(), "model".into(), vec![9; 64]),
        ] }
    }
    #[test]
    fn manifest_lists_sorted_assets_with_checksums_and_zero_royalty() {
        let (m, files) = plan(input(Target::Web)).unwrap();
        let paths: Vec<_> = m.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["assets/model.glb", "audio/cues.wav", "scene.json"]);
        assert_eq!(files.len(), 3);
        assert_eq!(m.entry_scene, "scene.json");
        assert_eq!(m.engine_royalty_bps, 0);
        assert_eq!(m.files[1].sha256, sha256_hex(&[1, 2, 3]));
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(m.quality, Target::Web.quality());
    }
    #[test]
    fn same_inputs_give_identical_bundles_and_targets_differ() {
        let a = serde_json::to_string(&plan(input(Target::Mobile)).unwrap().0).unwrap();
        let b = serde_json::to_string(&plan(input(Target::Mobile)).unwrap().0).unwrap();
        assert_eq!(a, b);
        assert_ne!(Target::Mobile.quality(), Target::Desktop.quality());
        assert_eq!(Target::parse("web"), Some(Target::Web)); assert_eq!(Target::parse("ps5"), None);
    }
    #[test]
    fn unsafe_or_duplicate_paths_are_rejected() {
        for bad in ["../x", "/etc/passwd", "a//b", "C:/x", "a/./b"] {
            assert!(matches!(plan(BundleInput { target: Target::Web, files: vec![(bad.into(), "x".into(), vec![])] }), Err(ExportError::BadPath(_))), "{bad}");
        }
        let dup = BundleInput { target: Target::Web, files: vec![("a".into(), "x".into(), vec![]), ("a".into(), "x".into(), vec![1])] };
        assert!(matches!(plan(dup), Err(ExportError::Duplicate(_))));
    }
    #[test]
    fn written_bundle_verifies_and_detects_tampering() {
        let dir = std::env::temp_dir().join(format!("sailor-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let m = write(&dir, input(Target::Desktop)).unwrap();
        assert_eq!(verify(&dir).unwrap(), m);
        std::fs::write(dir.join("audio/cues.wav"), [7u8]).unwrap();
        assert!(matches!(verify(&dir), Err(ExportError::Checksum(p)) if p == "audio/cues.wav"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
