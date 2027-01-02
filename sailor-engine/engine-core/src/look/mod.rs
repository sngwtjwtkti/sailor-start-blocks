//! Look system: a StyleProfile-driven dressing + CPU reference renderer for Sailor characters.
//! `--look-render <out_dir> [--prompt "..."|--pilots] [--style name|all] [--size N] [--ss N] [--yaw R] [--face]`
#![allow(dead_code)]
pub mod dress;
pub mod ingest;
pub mod dump;
pub mod face;
pub mod noise;
pub mod raster;
pub mod render;
pub mod scene;
pub mod shade;
pub mod style;

use crate::forge::assemble::forge_spec;
use crate::forge::routes::Quality;
use crate::forge::spec::{compile, Archetype};
use style::StyleProfile;

pub fn forge_for_style(prompt: &str, style: &StyleProfile, cells: u32) -> Result<crate::forge::assemble::Forged, String> {
    let mut spec = compile(prompt);
    if matches!(spec.archetype, Archetype::StylizedHumanoid | Archetype::RealisticHuman) {
        spec.stylization = (spec.stylization * 0.3 + style.proportion_stylization * 0.7).clamp(0.0, 1.0);
    }
    forge_spec(spec, Quality { cells, cage_cells: 20 }, vec![])
}

pub fn run_cli() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let out = arg("--look-render").ok_or("missing out dir")?; std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let size: usize = arg("--size").and_then(|s| s.parse().ok()).unwrap_or(720); let ss: usize = arg("--ss").and_then(|s| s.parse().ok()).unwrap_or(2);
    let cells: u32 = arg("--cells").and_then(|s| s.parse().ok()).unwrap_or(96);
    let yaws: Vec<f32> = arg("--yaw").map(|s| s.split(',').filter_map(|v| v.parse().ok()).collect()).unwrap_or(vec![0.5]);
    let face = args.iter().any(|a| a == "--face");
    let styles: Vec<StyleProfile> = match arg("--style").as_deref() { None | Some("all") => StyleProfile::presets(), Some(n) => vec![StyleProfile::by_name(n).ok_or(format!("unknown style {n}"))?] };
    if let Some(g) = arg("--glb") {
        let yaw0: f32 = arg("--glb-yaw").and_then(|s| s.parse().ok()).unwrap_or(180.0);
        let name = arg("--name").unwrap_or_else(|| std::path::Path::new(&g).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or("glb".into()));
        let sc = ingest::scene_from_glb(&g, yaw0)?;
        for st in &styles { st.validate()?; for (k, yaw) in yaws.iter().enumerate() {
            let t0 = std::time::Instant::now(); let img = render::render(&sc, st, &render::RenderOpts { size, ss, yaw: *yaw, face, ..Default::default() });
            let path = format!("{out}/{name}_{}{}.png", st.name, if yaws.len() > 1 { format!("_v{k}") } else { String::new() });
            img.save_png(&path)?; println!("{path} ({:.1}s, {} tris)", t0.elapsed().as_secs_f32(), sc.idx.len());
        } }
        return Ok(());
    }
    let prompts: Vec<(String, String)> = if args.iter().any(|a| a == "--pilots") { crate::forge::sg001::PILOTS.iter().map(|(a, p)| (format!("{:?}", a).to_lowercase(), p.to_string())).collect() }
        else { let p = arg("--prompt").ok_or("need --prompt or --pilots")?; vec![(arg("--name").unwrap_or("character".into()), p)] };
    for (name, prompt) in prompts { for st in &styles {
        st.validate()?;
        let t0 = std::time::Instant::now();
        let f = forge_for_style(&prompt, st, cells)?; let t1 = t0.elapsed().as_secs_f32();
        let sc = dress::dress(&f, st); let t2 = t0.elapsed().as_secs_f32(); println!("forge {t1:.1}s dress {:.1}s", t2 - t1);
        if crate::envx::var("SAILOR_LOOK_DEBUG").is_ok() { let mut cnt = std::collections::BTreeMap::new(); for (t, tr) in sc.idx.iter().enumerate() { let e = (0..3).map(|k| (sc.pos[tr[k] as usize] - sc.pos[tr[(k + 1) % 3] as usize]).length()).fold(0.0f32, f32::max); if e > 0.12 * sc.height && sc.tmat[t] != scene::mat::GROUND { *cnt.entry((sc.tmat[t], sc.taux[t])).or_insert(0usize) += 1; if cnt[&(sc.tmat[t], sc.taux[t])] == 1 { println!("long tri mat {} aux {} edge {:.3} at {:?}", sc.tmat[t], sc.taux[t], e, sc.pos[tr[0] as usize]); } } } println!("long tri groups {}", cnt.len()); }
        for (k, yaw) in yaws.iter().enumerate() {
            let img = render::render(&sc, st, &render::RenderOpts { size, ss, yaw: *yaw, face, ..Default::default() });
            let path = format!("{out}/{name}_{}{}{}.png", st.name, if face { "_face" } else { "" }, if yaws.len() > 1 { format!("_v{k}") } else { String::new() });
            img.save_png(&path)?; println!("{path} ({:.1}s, {} tris)", t0.elapsed().as_secs_f32(), sc.idx.len());
        }
    } }
    Ok(())
}
