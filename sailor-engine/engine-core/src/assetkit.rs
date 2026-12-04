//! Asset kit manifest: every third-party asset Sailor ingests (materials, props, HDRIs, sounds) is listed with its source and licence,
//! and the manifest is rejected unless every licence allows commercial resale of games built with it. Procedural and Sailor-generated
//! assets are listed too (`source: "procedural"`), so one list answers "what is in a shipped game and are we allowed to ship it".
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AssetEntry {
    pub id: String,
    /// mesh | material | hdri | audio | texture
    pub kind: String,
    /// "procedural", "sailor-generated", or where it came from (a library name or URL).
    pub source: String,
    pub licence: String,
    #[serde(default)] pub attribution: Option<String>,
    #[serde(default)] pub file: Option<String>,
    #[serde(default)] pub sha256: Option<String>,
    #[serde(default)] pub tags: Vec<String>,
}

/// Licences that allow commercial use and redistribution inside a closed game. Share-alike, non-commercial, GPL and unknown licences are never allowed.
const OPEN: [&str; 4] = ["cc0-1.0", "mit", "apache-2.0", "sailor-generated"];
const ATTRIBUTION: [&str; 1] = ["cc-by-4.0"];
const KINDS: [&str; 5] = ["mesh", "material", "hdri", "audio", "texture"];

fn safe_path(p: &str) -> bool { !p.is_empty() && !p.starts_with('/') && !p.contains("..") && !p.contains('\\') && p.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c)) }

/// One message per problem; empty = the manifest is safe to ship.
pub fn validate(entries: &[AssetEntry]) -> Vec<String> {
    let mut out = vec![]; let mut ids = BTreeSet::new();
    for e in entries {
        let who = format!("asset '{}'", e.id);
        if e.id.is_empty() || !e.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') { out.push(format!("{who}: id must be lowercase letters, digits, - or _")); }
        if !ids.insert(e.id.clone()) { out.push(format!("{who}: duplicate id")); }
        if !KINDS.contains(&e.kind.as_str()) { out.push(format!("{who}: unknown kind '{}'", e.kind)); }
        let lic = e.licence.trim().to_ascii_lowercase();
        if ATTRIBUTION.contains(&lic.as_str()) { if e.attribution.as_deref().is_none_or(|a| a.trim().is_empty()) { out.push(format!("{who}: {} requires an attribution line", e.licence)); } }
        else if !OPEN.contains(&lic.as_str()) { out.push(format!("{who}: licence '{}' is not allowed (needs commercial use and no share-alike)", e.licence)); }
        let procedural = matches!(e.source.to_ascii_lowercase().as_str(), "procedural" | "sailor-generated");
        if procedural && lic != "sailor-generated" && lic != "cc0-1.0" { out.push(format!("{who}: procedural assets must be 'sailor-generated' or CC0")); }
        match (&e.file, procedural) {
            (None, false) => out.push(format!("{who}: third-party assets need a file path")),
            (Some(f), _) if !safe_path(f) => out.push(format!("{who}: unsafe file path '{f}'")),
            _ => {}
        }
        if !procedural { match &e.sha256 { Some(h) if h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()) => {}, _ => out.push(format!("{who}: third-party assets need a 64-hex sha256")) } }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(j: &str) -> AssetEntry { serde_json::from_str(j).unwrap() }
    const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    #[test]
    fn open_licences_pass_and_procedural_assets_need_no_file() {
        let m = [entry(r#"{"id":"forest-canopy","kind":"mesh","source":"procedural","licence":"Sailor-generated"}"#),
            entry(&format!(r#"{{"id":"mossy-rock-pbr","kind":"material","source":"ambientCG","licence":"CC0-1.0","file":"materials/mossy_rock.zip","sha256":"{SHA}"}}"#)),
            entry(&format!(r#"{{"id":"sky-dawn","kind":"hdri","source":"Poly Haven","licence":"CC0-1.0","file":"hdri/dawn.hdr","sha256":"{SHA}"}}"#)),
            entry(&format!(r#"{{"id":"ferns","kind":"mesh","source":"Author","licence":"CC-BY-4.0","attribution":"Ferns by A. Author","file":"mesh/ferns.glb","sha256":"{SHA}"}}"#))];
        assert!(validate(&m).is_empty(), "{:?}", validate(&m));
    }
    #[test]
    fn restrictive_or_unknown_licences_and_unsafe_entries_are_rejected() {
        for lic in ["CC-BY-NC-4.0", "CC-BY-SA-4.0", "GPL-3.0", "Unknown", "Editorial"] {
            let e = entry(&format!(r#"{{"id":"x","kind":"mesh","source":"Somewhere","licence":"{lic}","file":"a.glb","sha256":"{SHA}"}}"#)); assert!(validate(&[e]).iter().any(|m| m.contains("not allowed")), "{lic}");
        }
        assert!(validate(&[entry(&format!(r#"{{"id":"a","kind":"mesh","source":"X","licence":"CC-BY-4.0","file":"a.glb","sha256":"{SHA}"}}"#))]).iter().any(|m| m.contains("attribution")));
        assert!(validate(&[entry(r#"{"id":"b","kind":"mesh","source":"X","licence":"MIT"}"#)]).len() >= 2, "no file and no hash");
        assert!(validate(&[entry(&format!(r#"{{"id":"c","kind":"mesh","source":"X","licence":"MIT","file":"../../etc/passwd","sha256":"{SHA}"}}"#))]).iter().any(|m| m.contains("unsafe")));
        let d = entry(r#"{"id":"d","kind":"mesh","source":"procedural","licence":"Sailor-generated"}"#); assert!(validate(&[d.clone(), d]).iter().any(|m| m.contains("duplicate")));
        assert!(validate(&[entry(r#"{"id":"E!","kind":"gizmo","source":"procedural","licence":"Sailor-generated"}"#)]).len() == 2);
    }
}
