//! The component registry from the v2 spec: every component is declared once (name, group, fields, whether it enters the
//! state hash, whether it replicates), and the project schema is generated from this table so the engine and the contract cannot drift.
//! `implemented` is the honest column: a component the spec names but no system runs yet is listed as false, and the project
//! checker says so instead of silently accepting it.
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty { Num, Int, Bool, Text, Vec3, Color, Tags, Any }
pub struct Field { pub name: &'static str, pub ty: Ty, pub default: &'static str }
pub struct Component { pub name: &'static str, pub group: &'static str, pub hashed: bool, pub replicated: bool, pub implemented: bool, pub fields: &'static [Field] }

macro_rules! f { ($n:expr, $t:expr, $d:expr) => { Field { name: $n, ty: $t, default: $d } }; }

/// Groups and component names are exactly the spec's table (section 4).
pub const COMPONENTS: &[Component] = &[
    // Space
    Component { name: "transform", group: "Space", hashed: true, replicated: true, implemented: true, fields: &[f!("position", Ty::Vec3, "[0,0,0]"), f!("rotation_y", Ty::Num, "0"), f!("scale", Ty::Vec3, "[1,1,1]")] },
    Component { name: "parent", group: "Space", hashed: true, replicated: true, implemented: false, fields: &[f!("entity", Ty::Text, "")] },
    Component { name: "bounds", group: "Space", hashed: false, replicated: false, implemented: false, fields: &[f!("half", Ty::Vec3, "[0.5,0.5,0.5]")] },
    Component { name: "layer", group: "Space", hashed: true, replicated: false, implemented: false, fields: &[f!("name", Ty::Text, "default")] },
    Component { name: "tag", group: "Space", hashed: true, replicated: false, implemented: true, fields: &[f!("tags", Ty::Tags, "[]")] },
    Component { name: "prefab", group: "Space", hashed: false, replicated: false, implemented: true, fields: &[f!("id", Ty::Text, "")] },
    // Look
    Component { name: "mesh", group: "Look", hashed: false, replicated: false, implemented: true, fields: &[f!("shape", Ty::Text, "box"), f!("size", Ty::Vec3, "[0.5,0.5,0.5]")] },
    Component { name: "skinned_mesh", group: "Look", hashed: false, replicated: false, implemented: false, fields: &[] },
    Component { name: "material", group: "Look", hashed: false, replicated: false, implemented: true, fields: &[f!("color", Ty::Color, "[1,1,1,1]")] },
    Component { name: "character", group: "Look", hashed: false, replicated: false, implemented: false, fields: &[f!("preset", Ty::Text, "")] },
    Component { name: "light", group: "Look", hashed: false, replicated: false, implemented: false, fields: &[] },
    Component { name: "decal", group: "Look", hashed: false, replicated: false, implemented: false, fields: &[] },
    Component { name: "particles", group: "Look", hashed: false, replicated: false, implemented: false, fields: &[] },
    Component { name: "trail", group: "Look", hashed: false, replicated: false, implemented: false, fields: &[] },
    Component { name: "sky", group: "Look", hashed: false, replicated: false, implemented: false, fields: &[] },
    Component { name: "water", group: "Look", hashed: false, replicated: false, implemented: false, fields: &[] },
    Component { name: "terrain", group: "Look", hashed: false, replicated: false, implemented: false, fields: &[] },
    Component { name: "foliage", group: "Look", hashed: false, replicated: false, implemented: false, fields: &[] },
    // Physics
    Component { name: "body", group: "Physics", hashed: true, replicated: true, implemented: true, fields: &[f!("kind", Ty::Text, "kinematic"), f!("mass", Ty::Num, "5")] },
    Component { name: "collider", group: "Physics", hashed: true, replicated: false, implemented: true, fields: &[f!("shape", Ty::Text, "box"), f!("half", Ty::Vec3, "[0.5,0.5,0.5]")] },
    Component { name: "trigger", group: "Physics", hashed: true, replicated: false, implemented: true, fields: &[f!("reach", Ty::Num, "0.3")] },
    Component { name: "joint", group: "Physics", hashed: true, replicated: true, implemented: false, fields: &[] },
    Component { name: "character_controller", group: "Physics", hashed: true, replicated: true, implemented: true, fields: &[f!("speed", Ty::Num, "6"), f!("jump", Ty::Num, "8")] },
    Component { name: "vehicle", group: "Physics", hashed: true, replicated: true, implemented: false, fields: &[] },
    Component { name: "projectile", group: "Physics", hashed: true, replicated: true, implemented: true, fields: &[f!("velocity", Ty::Vec3, "[0,0,-1]")] },
    // Gameplay
    Component { name: "health", group: "Gameplay", hashed: true, replicated: true, implemented: true, fields: &[f!("max", Ty::Num, "100"), f!("current", Ty::Num, "100")] },
    Component { name: "damage", group: "Gameplay", hashed: true, replicated: false, implemented: true, fields: &[f!("amount", Ty::Num, "1")] },
    Component { name: "team", group: "Gameplay", hashed: true, replicated: true, implemented: false, fields: &[f!("id", Ty::Int, "0")] },
    Component { name: "inventory", group: "Gameplay", hashed: true, replicated: true, implemented: false, fields: &[] },
    Component { name: "pickup", group: "Gameplay", hashed: true, replicated: true, implemented: true, fields: &[f!("value", Ty::Int, "1")] },
    Component { name: "weapon", group: "Gameplay", hashed: true, replicated: true, implemented: false, fields: &[] },
    Component { name: "ability", group: "Gameplay", hashed: true, replicated: true, implemented: false, fields: &[] },
    Component { name: "stats", group: "Gameplay", hashed: true, replicated: true, implemented: false, fields: &[] },
    Component { name: "status_effect", group: "Gameplay", hashed: true, replicated: true, implemented: false, fields: &[] },
    Component { name: "interactable", group: "Gameplay", hashed: true, replicated: false, implemented: false, fields: &[] },
    Component { name: "checkpoint", group: "Gameplay", hashed: true, replicated: false, implemented: false, fields: &[] },
    Component { name: "objective", group: "Gameplay", hashed: true, replicated: false, implemented: false, fields: &[] },
    // AI
    Component { name: "brain", group: "AI", hashed: true, replicated: false, implemented: true, fields: &[f!("kind", Ty::Text, "static"), f!("speed", Ty::Num, "2")] },
    Component { name: "perception", group: "AI", hashed: true, replicated: false, implemented: false, fields: &[] },
    Component { name: "nav_agent", group: "AI", hashed: true, replicated: false, implemented: false, fields: &[] },
    Component { name: "crowd_member", group: "AI", hashed: true, replicated: false, implemented: false, fields: &[] },
    Component { name: "spawner", group: "AI", hashed: true, replicated: false, implemented: true, fields: &[f!("template", Ty::Text, ""), f!("every", Ty::Num, "1")] },
    // Camera and input
    Component { name: "camera_rig", group: "Camera and input", hashed: false, replicated: false, implemented: true, fields: &[] },
    Component { name: "input_map", group: "Camera and input", hashed: false, replicated: false, implemented: true, fields: &[] },
    Component { name: "control_scheme", group: "Camera and input", hashed: false, replicated: false, implemented: false, fields: &[] },
    // UI and audio
    Component { name: "ui_screen", group: "UI and audio", hashed: false, replicated: false, implemented: true, fields: &[] },
    Component { name: "ui_widget", group: "UI and audio", hashed: false, replicated: false, implemented: true, fields: &[] },
    Component { name: "hud_bind", group: "UI and audio", hashed: false, replicated: false, implemented: true, fields: &[] },
    Component { name: "sound_emitter", group: "UI and audio", hashed: false, replicated: false, implemented: false, fields: &[] },
    Component { name: "music_state", group: "UI and audio", hashed: false, replicated: false, implemented: false, fields: &[] },
    Component { name: "listener", group: "UI and audio", hashed: false, replicated: false, implemented: false, fields: &[] },
    // Online
    Component { name: "replicated", group: "Online", hashed: false, replicated: false, implemented: false, fields: &[] },
    Component { name: "owner", group: "Online", hashed: true, replicated: true, implemented: false, fields: &[] },
    Component { name: "interest", group: "Online", hashed: false, replicated: false, implemented: false, fields: &[] },
    // Meta
    Component { name: "script", group: "Meta", hashed: true, replicated: false, implemented: false, fields: &[f!("file", Ty::Text, "")] },
    Component { name: "timer", group: "Meta", hashed: true, replicated: false, implemented: true, fields: &[f!("seconds", Ty::Num, "1")] },
    Component { name: "save_slot", group: "Meta", hashed: false, replicated: false, implemented: true, fields: &[] },
    Component { name: "shop_item", group: "Meta", hashed: false, replicated: false, implemented: false, fields: &[] },
];

pub fn find(name: &str) -> Option<&'static Component> { COMPONENTS.iter().find(|c| c.name == name) }
pub fn groups() -> Vec<&'static str> { let mut g: Vec<&str> = vec![]; for c in COMPONENTS { if !g.contains(&c.group) { g.push(c.group); } } g }

fn ty_schema(t: Ty) -> Value {
    match t { Ty::Num => json!({ "type": "number" }), Ty::Int => json!({ "type": "integer" }), Ty::Bool => json!({ "type": "boolean" }), Ty::Text => json!({ "type": "string" }),
        Ty::Vec3 => json!({ "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 }), Ty::Color => json!({ "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 }),
        Ty::Tags => json!({ "type": "array", "items": { "type": "string" } }), Ty::Any => json!({}) }
}
/// JSON Schema for the `components` object of a scene entity, generated from the table above.
pub fn components_schema() -> Value {
    let props: serde_json::Map<String, Value> = COMPONENTS.iter().map(|c| {
        let fields: serde_json::Map<String, Value> = c.fields.iter().map(|f| (f.name.to_string(), ty_schema(f.ty))).collect();
        (c.name.to_string(), json!({ "type": "object", "properties": fields, "additionalProperties": c.fields.is_empty(), "x-group": c.group, "x-hashed": c.hashed, "x-replicated": c.replicated, "x-implemented": c.implemented }))
    }).collect();
    json!({ "type": "object", "properties": props, "additionalProperties": false })
}
pub fn type_ok(t: Ty, v: &Value) -> bool {
    match t { Ty::Num => v.is_number(), Ty::Int => v.is_i64() || v.is_u64(), Ty::Bool => v.is_boolean(), Ty::Text => v.is_string(), Ty::Any => true,
        Ty::Vec3 => v.as_array().is_some_and(|a| a.len() == 3 && a.iter().all(|x| x.is_number())), Ty::Color => v.as_array().is_some_and(|a| a.len() == 4 && a.iter().all(|x| x.is_number())),
        Ty::Tags => v.as_array().is_some_and(|a| a.iter().all(|x| x.is_string())) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn the_table_matches_the_spec_groups_and_names_are_unique() {
        assert_eq!(groups(), ["Space", "Look", "Physics", "Gameplay", "AI", "Camera and input", "UI and audio", "Online", "Meta"]);
        let mut n: Vec<_> = COMPONENTS.iter().map(|c| c.name).collect(); let total = n.len(); n.sort(); n.dedup(); assert_eq!(n.len(), total); assert_eq!(total, 6 + 12 + 7 + 12 + 5 + 3 + 6 + 3 + 4, "the spec lists 58 components");
    }
    #[test] fn every_default_parses_and_has_its_declared_type() {
        for c in COMPONENTS { for f in c.fields { let v: Value = serde_json::from_str(f.default).unwrap_or_else(|_| Value::String(f.default.to_string())); assert!(type_ok(f.ty, &v), "{}.{} default {:?}", c.name, f.name, f.default); } }
    }
    #[test] fn the_schema_is_generated_from_the_table() {
        let s = components_schema(); assert_eq!(s["properties"].as_object().unwrap().len(), COMPONENTS.len());
        assert_eq!(s["properties"]["health"]["properties"]["max"]["type"], "number"); assert_eq!(s["properties"]["transform"]["properties"]["position"]["minItems"], 3);
        assert_eq!(s["properties"]["vehicle"]["x-implemented"], false);
    }
}
