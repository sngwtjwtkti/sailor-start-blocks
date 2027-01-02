//! Scanned props: photogrammetry models (Poly Haven, CC0) baked by `tools/props/bake_props.py` into one file with three levels of detail, real materials,
//! cut-out leaves that move in the wind, and a collision hull. A template says `"prop": "oil_barrel"`; the landscape picks its trees, shrubs and rocks here too.
use crate::{environment::Biome, mesh::Vertex};
use glam::Vec3;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, serde::Deserialize)] struct Lod { verts: usize, tris: usize }
#[derive(Clone, Copy, Debug, serde::Deserialize)] struct Mat { cut: bool }
#[derive(Clone, Debug, serde::Deserialize)] struct Header { name: String, lods: Vec<Lod>, materials: Vec<Mat>, lo: [f32; 3], hi: [f32; 3], hull: Vec<[f32; 3]>, stem: Option<f32>, images: Vec<usize> }
#[derive(Debug)]
pub struct Prop { pub name: String, /// All levels of detail share one vertex list; `lods` index into it, finest first.
    pub vertices: Vec<Vertex>, pub lods: Vec<Vec<u32>>, pub cut: bool, pub lo: Vec3, pub hi: Vec3, pub hull: Vec<Vec3>, /// Trunk radius for trees: what you actually bump into.
    pub stem: Option<f32>, materials: usize, images: Vec<Vec<u8>> }
const STRIDE: usize = 34;
/// Draw mode of prop materials: `params.w` = MODE + first picture layer (see shader.wgsl).
pub const MODE: u32 = 200;

