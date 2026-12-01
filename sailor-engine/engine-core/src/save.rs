//! Versioned save files: checksum, forward-only migrations, atomic write.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::Path};

pub type Migration = fn(Value) -> Value;

pub struct SaveFormat { pub current: u32, pub migrations: Vec<Migration> } // migrations[i] upgrades version i+1 to i+2
impl SaveFormat {
    pub fn new(migrations: Vec<Migration>) -> Self { Self { current: migrations.len() as u32 + 1, migrations } }
    fn sum(version: u32, data: &Value) -> String { Sha256::digest(format!("{version}:{data}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect() }
    pub fn encode(&self, data: &Value) -> String {
        serde_json::json!({ "version": self.current, "checksum": Self::sum(self.current, data), "data": data }).to_string()
    }
    pub fn decode(&self, text: &str) -> Result<Value, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("corrupt save: {e}"))?;
        let version = v["version"].as_u64().ok_or("missing version")? as u32;
        let data = v.get("data").cloned().ok_or("missing data")?;
        if v["checksum"].as_str() != Some(&Self::sum(version, &data)) { return Err("checksum mismatch (file edited or damaged)".into()); }
        if version > self.current { return Err(format!("save is from a newer version ({version} > {})", self.current)); }
        if version == 0 { return Err("invalid version 0".into()); }
        Ok(self.migrations[(version as usize - 1)..].iter().fold(data, |d, m| m(d)))
    }
    /// Write to a temp file, flush, then rename: a crash mid-write never destroys the previous save.
    pub fn write(&self, path: &Path, data: &Value) -> std::io::Result<()> {
        let tmp = path.with_extension("tmp");
        let mut f = fs::File::create(&tmp)?; f.write_all(self.encode(data).as_bytes())?; f.sync_all()?;
        fs::rename(&tmp, path)
    }
    pub fn read(&self, path: &Path) -> Result<Value, String> { self.decode(&fs::read_to_string(path).map_err(|e| e.to_string())?) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn v1_to_v2(mut d: Value) -> Value { if let Some(h) = d.as_object_mut().and_then(|o| o.remove("hp")) { d["health"] = h; } d }
    fn v2_to_v3(mut d: Value) -> Value { d["coins"] = json!(d["coins"].as_u64().unwrap_or(0)); d["slots"] = json!(3); d }
    #[test]
    fn round_trip_and_checksum() {
        let f = SaveFormat::new(vec![v1_to_v2, v2_to_v3]);
        let d = json!({"health": 80, "coins": 12}); let t = f.encode(&d);
        assert_eq!(f.decode(&t).unwrap(), d);
        assert!(f.decode(&t.replace("80", "99")).unwrap_err().contains("checksum"));
        assert!(f.decode("{not json").unwrap_err().contains("corrupt"));
    }
    #[test]
    fn awkward_floats_survive_the_checksum() {
        let f = SaveFormat::new(vec![]);
        let vals: Vec<f64> = (1..400).map(|i| (i as f32 * 0.1234567_f32).sin() as f64 * 37.0 + 1.0 / 3.0 * i as f64).chain([0.1, 1e-7, 123456.789012345, f32::MAX as f64]).collect();
        let d = json!({ "p": vals });
        assert_eq!(f.decode(&f.encode(&d)).unwrap(), d, "a position written by the game must read back as the same save");
    }
    #[test]
    fn old_saves_migrate_forward_and_future_saves_are_refused() {
        let old = SaveFormat::new(vec![]); let new = SaveFormat::new(vec![v1_to_v2, v2_to_v3]);
        let t = old.encode(&json!({"hp": 55, "coins": 9}));
        assert_eq!(new.decode(&t).unwrap(), json!({"health": 55, "coins": 9, "slots": 3}));
        assert!(old.decode(&new.encode(&json!({}))).unwrap_err().contains("newer"));
    }
    #[test]
    fn atomic_write_replaces_and_reads_back() {
        let f = SaveFormat::new(vec![]); let dir = std::env::temp_dir().join(format!("sailor_save_{}", std::process::id())); fs::create_dir_all(&dir).unwrap();
        let p = dir.join("slot1.json");
        f.write(&p, &json!({"a": 1})).unwrap(); f.write(&p, &json!({"a": 2})).unwrap();
        assert_eq!(f.read(&p).unwrap(), json!({"a": 2})); assert!(!p.with_extension("tmp").exists());
        fs::remove_dir_all(dir).ok();
    }
}
