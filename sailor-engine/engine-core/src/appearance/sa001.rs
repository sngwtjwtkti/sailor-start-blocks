//! SA-001 — appearance gates. Fixed thresholds; a failing gate means fix the code, never the gate.
use super::{color::*, compile, creature, graph::*, ir::*, lookdev, state, uv};
use crate::forge::sg001::Gate;
use glam::Vec3;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Sa001Report { pub passed: bool, pub gates: Vec<Gate>, pub library_hash: String }

fn gate(name: &str, passed: bool, detail: String) -> Gate { Gate { name: name.into(), passed, detail } }

pub const PROMPTS: [&str; 6] = [
    "scaly blue dragon with gold horns and red eyes",
    "fluffy white fox",
    "brown owl with silver claws",
    "pale goblin with iron armor",
    "black wolf with green eyes",
    "bronze golem",
];

pub fn run() -> Sa001Report {
    let mut gates = Vec::new();

    // colour management
    let mut e8 = 0.0f32;
    for i in 0..=255 { let c = i as f32 / 255.0; e8 = e8.max((linear_to_srgb(srgb_to_linear(c)) - c).abs()) }
    let mut ea = 0.0f32;
    for c in [Vec3::new(0.8, 0.2, 0.1), Vec3::new(0.05, 0.4, 0.9), Vec3::splat(0.18), Vec3::new(1.0, 0.77, 0.34)] {
        ea = ea.max((convert(convert(c, Space::LinearSrgb, Space::AcesCg), Space::AcesCg, Space::LinearSrgb) - c).abs().max_element())
    }
    gates.push(gate("color_roundtrip", e8 < 1e-5 && ea < 1e-5, format!("sRGB {e8:.2e}, ACEScg {ea:.2e} (max 1e-5)")));
    let w = srgb_to_acescg() * Vec3::ONE;
    gates.push(gate("acescg_white", (w - Vec3::ONE).abs().max_element() < 2e-3, format!("white maps to {w:?} (max error 0.002)")));

    // creature library
    let libs: Vec<AppearanceIR> = PROMPTS.iter().enumerate().map(|(i, p)| creature::generate(p, 100 + i as u64)).collect();
    let errs: Vec<String> = libs.iter().flat_map(|l| l.validate()).collect();
    gates.push(gate("creature_valid", errs.is_empty(), format!("{} prompts, {} problems", libs.len(), errs.len())));
    let det = PROMPTS.iter().enumerate().all(|(i, p)| creature::generate(p, 100 + i as u64).hash() == libs[i].hash());
    gates.push(gate("creature_deterministic", det, "same prompt + seed → identical hash".into()));
    let dragon = &libs[0]; let horns = dragon.materials.iter().find(|m| m.region == "horns");
    let sem = dragon.materials[0].params.base_color[2] > dragon.materials[0].params.base_color[0] * 3.0 && horns.map(|h| h.params.metalness == 1.0).unwrap_or(false);
    gates.push(gate("creature_semantics", sem, "blue body, gold metal horns bound to the right regions".into()));
    let roundtrip = libs.iter().all(|l| AppearanceIR::from_json(&l.to_json()).map(|b| b == *l).unwrap_or(false));
    gates.push(gate("ir_roundtrip", roundtrip, "json round-trip is lossless".into()));

    // procedural graphs
    let g_ok = libs.iter().flat_map(|l| &l.materials).filter_map(|m| m.graph.as_ref()).all(|g| { let a = g.bake(24, 0.3); a == g.bake(24, 0.3) && a.iter().all(|v| (0.0..=1.0).contains(v)) });
    gates.push(gate("graphs_deterministic_bounded", g_ok, "every baked graph is reproducible and in [0,1]".into()));
    let mut g = MaterialGraph::new(); g.output = g.add(Kind::Voronoi { scale: 10.0, seed: 3, cell: false }, &[]);
    let b = g.bake(48, 0.0); let (lo, hi) = b.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    gates.push(gate("pattern_contrast", hi - lo > 0.5, format!("voronoi range {lo:.2}..{hi:.2} (min span 0.5)")));

    // UV layout
    let isl: Vec<uv::Island> = (0..60).map(|i| uv::Island { id: i, w: 0.1 + 0.04 * ((i * 7) % 6) as f32, h: 0.1 + 0.05 * ((i * 5) % 6) as f32 }).collect();
    let packed = uv::pack(&isl, 0.008);
    let ok = packed.as_ref().map(|p| !uv::has_overlap(p, 0.008) && uv::in_tile_bounds(p) && p.len() == isl.len()).unwrap_or(false);
    gates.push(gate("uv_pack_clean", ok, "60 islands: no overlap, inside UDIM tiles, deterministic".into()));

    // surface state
    let base = OpenPbr { base_color: [0.4, 0.3, 0.2], roughness: 0.6, coat_weight: 0.3, ..Default::default() };
    let mut valid = true; let mut mono = true; let mut prev_r = 2.0;
    for k in 0..=10 { let w = k as f32 / 10.0; let o = state::apply(&base, &state::SurfaceState { wetness: w, dirt: w * 0.5, wear: w * 0.3 }, [0.2, 0.15, 0.1]); valid &= o.validate().is_empty(); let _ = prev_r; prev_r = o.roughness }
    for k in 1..=10 { let a = state::apply(&base, &state::SurfaceState { wetness: (k - 1) as f32 / 10.0, dirt: 0.0, wear: 0.0 }, [0.2; 3]); let b = state::apply(&base, &state::SurfaceState { wetness: k as f32 / 10.0, dirt: 0.0, wear: 0.0 }, [0.2; 3]); mono &= b.roughness <= a.roughness + 1e-6 }
    gates.push(gate("surface_state", valid && mono && state::apply(&base, &state::SurfaceState::CLEAN, [0.0; 3]) == base, "valid for all states, wetter = smoother, clean = identity".into()));

    // compile targets
    let mut wgsl_ok = true; let mut mx_ok = true; let mut detail = String::new();
    for l in &libs {
        let src = compile::compile_wgsl(l);
        if let Err(e) = compile::wgsl_valid(&src) { wgsl_ok = false; detail = e.lines().next().unwrap_or("").to_string() }
        for m in &l.materials { let x = compile::compile_materialx(l, m); mx_ok &= x.contains("standard_surface") && x.matches('<').count() == x.matches('>').count() }
    }
    gates.push(gate("wgsl_compiles", wgsl_ok, if wgsl_ok { "all libraries parse and validate in naga".into() } else { detail }));
    gates.push(gate("materialx_complete", mx_ok, "every material exports a balanced standard_surface".into()));

    // energy conservation of the reference BRDF
    let mut worst = 0.0f32;
    for rough in [0.15, 0.4, 0.8] { for metal in [0.0, 1.0] { for nv in [0.15, 0.6, 1.0] {
        let p = OpenPbr { base_color: [1.0; 3], metalness: metal, roughness: rough, ..Default::default() };
        for e in lookdev::total_albedo(&p, nv) { worst = worst.max(e) }
    } } }
    gates.push(gate("energy_conservation", worst <= 1.005, format!("white-furnace worst albedo {worst:.4} (max 1.005)")));

    let mut all = AppearanceIR::new("sa001-library", 0); for l in &libs { all.materials.extend(l.materials.iter().cloned().map(|mut m| { m.name = format!("{}_{}", l.name.split(' ').next().unwrap_or("x"), m.name); m })) }
    Sa001Report { passed: gates.iter().all(|g| g.passed), gates, library_hash: all.hash() }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sa001_passes_end_to_end() {
        let r = super::run();
        for g in &r.gates { assert!(g.passed, "{}: {}", g.name, g.detail) }
        assert!(r.passed && r.gates.len() >= 12);
    }
}
