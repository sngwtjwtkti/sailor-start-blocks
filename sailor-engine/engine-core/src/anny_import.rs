//! Importer for the CC0 MakeHuman/Anny base body ("mpfb2" data, CC0 1.0) with its 53-bone game-engine rig and skin weights.
//! Input: `3dobjs/base.obj`, `rigs/standard/rig.game_engine.json`, `rigs/standard/weights.game_engine.json`.
//! Only the `g body` group is kept (helper/joint geometry dropped). Units are decimetres in the source; output is metres, Y up.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bone { pub name: String, pub parent: Option<usize>, pub head: [f32; 3], pub tail: [f32; 3] }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BodyData {
    pub positions: Vec<[f32; 3]>,
    /// For each (compacted) body vertex, its index in the original MPFB2 base mesh: MakeHuman assets (.mhclo) bind to that numbering.
    pub orig_index: Vec<u32>,
    /// Every vertex of the original base mesh (metres, mesh axes untouched), including helper geometry that MakeHuman hair and skirts bind to.
    pub base_all: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub bones: Vec<Bone>,
    /// Up to 4 influences per vertex: (bone index, weight), weights sum to 1.
    pub skin: Vec<[(u16, f32); 4]>,
}

pub fn build(obj: &str, rig_json: &str, weights_json: &str) -> Result<BodyData, String> {
    let mut all: Vec<[f32; 3]> = vec![];
    let mut faces: Vec<Vec<usize>> = vec![];
    let mut in_body = false;
    for l in obj.lines() {
        let mut t = l.split_whitespace();
        match t.next() {
            Some("v") => { let p: Vec<f32> = t.take(3).filter_map(|x| x.parse().ok()).collect(); if p.len() != 3 { return Err("bad vertex".into()); } all.push([p[0], p[1], p[2]]); }
            Some("g") => in_body = t.next() == Some("body"),
            Some("f") if in_body => {
                let f: Vec<usize> = t.filter_map(|x| x.split('/').next()?.parse::<usize>().ok()).map(|i| i - 1).collect();
                if f.len() < 3 || f.iter().any(|&i| i >= all.len()) { return Err("bad face".into()); }
                faces.push(f);
            }
            _ => {}
        }
    }
    if faces.is_empty() { return Err("no `g body` faces".into()); }
    // compact to the vertices the body uses
    let mut remap: HashMap<usize, u32> = HashMap::new(); let mut order: Vec<usize> = vec![];
    let mut indices = vec![];
    for f in &faces { for k in 1..f.len() - 1 { for &i in &[f[0], f[k], f[k + 1]] {
        let n = remap.len() as u32; let id = *remap.entry(i).or_insert_with(|| { order.push(i); n }); indices.push(id);
    } } }
    let s = 0.1_f32; // decimetres -> metres
    let positions: Vec<[f32; 3]> = order.iter().map(|&i| [all[i][0] * s, all[i][1] * s, all[i][2] * s]).collect();

    let rig: serde_json::Value = serde_json::from_str(rig_json).map_err(|e| e.to_string())?;
    let obj_ = rig.as_object().ok_or("rig not an object")?;
    let mut names: Vec<&String> = obj_.keys().collect(); names.sort();
    // parents must precede children: order by depth
    fn depth(m: &serde_json::Map<String, serde_json::Value>, name: &str) -> usize {
        let (mut n, mut d) = (name.to_string(), 0);
        while let Some(p) = m.get(&n).and_then(|b| b["parent"].as_str()).filter(|p| !p.is_empty()) { n = p.to_string(); d += 1; if d > 200 { break; } }
        d
    }
    names.sort_by_key(|n| (depth(obj_, n), (*n).clone()));
    let index: HashMap<&str, usize> = names.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
    // Rig JSON positions are metres in Blender axes (Z up, -Y forward); the mesh is Y up. mesh = (x, z, -y).
    // (The `vertex_indices` fields index a different vertex numbering and are not used.)
    let point = |b: &serde_json::Value, key: &str| -> [f32; 3] {
        let d = &b[key]["default_position"];
        let g = |k: usize| d[k].as_f64().unwrap_or(0.0) as f32;
        [g(0), g(2), -g(1)]
    };
    let bones: Vec<Bone> = names.iter().map(|n| {
        let b = &obj_[n.as_str()];
        let parent = b["parent"].as_str().filter(|p| !p.is_empty()).and_then(|p| index.get(p).copied());
        Bone { name: (*n).clone(), parent, head: point(b, "head"), tail: point(b, "tail") }
    }).collect();

    let w: serde_json::Value = serde_json::from_str(weights_json).map_err(|e| e.to_string())?;
    let wm = w["weights"].as_object().ok_or("weights missing")?;
    let mut per: Vec<Vec<(u16, f32)>> = vec![vec![]; positions.len()];
    for (bn, list) in wm {
        let Some(&bi) = index.get(bn.as_str()) else { return Err(format!("weights for unknown bone {bn}")) };
        for e in list.as_array().ok_or("weight list")? {
            let (vi, wt) = (e[0].as_u64().ok_or("vi")? as usize, e[1].as_f64().ok_or("w")? as f32);
            if let Some(&nv) = remap.get(&vi) { per[nv as usize].push((bi as u16, wt)); }
        }
    }
    let skin = per.into_iter().map(|mut l| {
        l.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap()); l.truncate(4);
        let t: f32 = l.iter().map(|x| x.1).sum();
        let mut o = [(0u16, 0.0f32); 4];
        for (k, x) in l.iter().enumerate() { o[k] = (x.0, if t > 0.0 { x.1 / t } else { 0.0 }); }
        o
    }).collect();
    Ok(BodyData { base_all: all.iter().map(|p| [p[0] * s, p[1] * s, p[2] * s]).collect(), orig_index: order.iter().map(|&i| i as u32).collect(), positions, indices, bones, skin })
}

