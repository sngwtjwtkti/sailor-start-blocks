//! The asset library: style-agnostic assets made of named parts with material roles, and style packs that dress those roles.
//! A skateboard is authored once (deck, trucks, wheels, grip); a style pack decides whether it reads as a cartoon toy or a worn street board.
//! A game says `"style": "street_realistic"` and `"assets": [{"asset":"skateboard","at":[0,0,0]}]`; `expand` turns that into plain models,
//! templates and placements before the project is validated, so nothing else in the engine needs to know the library exists.
//! The library itself is `library/assets.json` and `library/styles.json` (written by `library/gen_library.py`), embedded in the binary.
use crate::game::{Issue, Physics, Placement, Project, Surface, Template};
use crate::sdfmodel::{ModelSpec, Node};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    /// What the part is made of in the abstract (paint, wood, metal, rubber, concrete, glow...). The style pack decides what that looks like.
    pub role: String,
    /// Offset from the asset origin: x and z of the build-volume centre, y of the part's bottom above the asset's ground.
    pub at: [f32; 3],
    pub half: [f32; 2],
    pub height: f32,
    pub shape: Node,
    #[serde(default)] pub step: Option<f32>,
    #[serde(default)] pub max_tris: Option<u32>,
    /// Blocks the player (a solid box of the part's bounds).
    #[serde(default)] pub solid: bool,
    /// How much a realistic style roughs this part up (0 = never: glass, neon, clean paint).
    #[serde(default)] pub wears: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Socket { pub name: String, pub at: [f32; 3], /// What may attach here (wheel, grind, sit, light...).
    pub kind: String }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub id: String,
    pub category: String,
    pub tags: Vec<String>,
    /// Footprint and height of the whole asset in metres: [width x, height, depth z].
    pub size: [f32; 3],
    pub parts: Vec<Part>,
    #[serde(default)] pub sockets: Vec<Socket>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look { pub color: [f32; 3], #[serde(default)] pub surface: Option<Surface>, #[serde(default)] pub glow: f32 }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StylePack {
    pub id: String,
    pub name: String,
    pub roles: BTreeMap<String, Look>,
    /// Surface roughness in metres applied to parts that wear (0 = clean, toy-like).
    #[serde(default)] pub wear: f32,
    pub ground: crate::environment::Ground,
    pub hour: f32,
    pub air: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetUse { pub asset: String, pub at: [f32; 3], #[serde(default = "one")] pub count: u32, #[serde(default = "one_f")] pub spacing: f32 }
fn one() -> u32 { 1 }
fn one_f() -> f32 { 1.0 }

pub struct Library { pub assets: Vec<Asset>, pub styles: Vec<StylePack> }
pub fn library() -> Library {
    Library { assets: serde_json::from_str(include_str!("../library/assets.json")).expect("library/assets.json"),
              styles: serde_json::from_str(include_str!("../library/styles.json")).expect("library/styles.json") }
}
impl Library {
    pub fn asset(&self, id: &str) -> Option<&Asset> { self.assets.iter().find(|a| a.id == id) }
    pub fn style(&self, id: &str) -> Option<&StylePack> { self.styles.iter().find(|s| s.id == id) }
}

fn ok_id(s: &str) -> bool { !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') }

/// The production gates every asset and style must pass before it can ship (empty = clean). Meshing is checked too, so a part that vanishes is caught here.
pub fn gates(lib: &Library, mesh: bool) -> Vec<String> {
    let mut out = vec![]; let mut ids = BTreeSet::new();
    for a in &lib.assets {
        let w = format!("asset '{}'", a.id);
        if !ok_id(&a.id) || a.id.contains("__") { out.push(format!("{w}: id must be lowercase letters, digits, - or _")); }
        if !ids.insert(a.id.clone()) { out.push(format!("{w}: duplicate id")); }
        if a.tags.is_empty() || a.category.is_empty() { out.push(format!("{w}: needs a category and tags")); }
        if a.parts.is_empty() { out.push(format!("{w}: no parts")); }
        if a.size.iter().any(|s| !(*s > 0.0 && *s <= 120.0)) { out.push(format!("{w}: size must be 0..120 metres")); }
        let mut names = BTreeSet::new();
        for p in &a.parts {
            let pw = format!("{w} part '{}'", p.name);
            if !ok_id(&p.name) || p.name.contains("__") { out.push(format!("{pw}: bad name")); }
            if !names.insert(p.name.clone()) { out.push(format!("{pw}: duplicate part")); }
            if !ok_id(&p.role) { out.push(format!("{pw}: bad role")); }
            let m = model_of(p, None);
            for i in m.issues() { out.push(format!("{pw}: {i}")); }
            if p.at[1] < -1e-4 || p.at[1] + p.height > a.size[1] + 1e-3 { out.push(format!("{pw}: sticks out of the asset's height")); }
            if p.at[0].abs() + p.half[0] > a.size[0] * 0.5 + 1e-3 || p.at[2].abs() + p.half[1] > a.size[2] * 0.5 + 1e-3 { out.push(format!("{pw}: sticks out of the asset's footprint")); }
            if mesh && m.issues().is_empty() {
                let (_, idx) = m.build();
                if idx.is_empty() { out.push(format!("{pw}: meshes to nothing (thinner than its sampling step)")); }
            }
        }
        for s in &a.sockets { if s.at[0].abs() > a.size[0] * 0.5 + 1e-3 || s.at[2].abs() > a.size[2] * 0.5 + 1e-3 || s.at[1] < -1e-3 || s.at[1] > a.size[1] + 1e-3 { out.push(format!("{w}: socket '{}' is outside the asset", s.name)); } }
    }
    let roles: BTreeSet<&str> = lib.assets.iter().flat_map(|a| a.parts.iter().map(|p| p.role.as_str())).collect();
    for s in &lib.styles {
        if !ok_id(&s.id) { out.push(format!("style '{}': bad id", s.id)); }
        for r in &roles { if !s.roles.contains_key(*r) { out.push(format!("style '{}': no look for role '{r}' (every style must dress every role)", s.id)); } }
        for (r, l) in &s.roles { if l.color.iter().any(|c| !(0.0..=1.0).contains(c)) || !(0.0..=20.0).contains(&l.glow) { out.push(format!("style '{}' role '{r}': colour 0..1, glow 0..20", s.id)); } }
        for i in s.ground.issues() { out.push(format!("style '{}': {i}", s.id)); }
        if !(0.0..=0.05).contains(&s.wear) { out.push(format!("style '{}': wear 0..0.05 metres", s.id)); }
    }
    out
}

/// A part as a shape recipe, optionally roughened by a style's wear.
pub fn model_of(p: &Part, wear: Option<f32>) -> ModelSpec {
    let amp = wear.unwrap_or(0.0) * p.wears;
    let shape = if amp > 1e-5 { Node::Noise { of: Box::new(p.shape.clone()), amp, freq: 9.0, seed: 5 } } else { p.shape.clone() };
    ModelSpec { half: p.half, height: p.height, shape, detail: Default::default(), max_tris: p.max_tris, step: p.step, lights: None }
}

/// Replaces `style` and `assets` with the models, templates and placements they stand for. No-op when neither is used.
pub fn expand(p: &mut Project) -> Result<(), Vec<Issue>> {
    if p.style.is_none() && p.assets.is_empty() { return Ok(()); }
    let lib = library(); let mut bad = vec![];
    let ids = |v: Vec<&str>| v.join(", ");
    let Some(sid) = p.style.clone() else { return Err(vec![Issue::err("style", format!("assets need a style; choose one of: {}", ids(lib.styles.iter().map(|s| s.id.as_str()).collect())))]) };
    let Some(style) = lib.style(&sid) else { return Err(vec![Issue::err("style", format!("unknown style '{sid}'; choose one of: {}", ids(lib.styles.iter().map(|s| s.id.as_str()).collect())))]) };
    let uses = std::mem::take(&mut p.assets);
    for (i, u) in uses.iter().enumerate() {
        let Some(a) = lib.asset(&u.asset) else { bad.push(Issue::err(format!("assets[{i}].asset"), format!("unknown asset '{}'; the library has: {}", u.asset, ids(lib.assets.iter().map(|a| a.id.as_str()).collect())))); continue };
        if !(1..=64).contains(&u.count) { bad.push(Issue::err(format!("assets[{i}].count"), "count must be 1..64")); continue; }
        for part in &a.parts {
            let name = format!("{}__{}", a.id, part.name);
            if !p.models.contains_key(&name) {
                let look = &style.roles[&part.role];
                p.models.insert(name.clone(), model_of(part, Some(style.wear)));
                let mut tags = a.tags.clone(); tags.push(a.id.clone()); tags.push(a.category.clone());
                p.templates.insert(name.clone(), Template { model: Some(name.clone()), color: [look.color[0], look.color[1], look.color[2], 1.0], surface: look.surface, glow: look.glow, tags,
                    physics: if part.solid { Some(Physics::Static) } else { None }, ..Template::decor() });
            }
            p.objects.push(Placement { template: name, at: [u.at[0] + part.at[0], u.at[1] + part.at[1], u.at[2] + part.at[2]], count: u.count, spacing: u.spacing, turn: 0.0 });
        }
    }
    if p.environment.is_none() {
        p.environment = Some(crate::environment::EnvSpec { hour: Some(style.hour), air: style.air, plants: false, ground: Some(style.ground), ..Default::default() });
    }
    if bad.is_empty() { Ok(()) } else { Err(bad) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_asset_and_style_passes_the_production_gates() { let l = library(); let g = gates(&l, true); assert!(g.is_empty(), "{}", g.join("\n")); assert!(l.styles.len() >= 2 && l.assets.len() >= 4); }
    #[test]
    fn one_asset_two_styles_same_geometry_different_look() {
        let mk = |s: &str| { let j = format!(r#"{{"sailor":1,"name":"t","style":"{s}","player":{{"start":[0,0,8]}},"win_when":{{"test":"var","name":"score","op":">=","value":1}},"assets":[{{"asset":"skateboard","at":[0,0,0]}}]}}"#); Project::from_json(&j).unwrap_or_else(|e| panic!("{e:?}")).0 };
        let (a, b) = (mk("street_realistic"), mk("toy_cartoon"));
        assert_eq!(a.objects.len(), b.objects.len()); assert!(a.objects.len() >= 4);
        assert!(a.objects.iter().zip(&b.objects).all(|(x, y)| x.template == y.template && x.at == y.at), "same assets, same places");
        assert!(a.templates.values().zip(b.templates.values()).any(|(x, y)| x.color != y.color || x.surface != y.surface), "the style changes the look");
        assert!(a.environment.is_some() && b.environment.is_some());
    }
    #[test]
    fn unknown_ids_are_reported_with_the_choices() {
        let e = Project::from_json(r#"{"sailor":1,"name":"t","style":"nope","player":{"start":[0,0,8]},"assets":[]}"#).unwrap_err(); assert!(e[0].message.contains("street_realistic"), "{e:?}");
        let e = Project::from_json(r#"{"sailor":1,"name":"t","style":"toy_cartoon","player":{"start":[0,0,8]},"assets":[{"asset":"zeppelin","at":[0,0,0]}]}"#).unwrap_err(); assert!(e[0].message.contains("skateboard"), "{e:?}");
    }
}
