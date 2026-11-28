//! SailorAppearanceIR — renderer-independent materials (OpenPBR-style parameters) with declared
//! colour spaces for every texture. Colour in the IR is linear sRGB unless `working_space` says otherwise.
use super::graph::MaterialGraph;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const APPEARANCE_SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenPbr {
    pub base_color: [f32; 3],
    pub metalness: f32,
    pub roughness: f32,
    pub specular_ior: f32,
    pub coat_weight: f32,
    pub coat_roughness: f32,
    pub subsurface_weight: f32,
    pub subsurface_radius: [f32; 3],
    pub emission: [f32; 3],
    pub opacity: f32,
    pub normal_scale: f32,
}

impl Default for OpenPbr {
    fn default() -> Self {
        Self { base_color: [0.5; 3], metalness: 0.0, roughness: 0.5, specular_ior: 1.5, coat_weight: 0.0, coat_roughness: 0.1, subsurface_weight: 0.0, subsurface_radius: [1.0, 0.4, 0.25], emission: [0.0; 3], opacity: 1.0, normal_scale: 1.0 }
    }
}

impl OpenPbr {
    pub fn validate(&self) -> Vec<String> {
        let mut e = Vec::new();
        let unit = |n: &str, v: f32, e: &mut Vec<String>| if !(0.0..=1.0).contains(&v) { e.push(format!("{n} {v} outside [0,1]")) };
        for (i, c) in self.base_color.iter().enumerate() { unit(&format!("base_color[{i}]"), *c, &mut e) }
        unit("metalness", self.metalness, &mut e); unit("roughness", self.roughness, &mut e);
        unit("coat_weight", self.coat_weight, &mut e); unit("coat_roughness", self.coat_roughness, &mut e);
        unit("subsurface_weight", self.subsurface_weight, &mut e); unit("opacity", self.opacity, &mut e);
        if !(1.0..=3.0).contains(&self.specular_ior) { e.push(format!("specular_ior {} outside [1,3]", self.specular_ior)) }
        if self.emission.iter().any(|v| *v < 0.0) { e.push("emission is negative".into()) }
        if self.subsurface_radius.iter().any(|v| *v < 0.0) { e.push("subsurface_radius is negative".into()) }
        if self.metalness > 0.5 && self.subsurface_weight > 0.0 { e.push("metals cannot have subsurface scattering".into()) }
        e
    }
    pub fn clamp(&mut self) {
        for c in self.base_color.iter_mut() { *c = c.clamp(0.0, 1.0) }
        for v in [&mut self.metalness, &mut self.roughness, &mut self.coat_weight, &mut self.coat_roughness, &mut self.subsurface_weight, &mut self.opacity] { *v = v.clamp(0.0, 1.0) }
        self.specular_ior = self.specular_ior.clamp(1.0, 3.0);
        for c in self.emission.iter_mut().chain(self.subsurface_radius.iter_mut()) { *c = c.max(0.0) }
        if self.metalness > 0.5 { self.subsurface_weight = 0.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TexRef {
    /// "base_color" | "emission" | "roughness" | "metalness" | "normal" | "opacity" | ...
    pub channel: String,
    pub path: String,
    /// "srgb" | "linear_srgb" | "acescg" for colour, "data" for everything that is not colour.
    pub space: String,
    pub udim: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialAsset {
    pub name: String,
    /// Body region the material is assigned to (skin, horns, eyes, ...).
    pub region: String,
    pub params: OpenPbr,
    pub textures: Vec<TexRef>,
    pub graph: Option<MaterialGraph>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppearanceIR { pub schema: u32, pub name: String, pub working_space: String, pub seed: u64, pub materials: Vec<MaterialAsset> }

fn is_colour_channel(c: &str) -> bool { matches!(c, "base_color" | "emission" | "subsurface_color") }

impl AppearanceIR {
    pub fn new(name: &str, seed: u64) -> Self { Self { schema: APPEARANCE_SCHEMA, name: name.into(), working_space: "acescg".into(), seed, materials: vec![] } }
    pub fn to_json(&self) -> String { serde_json::to_string(self).expect("serialises") }
    pub fn from_json(s: &str) -> Result<Self, String> {
        let a: AppearanceIR = serde_json::from_str(s).map_err(|e| e.to_string())?;
        if a.schema != APPEARANCE_SCHEMA { Err(format!("unsupported appearance schema {}", a.schema)) } else { Ok(a) }
    }
    pub fn hash(&self) -> String { Sha256::digest(self.to_json().as_bytes()).iter().map(|b| format!("{b:02x}")).collect() }

    pub fn validate(&self) -> Vec<String> {
        let mut e = Vec::new();
        if !["acescg", "linear_srgb"].contains(&self.working_space.as_str()) { e.push(format!("unsupported working space {}", self.working_space)) }
        let mut names = std::collections::HashSet::new();
        for m in &self.materials {
            if !names.insert(&m.name) { e.push(format!("duplicate material {}", m.name)) }
            for p in m.params.validate() { e.push(format!("{}: {p}", m.name)) }
            for t in &m.textures {
                let colour = is_colour_channel(&t.channel);
                let ok = if colour { ["srgb", "linear_srgb", "acescg"].contains(&t.space.as_str()) } else { t.space == "data" };
                if !ok { e.push(format!("{}: texture {} declares space '{}' (colour channels need a colour space, data channels need 'data')", m.name, t.channel, t.space)) }
            }
            if let Some(g) = &m.graph { for p in g.validate() { e.push(format!("{}: graph {p}", m.name)) } }
        }
        e
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_validate_and_bad_values_are_named() {
        assert!(OpenPbr::default().validate().is_empty());
        let mut p = OpenPbr::default(); p.roughness = 1.4; p.specular_ior = 0.5; p.metalness = 1.0; p.subsurface_weight = 0.3; p.emission[1] = -1.0;
        let e = p.validate().join("|");
        assert!(e.contains("roughness") && e.contains("specular_ior") && e.contains("metals") && e.contains("emission"), "{e}");
        p.clamp(); assert!(p.validate().is_empty(), "{:?}", p.validate());
    }

    #[test]
    fn texture_colour_spaces_must_be_declared_correctly() {
        let mut ir = AppearanceIR::new("t", 1);
        ir.materials.push(MaterialAsset { name: "a".into(), region: "skin".into(), params: OpenPbr::default(), graph: None, textures: vec![
            TexRef { channel: "base_color".into(), path: "a_bc.png".into(), space: "srgb".into(), udim: true },
            TexRef { channel: "roughness".into(), path: "a_r.png".into(), space: "data".into(), udim: true }] });
        assert!(ir.validate().is_empty(), "{:?}", ir.validate());
        ir.materials[0].textures[1].space = "srgb".into();
        ir.materials[0].textures[0].space = "data".into();
        let e = ir.validate().join("|");
        assert!(e.contains("texture roughness") && e.contains("texture base_color"), "{e}");
    }

    #[test]
    fn round_trip_and_hash() {
        let mut ir = AppearanceIR::new("t", 3);
        ir.materials.push(MaterialAsset { name: "a".into(), region: "skin".into(), params: OpenPbr::default(), graph: None, textures: vec![] });
        let back = AppearanceIR::from_json(&ir.to_json()).unwrap();
        assert_eq!(ir, back); assert_eq!(ir.hash(), back.hash());
        let mut c = ir.clone(); c.materials[0].params.roughness = 0.51; assert_ne!(ir.hash(), c.hash());
        assert!(AppearanceIR::from_json(&ir.to_json().replace("\"schema\":1", "\"schema\":9")).is_err());
    }
}
