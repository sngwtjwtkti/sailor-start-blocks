//! Creature appearance from a text description: covering (scales / fur / feathers / skin), colours
//! and per-part materials (horns, claws, armour, wings, eyes). Pure keyword grammar plus seeded
//! variation — deterministic, no model. Unknown words fall back to defaults; nothing is asked.
use super::graph::{Kind, MaterialGraph};
use super::ir::*;
use super::procedural::hash3;

fn colour(word: &str) -> Option<([f32; 3], bool)> {
    Some(match word {
        "red" | "crimson" => ([0.55, 0.05, 0.04], false),
        "blue" | "azure" => ([0.05, 0.15, 0.60], false),
        "green" | "emerald" => ([0.08, 0.40, 0.10], false),
        "orange" => ([0.80, 0.30, 0.04], false),
        "purple" | "violet" => ([0.30, 0.08, 0.50], false),
        "black" => ([0.02, 0.02, 0.02], false),
        "white" => ([0.85, 0.85, 0.85], false),
        "brown" => ([0.35, 0.22, 0.12], false),
        "gold" | "golden" => ([1.00, 0.77, 0.34], true),
        "silver" => ([0.95, 0.93, 0.88], true),
        "bronze" => ([0.80, 0.50, 0.20], true),
        "steel" => ([0.60, 0.60, 0.62], true),
        "iron" => ([0.56, 0.57, 0.58], true),
        _ => return None,
    })
}

fn region_of(word: &str) -> Option<&'static str> {
    let w = word.trim_end_matches('s');
    Some(match w { "horn" => "horns", "claw" => "claws", "armor" | "armour" | "plate" => "armor", "eye" => "eyes", "wing" => "wings", "tail" => "tail", "mane" => "mane", "tooth" | "teeth" | "fang" => "teeth", _ => return None })
}

fn scales_graph(seed: u32) -> MaterialGraph {
    let mut g = MaterialGraph::new();
    let v = g.add(Kind::Voronoi { scale: 14.0, seed, cell: false }, &[]);
    let r = g.add(Kind::Ramp(vec![(0.0, 1.0), (0.45, 0.8), (0.7, 0.0)]), &[v]);
    let n = g.add(Kind::Noise { scale: 3.0, octaves: 3, seed: seed ^ 0x55 }, &[]);
    let half = g.add(Kind::Const(0.5), &[]);
    let m = g.add(Kind::Mix, &[r, n, half]);
    g.output = g.add(Kind::Saturate, &[m]);
    g
}
fn noise_graph(scale: f32, octaves: u32, seed: u32) -> MaterialGraph { let mut g = MaterialGraph::new(); g.output = g.add(Kind::Noise { scale, octaves, seed }, &[]); g }

fn tex(name: &str, colour_channels: &[&str], data_channels: &[&str]) -> Vec<TexRef> {
    let mut t: Vec<TexRef> = colour_channels.iter().map(|c| TexRef { channel: (*c).into(), path: format!("{name}_{c}.png"), space: "srgb".into(), udim: true }).collect();
    t.extend(data_channels.iter().map(|c| TexRef { channel: (*c).into(), path: format!("{name}_{c}.png"), space: "data".into(), udim: true }));
    t
}