fn half(b: u16) -> f32 { let (s, e, m) = ((b >> 15) as u32, ((b >> 10) & 31) as i32, (b & 1023) as f32); let v = match e { 0 => m / 1024.0 * 2f32.powi(-14), 31 => 0.0, _ => (1.0 + m / 1024.0) * 2f32.powi(e - 15) }; if s == 1 { -v } else { v } }
impl Prop {
    pub fn parse(b: &[u8]) -> Result<Self, String> {
        let u = |o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()) as usize).ok_or("prop file is cut short".to_string());
        if b.get(..4) != Some(b"SPRP") || u(4)? != 1 { return Err("not a version 1 .prop file".into()); }
        let hl = u(8)?; let h: Header = serde_json::from_slice(b.get(12..12usize.saturating_add(hl)).ok_or("prop header is cut short")?).map_err(|e| format!("prop header: {e}"))?;
        if h.lods.is_empty() || h.lods.len() > 4 || h.materials.is_empty() || h.materials.len() > 15 || h.images.len() != h.materials.len() * 3 || h.lods.iter().any(|l| l.verts == 0 || l.verts > 400_000 || l.tris > 400_000) { return Err("prop size is out of range".into()); }
        let total = h.lods.iter().map(|l| l.verts * STRIDE + l.tris * 12).chain(h.images.iter().copied()).try_fold(12 + hl, |a: usize, x| a.checked_add(x)).ok_or("prop is too big")?; if b.len() != total { return Err(format!("prop file is {} bytes, its header says {total}", b.len())); }
        let (mut vertices, mut lods, mut o) = (vec![], vec![], 12 + hl); let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap()); let s = |o: usize| i16::from_le_bytes([b[o], b[o + 1]]) as f32 / 32767.0;
        for l in &h.lods { let first = vertices.len() as u32;
            for k in 0..l.verts { let q = o + k * STRIDE; let m = b[q + 25] as usize; let pos = [f(q), f(q + 4), f(q + 8)]; if m >= h.materials.len() || pos.iter().any(|x| !x.is_finite()) { return Err(format!("prop vertex {k} is invalid")); }
                // tangent.w carries the winding sign, which of the prop's materials this is, and whether that material is cut out.
                let w = (1 + m + if h.materials[m].cut { 16 } else { 0 }) as f32 * if (b[q + 24] as i8) < 0 { -1.0 } else { 1.0 };
                vertices.push(Vertex { pos, normal: [s(q + 12), s(q + 14), s(q + 16)], tangent: [s(q + 18), s(q + 20), s(q + 22), w], uv: [half(u16::from_le_bytes([b[q + 26], b[q + 27]])), half(u16::from_le_bytes([b[q + 28], b[q + 29]]))], joints: [0, b[q + 30] as u32, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] }); }
            o += l.verts * STRIDE; let idx: Vec<u32> = b[o..o + l.tris * 12].chunks_exact(4).map(|x| u32::from_le_bytes(x.try_into().unwrap())).collect(); o += l.tris * 12;
            if idx.iter().any(|i| *i as usize >= l.verts) { return Err("prop triangle points outside the mesh".into()); } lods.push(idx.into_iter().map(|i| i + first).collect()); }
        let images = h.images.iter().map(|n| { let d = b[o..o + n].to_vec(); o += n; d }).collect();
        Ok(Self { name: h.name, vertices, lods, cut: h.materials.iter().any(|m| m.cut), lo: h.lo.into(), hi: h.hi.into(), hull: h.hull.iter().map(|p| (*p).into()).collect(), stem: h.stem, materials: h.materials.len(), images })
    }
    pub fn size(&self) -> Vec3 { self.hi - self.lo }
    /// What blocks a walker, as half sizes of a box standing on the ground: the trunk for a tree, the whole thing otherwise.
    pub fn solid(&self) -> Vec3 { let s = self.size() * 0.5; match self.stem { Some(r) => Vec3::new(r.max(0.08), s.y, r.max(0.08)), None => s } }
}
static STORE: Mutex<Vec<(String, Arc<Prop>)>> = Mutex::new(Vec::new());
pub fn provide(name: &str, bytes: &[u8]) -> Result<Arc<Prop>, String> { let p = Arc::new(Prop::parse(bytes)?); let mut s = STORE.lock().unwrap(); s.retain(|x| x.0 != name); s.push((name.into(), p.clone())); Ok(p) }
pub fn load(name: &str) -> Result<Arc<Prop>, String> { if let Some(p) = STORE.lock().unwrap().iter().find(|x| x.0 == name) { return Ok(p.1.clone()); } provide(name, &crate::actor::file(name, "prop")?) }
pub const BUILT_IN: &[&str] = &["oak", "round_tree", "jacaranda", "quiver_tree", "fir", "pine", "bush", "low_bush", "wild_bush", "fern", "grass_clump", "weed", "daisy", "boulder", "desert_boulder", "mossy_rocks", "rock", "stump", "fallen_trunk", "oil_barrel", "fuel_barrel",
    "military_crate", "crate", "crate_slats", "cardboard_box", "plastic_crate", "road_barrier", "hydrant", "trash_can", "covered_car", "tyre", "bench", "street_bench", "picnic_table", "plastic_chair", "wood_table", "wood_chair", "planter", "gas_tank", "cement_bag", "statue", "horse_statue",
    "fire_pit", "utility_box", "shutter", "wood_barrels", "street_lamp", "treasure_chest", "bucket",
    "apartments", "townhouse", "cottage", "warehouse", "brick_block",
    "ship", "galleon", "warship", "pinnace", "cliff", "cliff_tall", "sea_rock", "reef", "cannon", "fort_tower", "fort_wall", "pier", "lantern", "estoc", "saber", "katana", "mace", "war_hammer", "axe", "kite_shield", "bull_head",
    "sofa", "armchair", "gothic_bed", "gothic_cabinet", "gothic_table", "gothic_commode", "chandelier", "candles", "grandfather_clock", "portrait", "picture", "bookshelf", "dining_table", "dining_chair", "oil_lamp", "mirror", "books", "house_plant",
    "console_table", "marble_bust", "vase", "chess_set", "stove", "rocking_chair", "wall_sconce", "lion_head", "iron_gate"];

