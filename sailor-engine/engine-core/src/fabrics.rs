//! Fabric PBR library (CC0, ambientCG): real colour / normal / roughness maps for sewn garments.
//! `library.json` lists fabrics; a fabric's id in the engine is 10 + its index. Maps are tiled by physical size (metres), so
//! weave scale is correct on every garment regardless of the pattern panel size.
//! Colour is stored as "tint" (mean-normalised detail that multiplies the garment colour) or "print" (used as-is, e.g. plaid).
use image::RgbaImage;

pub struct FabricLib { pub names: Vec<String>, pub color: Vec<RgbaImage>, pub nr: Vec<RgbaImage>, pub size: u32 }

fn s2l(c: f32) -> f32 { if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }
fn l2s(c: f32) -> f32 { let c = c.clamp(0.0, 1.0); if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } }

pub fn default_dir() -> Option<String> {
    if let Ok(d) = std::env::var("SAILOR_FABRICS") { return Some(d); }
    ["sailor-engine/tools/fabrics/library", "tools/fabrics/library", "../tools/fabrics/library", "../../tools/fabrics/library"].iter()
        .find(|p| std::path::Path::new(&format!("{p}/library.json")).exists()).map(|s| s.to_string())
}

pub fn load(dir: &str) -> Result<FabricLib, String> {
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{dir}/library.json")).map_err(|e| format!("{dir}/library.json: {e}"))?).map_err(|e| e.to_string())?;
    let size = j["size"].as_u64().unwrap_or(1024) as u32;
    let (mut names, mut color, mut nr) = (vec![], vec![], vec![]);
    for f in j["fabrics"].as_array().ok_or("library.json: no fabrics")? {
        let name = f["name"].as_str().ok_or("fabric without name")?.to_string();
        let rd = |k: &str| -> Result<RgbaImage, String> {
            let p = format!("{dir}/{}", f[k].as_str().ok_or(format!("{name}: no {k}"))?);
            Ok(image::open(&p).map_err(|e| format!("{p}: {e}"))?.resize_exact(size, size, image::imageops::FilterType::Triangle).to_rgba8())
        };
        let (c, n, r) = (rd("color")?, rd("normal")?, rd("rough")?);
        let print = f["mode"].as_str() == Some("print");
        let tile = (f["tile_m"].as_f64().unwrap_or(0.25) as f32).clamp(0.02, 1.0);
        let nstr = f["normal_strength"].as_f64().unwrap_or(1.0) as f32;
        // colour: tint fabrics keep only the weave/mottling pattern (mean 1 per channel, stored x0.5); print fabrics keep their dyes
        let mut mean = [0f64; 3];
        for p in c.pixels() { for k in 0..3 { mean[k] += s2l(p[k] as f32 / 255.0) as f64; } }
        let cnt = (c.width() * c.height()) as f64; for k in 0..3 { mean[k] = (mean[k] / cnt).max(1e-4); }
        let mut col = c.clone();
        for p in col.pixels_mut() {
            for k in 0..3 {
                let l = s2l(p[k] as f32 / 255.0);
                let v = if print { l } else { 0.5 * l / mean[k] as f32 };
                p[k] = (l2s(v) * 255.0 + 0.5) as u8;
            }
            p[3] = if print { 255 } else { 128 };
        }
        let mut m = RgbaImage::new(size, size);
        for (x, y, p) in m.enumerate_pixels_mut() {
            let (a, b) = (n.get_pixel(x, y), r.get_pixel(x, y));
            // normal xy re-scaled by the strength, then re-encoded; roughness in blue; tile size (metres) in alpha
            let nx = ((a[0] as f32 / 127.5 - 1.0) * nstr).clamp(-1.0, 1.0); let ny = ((a[1] as f32 / 127.5 - 1.0) * nstr).clamp(-1.0, 1.0);
            *p = image::Rgba([((nx * 0.5 + 0.5) * 255.0 + 0.5) as u8, ((ny * 0.5 + 0.5) * 255.0 + 0.5) as u8, b[0], (tile * 255.0 + 0.5) as u8]);
        }
        names.push(name); color.push(col); nr.push(m);
    }
    Ok(FabricLib { names, color, nr, size })
}

impl FabricLib {
    /// Engine fabric id for a name ("wool_suiting") or a plain number ("2" = procedural twill).
    pub fn id(&self, tok: &str) -> Option<f32> {
        if let Ok(n) = tok.trim().parse::<f32>() { return Some(n); }
        self.names.iter().position(|n| n == tok.trim()).map(|i| 10.0 + i as f32)
    }
}