pub fn generate(desc: &str, seed: u64) -> AppearanceIR {
    let lower = desc.to_ascii_lowercase();
    let tokens: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphabetic()).filter(|t| !t.is_empty()).collect();
    let s32 = (seed ^ (seed >> 32)) as u32;
    // colour words bind to the region noun that follows; a colour with no noun after it is the body colour.
    let mut body: Option<([f32; 3], bool)> = None;
    let mut parts: Vec<(&'static str, ([f32; 3], bool))> = vec![];
    for (i, t) in tokens.iter().enumerate() {
        if let Some(c) = colour(t) {
            match tokens.get(i + 1).and_then(|n| region_of(n)) { Some(r) => parts.push((r, c)), None => if body.is_none() { body = Some(c) } }
        }
    }
    let has = |ws: &[&str]| tokens.iter().any(|t| ws.iter().any(|w| t.starts_with(w)));
    let covering = if has(&["scal", "reptil", "lizard", "dragon", "snake"]) { "scales" } else if has(&["fur", "fluff", "hairy", "wolf", "fox"]) { "fur" } else if has(&["feather", "bird", "owl", "eagle"]) { "feathers" } else { "skin" };
    let jitter = |k: u32| (hash3(k as i32, 7, 3, s32) - 0.5) * 0.1;
    let mut bc = body.map(|b| b.0).unwrap_or([0.35, 0.22, 0.12]);
    for (i, c) in bc.iter_mut().enumerate() { *c = (*c * (1.0 + jitter(i as u32))).clamp(0.0, 1.0) }
    let body_metal = body.map(|b| b.1).unwrap_or(false);

    let mut ir = AppearanceIR::new(desc, seed);
    let mut body_p = OpenPbr { base_color: bc, ..Default::default() };
    let graph;
    match covering {
        "scales" => { body_p.roughness = 0.35; body_p.coat_weight = 0.3; body_p.coat_roughness = 0.2; graph = Some(scales_graph(s32)) }
        "fur" => { body_p.roughness = 0.75; body_p.subsurface_weight = 0.1; graph = Some(noise_graph(40.0, 4, s32)) }
        "feathers" => { body_p.roughness = 0.45; body_p.coat_weight = 0.15; graph = Some(noise_graph(25.0, 3, s32)) }
        _ => { body_p.roughness = 0.55; body_p.subsurface_weight = 0.35; body_p.subsurface_radius = [1.0, 0.4, 0.25]; graph = Some(noise_graph(60.0, 4, s32)) }
    }
    if body_metal { body_p.metalness = 1.0; body_p.roughness = 0.3; body_p.subsurface_weight = 0.0; body_p.coat_weight = 0.0 }
    body_p.clamp();
    ir.materials.push(MaterialAsset { name: "body".into(), region: covering.into(), params: body_p, textures: tex("body", &["base_color"], &["roughness", "normal"]), graph });

    for (region, (c, metal)) in &parts {
        if *region == "eyes" { continue }
        let mut p = OpenPbr { base_color: *c, roughness: if *metal { 0.25 } else { 0.4 }, metalness: if *metal { 1.0 } else { 0.0 }, ..Default::default() };
        if *region == "wings" && !*metal { p.subsurface_weight = 0.3 }
        p.clamp();
        ir.materials.push(MaterialAsset { name: (*region).into(), region: (*region).into(), params: p, textures: tex(region, &["base_color"], &["roughness"]), graph: None });
    }
    for r in ["horns", "claws"] {
        if has(&[&r[..4]]) && !parts.iter().any(|(p, _)| *p == r) {
            let p = OpenPbr { base_color: [0.8, 0.75, 0.6], roughness: 0.4, ..Default::default() };
            ir.materials.push(MaterialAsset { name: r.into(), region: r.into(), params: p, textures: tex(r, &["base_color"], &["roughness"]), graph: None });
        }
    }
    let eye = parts.iter().find(|(r, _)| *r == "eyes").map(|(_, c)| c.0).unwrap_or([0.12, 0.07, 0.03]);
    ir.materials.push(MaterialAsset { name: "eyes".into(), region: "eyes".into(), params: OpenPbr { base_color: eye, roughness: 0.03, coat_weight: 1.0, coat_roughness: 0.02, ..Default::default() }, textures: tex("eyes", &["base_color"], &[]), graph: None });
    ir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_bind_to_the_noun_that_follows() {
        let ir = generate("scaly blue dragon with gold horns", 11);
        assert!(ir.validate().is_empty(), "{:?}", ir.validate());
        let body = &ir.materials[0]; let horns = ir.materials.iter().find(|m| m.region == "horns").unwrap();
        assert_eq!(body.region, "scales");
        assert!(body.params.base_color[2] > body.params.base_color[0] * 3.0, "blue body {:?}", body.params.base_color);
        assert_eq!(horns.params.metalness, 1.0);
        assert!(horns.params.base_color[0] > horns.params.base_color[2], "gold horns {:?}", horns.params.base_color);
        assert!(ir.materials.iter().any(|m| m.region == "eyes"));
    }

    #[test]
    fn covering_is_chosen_from_the_description() {
        for (d, c) in [("a fluffy white fox", "fur"), ("emerald snake", "scales"), ("brown owl", "feathers"), ("a pale goblin", "skin")] {
            let ir = generate(d, 1); assert_eq!(ir.materials[0].region, c, "{d}"); assert!(ir.validate().is_empty(), "{d}: {:?}", ir.validate());
        }
        let skin = generate("goblin", 1); assert!(skin.materials[0].params.subsurface_weight > 0.2);
    }

    #[test]
    fn deterministic_per_seed_and_varied_across_seeds() {
        let (a, b, c) = (generate("red wolf", 5), generate("red wolf", 5), generate("red wolf", 6));
        assert_eq!(a.hash(), b.hash()); assert_ne!(a.hash(), c.hash());
        assert!(c.validate().is_empty());
    }

    #[test]
    fn metal_words_without_a_noun_make_a_metal_body_and_unknown_text_still_works() {
        let m = generate("gilded gold golem", 2); assert_eq!(m.materials[0].params.metalness, 1.0); assert!(m.validate().is_empty());
        let u = generate("???", 3); assert!(u.validate().is_empty() && !u.materials.is_empty());
    }
}
