//! SBOM: turns a Cargo.lock into a CycloneDX 1.5 JSON bill of materials (EU Cyber Resilience Act).
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub fn from_cargo_lock(lock: &str, app: &str, version: &str) -> Result<Value, String> {
    let mut comps = Vec::new(); let (mut name, mut ver, mut src, mut sum) = (None::<String>, None::<String>, None::<String>, None::<String>);
    let mut flush = |n: &mut Option<String>, v: &mut Option<String>, s: &mut Option<String>, c: &mut Option<String>| {
        if let (Some(n), Some(v)) = (n.take(), v.take()) {
            let mut o = json!({"type":"library","bom-ref":format!("pkg:cargo/{n}@{v}"),"name":n,"version":v,"purl":format!("pkg:cargo/{n}@{v}")});
            if let Some(c) = c.take() { o["hashes"] = json!([{"alg":"SHA-256","content":c}]); }
            if let Some(s) = s.take() { o["externalReferences"] = json!([{"type":"distribution","url":s}]); }
            comps.push(o);
        } else { *s = None; *c = None; }
    };
    let mut seen_package = false;
    for line in lock.lines() {
        let l = line.trim();
        if l == "[[package]]" { flush(&mut name, &mut ver, &mut src, &mut sum); seen_package = true; continue; }
        let val = |k: &str| l.strip_prefix(k).and_then(|r| r.trim().strip_prefix('=')).map(|r| r.trim().trim_matches('"').to_string());
        if let Some(v) = val("name") { name = Some(v) } else if let Some(v) = val("version") { ver = Some(v) }
        else if let Some(v) = val("source") { src = Some(v) } else if let Some(v) = val("checksum") { sum = Some(v) }
    }
    flush(&mut name, &mut ver, &mut src, &mut sum);
    if !seen_package { return Err("not a Cargo.lock: no [[package]] entries".into()); }
    comps.sort_by(|a, b| a["bom-ref"].as_str().cmp(&b["bom-ref"].as_str()));
    let serial = format!("urn:uuid:{}", &format!("{:x}", Sha256::digest(lock.as_bytes()))[..32].chars().enumerate().fold(String::new(), |mut s, (i, c)| { if [8, 12, 16, 20].contains(&i) { s.push('-'); } s.push(c); s }));
    Ok(json!({"bomFormat":"CycloneDX","specVersion":"1.5","serialNumber":serial,"version":1,
        "metadata":{"component":{"type":"application","name":app,"version":version}},"components":comps}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builds_a_sorted_cyclonedx_bom_with_hashes_and_is_deterministic() {
        let lock = "version = 4\n\n[[package]]\nname = \"zeta\"\nversion = \"1.0.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"abc123\"\n\n[[package]]\nname = \"alpha\"\nversion = \"0.2.1\"\n";
        let a = from_cargo_lock(lock, "sailor", "1.0").unwrap();
        assert_eq!(a["bomFormat"], "CycloneDX");
        assert_eq!(a["components"][0]["name"], "alpha"); assert_eq!(a["components"][1]["hashes"][0]["content"], "abc123");
        assert_eq!(a, from_cargo_lock(lock, "sailor", "1.0").unwrap());
        assert!(from_cargo_lock("nothing", "x", "1").is_err());
    }
    #[test]
    fn the_real_workspace_lockfile_parses() {
        let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock");
        if let Ok(lock) = std::fs::read_to_string(p) { assert!(from_cargo_lock(&lock, "sailor_platform", "0.1.0").unwrap()["components"].as_array().unwrap().len() > 20); }
    }
}