pub fn load_dir(dir: &str) -> Result<BodyData, String> {
    let rd = |p: &str| std::fs::read_to_string(format!("{dir}/{p}")).map_err(|e| format!("{p}: {e}"));
    build(&rd("3dobjs/base.obj")?, &rd("rigs/standard/rig.game_engine.json")?, &rd("rigs/standard/weights.game_engine.json")?)
}

/// Body checks: manifold-ish mesh, plausible human height, every vertex weighted, parents precede children, limbs left/right symmetric.
pub fn check(b: &BodyData) -> Vec<(String, bool, String)> {
    let mut r = vec![];
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &b.positions { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } }
    let h = hi[1] - lo[1];
    r.push(("height_human".into(), (1.4..2.1).contains(&h), format!("{h:.3} m")));
    let bad_idx = b.indices.iter().filter(|&&i| i as usize >= b.positions.len()).count();
    r.push(("indices_in_range".into(), bad_idx == 0 && b.indices.len() % 3 == 0, format!("{} tris", b.indices.len() / 3)));
    let unweighted = b.skin.iter().filter(|s| (s.iter().map(|x| x.1).sum::<f32>() - 1.0).abs() > 1e-3).count();
    r.push(("all_vertices_weighted".into(), unweighted == 0, format!("{unweighted} unweighted")));
    let order_ok = b.bones.iter().enumerate().all(|(i, x)| x.parent.map_or(true, |p| p < i));
    r.push(("parents_precede_children".into(), order_ok, format!("{} bones", b.bones.len())));
    let roots = b.bones.iter().filter(|x| x.parent.is_none()).count();
    r.push(("single_root".into(), roots == 1, format!("{roots} roots")));
    let mut worst = 0.0f32; let mut pairs = 0;
    for x in &b.bones { if let Some(base) = x.name.strip_suffix("_l") {
        if let Some(y) = b.bones.iter().find(|y| y.name == format!("{base}_r")) {
            pairs += 1; worst = worst.max((x.head[0] + y.head[0]).abs()).max((x.head[1] - y.head[1]).abs()).max((x.head[2] - y.head[2]).abs());
        } } }
    r.push(("bones_left_right_symmetric".into(), pairs >= 10 && worst < 0.005, format!("{pairs} pairs, worst {worst:.4} m")));
    let (mut mlo, mut mhi) = (lo, hi); for k in 0..3 { mlo[k] -= 0.05; mhi[k] += 0.05; }
    let outside = b.bones.iter().filter(|x| (0..3).any(|k| x.head[k] < mlo[k] || x.head[k] > mhi[k])).map(|x| x.name.clone()).collect::<Vec<_>>();
    r.push(("bones_inside_body_bounds".into(), outside.is_empty(), format!("{outside:?}")));
    let foot = b.bones.iter().find(|x| x.name == "foot_l").map(|x| x.head[1] - lo[1]).unwrap_or(9.0);
    let head_h = b.bones.iter().find(|x| x.name == "head").map(|x| (x.head[1] - lo[1]) / h.max(1e-6)).unwrap_or(0.0);
    r.push(("skeleton_proportions".into(), foot < 0.25 && (0.8..0.95).contains(&head_h), format!("ankle {foot:.2} m above sole, head joint at {:.0}% of height", head_h * 100.0)));
    let mut leaf_inside = true; for x in &b.bones { if x.head.iter().any(|v| !v.is_finite()) { leaf_inside = false; } }
    r.push(("finite_bones".into(), leaf_inside, String::new()));
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    const OBJ: &str = "g helper\nv 9 9 9\ng body\nv 0 0 0\nv 10 0 0\nv 10 17 0\nv 0 17 0\nf 2 3 4 5\n";
    const RIG: &str = r#"{"Root":{"parent":"","head":{"default_position":[0,0,0],"vertex_indices":[]},"tail":{"default_position":[0,1,0],"vertex_indices":[]}},
      "a":{"parent":"Root","head":{"default_position":[0,1,0],"vertex_indices":[]},"tail":{"default_position":[0,2,0],"vertex_indices":[]}}}"#;
    const W: &str = r#"{"weights":{"Root":[[1,0.6],[2,1.0],[3,1.0],[4,0.5]],"a":[[1,0.4],[4,0.5]]}}"#;
    #[test] fn builds_body_only_and_scales() {
        let b = build(OBJ, RIG, W).unwrap();
        assert_eq!(b.positions.len(), 4); assert_eq!(b.indices.len(), 6);
        assert!((b.positions[2][1] - 1.7).abs() < 1e-5);
        assert_eq!(b.bones[0].name, "Root"); assert_eq!(b.bones[1].parent, Some(0));
    }
    #[test] fn weights_normalised_and_sorted() {
        let b = build(OBJ, RIG, W).unwrap();
        let s = b.skin[0]; assert!(s[0].1 >= s[1].1); assert!((s.iter().map(|x| x.1).sum::<f32>() - 1.0).abs() < 1e-5);
    }
    #[test] fn rejects_unknown_bone_weights() { assert!(build(OBJ, RIG, r#"{"weights":{"zzz":[[1,1.0]]}}"#).is_err()); }
    /// Runs only when SAILOR_ANNY_DIR points at src/anny/data/mpfb2: the real body must pass every check.
    #[test] fn real_body_passes_checks_when_present() {
        let Ok(dir) = std::env::var("SAILOR_ANNY_DIR") else { return };
        let b = load_dir(&dir).unwrap();
        let bad: Vec<_> = check(&b).into_iter().filter(|c| !c.1).map(|c| format!("{}: {}", c.0, c.2)).collect();
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