/// Plants of a landscape, by scatter kind (0 tree, 1 bush, 2 rock, 3 fern, 4 log, 5 ground cover): prop name and base scale.
pub fn flora(b: Biome, kind: u8) -> &'static [(&'static str, f32)] {
    match (b, kind) {
        (Biome::Forest, 0) => &[("fir", 1.1), ("pine", 1.15), ("oak", 2.3), ("fir", 1.4)], (Biome::Meadow, 0) => &[("round_tree", 1.5), ("oak", 2.0), ("jacaranda", 0.42)],
        (Biome::Rocky, 0) => &[("quiver_tree", 1.7), ("pine", 0.8), ("quiver_tree", 1.2)], (Biome::Grove, 0) => &[("oak", 2.2), ("round_tree", 1.7), ("oak", 2.6), ("jacaranda", 0.46)],
        (Biome::Rocky, 1) => &[("wild_bush", 0.7)], (_, 1) => &[("bush", 0.9), ("wild_bush", 0.8)],
        (Biome::Rocky, 2) => &[("desert_boulder", 0.8), ("boulder", 1.1)], (_, 2) => &[("mossy_rocks", 0.7), ("boulder", 0.9)],
        (_, 3) => &[("fern", 1.3)], (_, 4) => &[("fallen_trunk", 1.5), ("stump", 0.9)],
        (Biome::Rocky, _) => &[("weed", 2.2), ("rock", 1.4)], (Biome::Forest, _) => &[("fern", 0.8), ("grass_clump", 1.6), ("weed", 2.0)], _ => &[("grass_clump", 1.7), ("daisy", 1.2), ("grass_clump", 2.1), ("weed", 2.0)],
    }
}
/// The four ground scans (grass, soil, rock, snow) of a landscape.
pub fn ground_of(b: Biome) -> &'static str { match b { Biome::Forest => "ground_forest", Biome::Rocky => "ground_dry", _ => "ground_temperate" } }
static GROUND: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// First picture layer of the running game's ground scans plus one; 0 = none, the shader paints its own.
pub fn ground_layer() -> u32 { GROUND.load(std::sync::atomic::Ordering::Relaxed) }
#[derive(Clone)] struct Slot { mesh: u32, name: String, p: Arc<Prop>, layer: u32 }
static SLOTS: Mutex<Vec<Slot>> = Mutex::new(Vec::new()); static BIOME: Mutex<Option<Biome>> = Mutex::new(None);
pub fn set_biome(b: Option<Biome>) { *BIOME.lock().unwrap() = b; }
/// Loads the props a game draws and gives them mesh slots from `first`. Call once before the renderer is built (stage.rs does).
pub fn prepare(p: &crate::game::Project, first: u32) {
    let mut names: Vec<String> = vec![]; let mut want = |n: &str| if !names.iter().any(|x| x == n) { names.push(n.into()) };
    for t in p.templates.values() { if let Some(n) = &t.prop { want(n); } if let Some(f) = &t.fight { for n in f.props() { want(n); } } } for n in p.player.fight.iter().flat_map(|f| f.props()) { want(n); } if let Some(n) = &p.player.holds { want(n); } if let Some(n) = p.player.vehicle.as_ref().and_then(|v| v.prop.as_ref()) { want(n); }
    let soil = p.environment.as_ref().map(|e| ground_of(e.biome)); if let Some(g) = soil { want(g); }
    let wild = p.environment.as_ref().filter(|e| e.plants).map(|e| e.biome); if let Some(b) = wild { for k in 0..6 { for (n, _) in flora(b, k) { want(n); } } }
    let (mut out, mut layer) = (vec![], 0); for n in names { match load(&n) { Ok(p) => { let l = layer; layer += p.materials as u32; out.push(Slot { mesh: first + out.len() as u32, name: n, p, layer: l }); } Err(e) => eprintln!("{e}; drawing the plain shape") } }
    GROUND.store(soil.and_then(|g| out.iter().find(|s: &&Slot| s.name == g)).map_or(0, |s| s.layer + 1), std::sync::atomic::Ordering::Relaxed);
    *SLOTS.lock().unwrap() = out; *BIOME.lock().unwrap() = wild;
}
/// (prop, first picture layer) in mesh-slot order.
pub fn meshes() -> Vec<(Arc<Prop>, u32)> { SLOTS.lock().unwrap().iter().map(|s| (s.p.clone(), s.layer)).collect() }
pub fn mesh_of(name: &str) -> Option<u32> { SLOTS.lock().unwrap().iter().find(|s| s.name == name).map(|s| s.mesh) }
/// Which prop a scattered plant is, and its base scale: the same answer for the picture and for the physics.
pub fn plant_name(kind: u8, pos: Vec3) -> Option<(&'static str, f32)> { let b = (*BIOME.lock().unwrap())?; let f = flora(b, kind); let pick = crate::terrain::hash((pos.x * 31.0) as i32, (pos.z * 17.0) as i32, 97); Some(f[((pick.clamp(0.0, 0.999) * f.len() as f32) as usize).min(f.len() - 1)]) }
/// Mesh and scale for a scattered plant, or None when this game has no scanned plants (then the built-in ones are drawn).
pub fn plant(kind: u8, pick: f32) -> Option<(u32, f32)> { let b = (*BIOME.lock().unwrap())?; let f = flora(b, kind); let (n, s) = f[((pick.clamp(0.0, 0.999) * f.len() as f32) as usize).min(f.len() - 1)]; Some((mesh_of(n)?, s)) }
impl Prop {
    /// One material: colour (alpha = metal, or the cut-out mask) and surface (normal xy, roughness, occlusion), `size` square.
    pub fn picture(&self, material: usize, size: u32) -> crate::actor::Picture {
        let dec = |d: &[u8]| -> Vec<u8> { image::load_from_memory(d).map(|i| if i.width() == size && i.height() == size { i } else { i.resize_exact(size, size, image::imageops::FilterType::Triangle) }.to_rgba8().into_raw()).unwrap_or_else(|_| [128u8, 128, 200, 255].repeat((size * size) as usize)) };
        let c = &self.images[material * 3..material * 3 + 3]; let (mut albedo, mut normal, extra) = (dec(&c[0]), dec(&c[1]), dec(&c[2]));
        for ((a, n), e) in albedo.chunks_exact_mut(4).zip(normal.chunks_exact_mut(4)).zip(extra.chunks_exact(4)) { a[3] = e[1]; n[3] = e[0]; } crate::actor::Picture { albedo, normal }
    }
}
/// Every material of every prop in the game, in layer order: which prop, which of its materials.
pub fn layers() -> Vec<(Arc<Prop>, usize)> { SLOTS.lock().unwrap().iter().flat_map(|s| (0..s.p.images.len() / 3).map(|m| (s.p.clone(), m)).collect::<Vec<_>>()).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn every_built_in_prop_loads_with_three_levels_and_sane_size() {
        for n in BUILT_IN { let p = load(n).unwrap_or_else(|e| panic!("{n}: {e}")); assert_eq!(p.lods.len(), 3, "{n}"); assert!(p.lods[0].len() > p.lods[2].len(), "{n}: far level is lighter"); let s = p.size(); /* blades and framed things are honestly thin; they have their own, tighter limits */ let thin = ["estoc", "saber", "katana", "war_hammer", "portrait", "picture", "mirror"].contains(n); if thin { assert!(s.min_element() > 0.015 && s.min_element() < 0.16 && s.max_element() > 0.4 && s.max_element() < 1.6, "{n}: {s}"); } else { assert!(s.min_element() > 0.03 && s.max_element() < 60.0, "{n}: {s}"); } assert!(p.lo.y.abs() < if p.size().y > 4.0 && p.stem.is_none() { 2.0 } else if p.cut { 0.25 } else { 0.05 }, "{n} stands on the ground: {}", p.lo.y); assert!(p.hull.len() >= 4, "{n}"); }
    }
    #[test] fn landscapes_only_name_props_that_exist() { for b in [Biome::Forest, Biome::Meadow, Biome::Rocky, Biome::Grove] { for k in 0..6 { for (n, s) in flora(b, k) { assert!(BUILT_IN.contains(n), "{n}"); assert!(*s > 0.0); } } } }
    #[test] fn broken_prop_files_are_refused() { let d = crate::actor::file("rock", "prop").unwrap(); assert!(Prop::parse(&d[..d.len() - 1]).is_err()); assert!(Prop::parse(b"SPRP").is_err()); assert!(Prop::parse(&d).is_ok()); }
}
