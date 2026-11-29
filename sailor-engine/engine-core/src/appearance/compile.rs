//! Compile targets for the appearance IR: a WGSL surface library (validated with naga) and
//! MaterialX `standard_surface` text. Colours are converted into the IR's working space first.
use super::color::{convert, Space};
use super::ir::*;
use glam::Vec3;

pub fn ident(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    format!("m_{s}")
}
fn f(x: f32) -> String { format!("{x:.6}") }
fn v3(c: [f32; 3]) -> String { format!("vec3<f32>({}, {}, {})", f(c[0]), f(c[1]), f(c[2])) }
fn work(ir: &AppearanceIR, c: [f32; 3]) -> [f32; 3] {
    if ir.working_space == "acescg" { let o = convert(Vec3::from(c), Space::LinearSrgb, Space::AcesCg); [o.x, o.y, o.z] } else { c }
}

pub fn compile_wgsl(ir: &AppearanceIR) -> String {
    let mut s = String::from("struct Surface {\n    base: vec3<f32>,\n    metalness: f32,\n    roughness: f32,\n    ior: f32,\n    coat: f32,\n    coat_roughness: f32,\n    subsurface: f32,\n    subsurface_radius: vec3<f32>,\n    emission: vec3<f32>,\n    opacity: f32,\n}\n\n");
    for m in &ir.materials {
        let p = &m.params;
        s += &format!("fn surface_{}() -> Surface {{\n    return Surface({}, {}, {}, {}, {}, {}, {}, {}, {}, {});\n}}\n\n",
            ident(&m.name), v3(work(ir, p.base_color)), f(p.metalness), f(p.roughness), f(p.specular_ior), f(p.coat_weight), f(p.coat_roughness), f(p.subsurface_weight), v3(p.subsurface_radius), v3(work(ir, p.emission)), f(p.opacity));
    }
    s += "fn surface_by_id(id: u32) -> Surface {\n";
    for (i, m) in ir.materials.iter().enumerate() { s += &format!("    if id == {i}u {{ return surface_{}(); }}\n", ident(&m.name)) }
    s += &match ir.materials.first() { Some(m) => format!("    return surface_{}();\n}}\n", ident(&m.name)), None => "    return Surface(vec3<f32>(0.5, 0.5, 0.5), 0.0, 0.5, 1.5, 0.0, 0.1, 0.0, vec3<f32>(1.0, 0.4, 0.25), vec3<f32>(0.0, 0.0, 0.0), 1.0);\n}\n".into() };
    s
}

pub fn wgsl_valid(src: &str) -> Result<(), String> {
    let module = naga::front::wgsl::parse_str(src).map_err(|e| e.emit_to_string(src))?;
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).map(|_| ()).map_err(|e| format!("{e:?}"))
}

pub fn compile_materialx(ir: &AppearanceIR, m: &MaterialAsset) -> String {
    let p = &m.params; let id = ident(&m.name);
    let c3 = |c: [f32; 3]| format!("{}, {}, {}", f(c[0]), f(c[1]), f(c[2]));
    let mut s = format!("<?xml version=\"1.0\"?>\n<materialx version=\"1.38\" colorspace=\"{}\">\n", if ir.working_space == "acescg" { "acescg" } else { "lin_rec709" });
    s += &format!("  <standard_surface name=\"SR_{id}\" type=\"surfaceshader\">\n");
    let mut input = |n: &str, t: &str, v: String| s += &format!("    <input name=\"{n}\" type=\"{t}\" value=\"{v}\" />\n");
    input("base", "float", "1.0".into());
    input("base_color", "color3", c3(work(ir, p.base_color)));
    input("metalness", "float", f(p.metalness));
    input("specular_roughness", "float", f(p.roughness));
    input("specular_IOR", "float", f(p.specular_ior));
    input("coat", "float", f(p.coat_weight));
    input("coat_roughness", "float", f(p.coat_roughness));
    input("subsurface", "float", f(p.subsurface_weight));
    input("subsurface_radius", "color3", c3(p.subsurface_radius));
    input("emission", "float", if p.emission.iter().any(|v| *v > 0.0) { "1.0".into() } else { "0.0".into() });
    input("emission_color", "color3", c3(work(ir, p.emission)));
    input("opacity", "color3", c3([p.opacity; 3]));
    s += "  </standard_surface>\n";
    s += &format!("  <surfacematerial name=\"{id}\" type=\"material\">\n    <input name=\"surfaceshader\" type=\"surfaceshader\" nodename=\"SR_{id}\" />\n  </surfacematerial>\n</materialx>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::creature::generate;

    #[test]
    fn wgsl_library_compiles_in_naga_and_is_deterministic() {
        let ir = generate("scaly blue dragon with gold horns and red eyes", 4);
        let a = compile_wgsl(&ir); assert_eq!(a, compile_wgsl(&ir));
        wgsl_valid(&a).unwrap_or_else(|e| panic!("{e}\n{a}"));
        assert!(a.contains("fn surface_m_body()") && a.contains("fn surface_by_id"));
        wgsl_valid(&compile_wgsl(&AppearanceIR::new("empty", 0))).unwrap();
    }

    #[test]
    fn working_space_conversion_reaches_the_shader() {
        let mut ir = generate("white fox", 1); ir.materials.truncate(1); ir.materials[0].params.base_color = [0.8, 0.1, 0.1];
        let aces = compile_wgsl(&ir); ir.working_space = "linear_srgb".into(); let lin = compile_wgsl(&ir);
        assert_ne!(aces, lin); assert!(lin.contains("0.800000, 0.100000, 0.100000"));
    }

    #[test]
    fn materialx_is_complete_and_balanced() {
        let ir = generate("green wolf", 2);
        let x = compile_materialx(&ir, &ir.materials[0]);
        for k in ["base_color", "metalness", "specular_roughness", "specular_IOR", "coat", "subsurface", "emission_color", "opacity", "surfacematerial"] { assert!(x.contains(k), "{k}") }
        assert_eq!(x.matches('<').count(), x.matches('>').count());
        assert_eq!(x.matches("<standard_surface").count(), x.matches("</standard_surface>").count());
    }

    #[test]
    fn identifiers_are_wgsl_safe() { assert_eq!(ident("Gold Horns-2"), "m_gold_horns_2"); }
}
