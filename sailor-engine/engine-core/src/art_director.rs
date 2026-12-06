//! Art director: scores a composed scene the way a lead environment artist reviews a blockout, from measurable layout properties.
//! Honest limit: this judges composition (depth layering, open vista, landmark, treeline, natural spacing, variety, budget), not
//! rendered pixels. Light, colour and material quality need render captures (shot.sh) on a machine with a GPU driver.
use crate::{environment::Biome, scenedir::{self, Band, Layout, DeviceClass, SECTORS}, terrain::{self, Plant, WATER_LEVEL}};

#[derive(Clone, Debug)]
pub struct Metric { pub name: &'static str, pub pass: bool, pub weight: u32, pub value: f32, pub note: String }
#[derive(Clone, Debug)]
pub struct Report { pub score: u32, pub metrics: Vec<Metric> }
impl Report {
    pub fn get(&self, name: &str) -> Option<&Metric> { self.metrics.iter().find(|m| m.name == name) }
    /// Hard requirements: nothing on the play floor or in the water, and the view stays open.
    pub fn hard_pass(&self) -> bool { ["clearance", "open vista"].iter().all(|n| self.get(n).is_none_or(|m| m.pass)) }
    pub fn summary(&self) -> String { self.metrics.iter().filter(|m| !m.pass).map(|m| format!("{}: {}", m.name, m.note)).collect::<Vec<_>>().join("; ") }
}

/// Clark–Evans nearest-neighbour ratio: ~1 random, <1 clustered, >1.4 grid-like.
pub fn spacing_ratio(plants: &[Plant], area: f32) -> f32 {
    if plants.len() < 20 { return 1.0; }
    let step = (plants.len() / 300).max(1); let mut sum = 0.0; let mut n = 0.0;
    for (i, p) in plants.iter().enumerate().step_by(step) {
        let d = plants.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, q)| (p.pos.x - q.pos.x).hypot(p.pos.z - q.pos.z)).fold(f32::MAX, f32::min); sum += d; n += 1.0;
    }
    (sum / n) / (0.5 / (plants.len() as f32 / area).sqrt())
}

pub fn review(plants: &[Plant], lay: &Layout, biome: Biome) -> Report {
    let mut m: Vec<Metric> = vec![]; let n = plants.len().max(1) as f32;
    let mut add = |name, weight, pass, value: f32, note: String| m.push(Metric { name, pass, weight, value, note });

    let bad = plants.iter().filter(|p| lay.in_arena(p.pos.x, p.pos.z) || p.pos.y < WATER_LEVEL + 0.2 || !p.pos.is_finite()).count();
    add("clearance", 25, bad == 0, bad as f32, format!("{bad} plant(s) on the play floor, in the water or invalid"));

    let blocking = plants.iter().filter(|p| p.kind == 0 && lay.in_vista(p.pos.x, p.pos.z) && lay.band(p.pos.x, p.pos.z) != Band::Far && !scenedir::is_landmark(p, lay)).count();
    add("open vista", 15, blocking == 0, blocking as f32, format!("{blocking} tree(s) block the view to the focal point"));

    let share = |b| plants.iter().filter(|p| lay.band(p.pos.x, p.pos.z) == b).count() as f32 / n;
    let (sn, sm, sf) = (share(Band::Near), share(Band::Mid), share(Band::Far));
    add("depth layering", 15, sn >= 0.04 && sm >= 0.2 && sf >= 0.25, sf, format!("near {:.0}%, mid {:.0}%, far {:.0}% (want >=4/20/25)", sn * 100.0, sm * 100.0, sf * 100.0));

    let open: Vec<usize> = (0..SECTORS).filter(|s| !lay.vista_sector(*s)).collect();
    let filled = open.iter().filter(|s| plants.iter().any(|p| lay.band(p.pos.x, p.pos.z) == Band::Far && Layout::sector(p.pos.x, p.pos.z) == **s)).count() as f32 / open.len().max(1) as f32;
    add("treeline", 15, filled >= 0.85, filled, format!("{:.0}% of the horizon has a silhouette (want 85%)", filled * 100.0));

    let mean = plants.iter().map(|p| p.scale).sum::<f32>() / n; let cv = (plants.iter().map(|p| (p.scale - mean).powi(2)).sum::<f32>() / n).sqrt() / mean.max(1e-3);
    let kinds = (0..5u8).filter(|k| plants.iter().any(|p| p.kind == *k)).count();
    add("variety", 10, (0.1..=0.6).contains(&cv) && kinds >= biome.profile().min_kinds, cv, format!("size spread {cv:.2} (want 0.1-0.6), {kinds} kinds (want {})", biome.profile().min_kinds));

    let side = lay.reach * 2.0; let area = side * side - (2.0 * (lay.half[0] + scenedir::KEEPOUT_MARGIN)) * (2.0 * (lay.half[1] + scenedir::KEEPOUT_MARGIN));
    let r = spacing_ratio(plants, area.max(100.0));
    add("natural spacing", 10, (0.4..=1.25).contains(&r), r, format!("spacing ratio {r:.2} (want 0.4-1.25; above ~1.4 looks like a grid)"));

    let hero = plants.iter().any(|p| scenedir::is_landmark(p, lay));
    add("landmark", 5, hero, hero as u8 as f32, "no landmark at the focal point".into());

    let cost = scenedir::total_cost(plants);
    add("budget", 5, plants.len() >= 60 && cost <= DeviceClass::Laptop.max_items() * 2, cost as f32, format!("{} plants cost {cost} draw items", plants.len()));

    let score = m.iter().filter(|x| x.pass).map(|x| x.weight).sum();
    Report { score, metrics: m }
}

/// Review the landscape the director would build for this game (None when the game sets no `environment`).
pub fn review_project(p: &crate::game::Project) -> Option<Report> { let e = p.environment.as_ref()?; Some(scenedir::compose_best(e, p.world.half).2) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::environment::EnvSpec;
    use glam::Vec3;

    #[test]
    fn a_directed_forest_passes_every_metric() {
        for b in [Biome::Forest, Biome::Meadow, Biome::Rocky, Biome::Grove] {
            let e = EnvSpec { biome: b, ..Default::default() }; let (ps, lay, rep) = scenedir::compose_best(&e, [20.0, 20.0]);
            assert!(rep.hard_pass() && rep.score >= 85, "{b:?} scored {} with {} plants: {}", rep.score, ps.len(), rep.summary());
            assert!(scenedir::compose(&e, [20.0, 20.0], 0).1.focal == lay.focal);
        }
    }
    #[test]
    fn a_naive_grid_of_one_tree_fails_the_review() {
        let lay = Layout::new([20.0, 20.0], None); let mut ps = vec![];
        for i in -14..=14 { for j in -14..=14 { let (x, z) = (i as f32 * 5.5, j as f32 * 5.5); ps.push(Plant { pos: Vec3::new(x, terrain::height(x, z), z), scale: 1.0, kind: 0, tint: 0.5 }); } }
        let rep = review(&ps, &lay, Biome::Forest);
        for n in ["clearance", "open vista", "variety", "natural spacing", "landmark"] { assert!(!rep.get(n).unwrap().pass, "{n} should fail: {}", rep.summary()); }
        assert!(!rep.hard_pass() && rep.score < 50, "{}", rep.score);
    }
    #[test]
    fn the_reviewer_names_what_is_wrong() {
        let lay = Layout::new([20.0, 20.0], None); let rep = review(&[], &lay, Biome::Forest);
        assert!(!rep.get("budget").unwrap().pass && rep.summary().contains("treeline"));
    }
    #[test]
    fn projects_without_an_environment_are_not_reviewed_and_with_one_are() {
        let src = include_str!("../games/coin_dash.json");
        let (plain, _) = crate::game::Project::from_json(src).unwrap(); assert!(review_project(&plain).is_none() && plain.environment.is_none());
        let mut v: serde_json::Value = serde_json::from_str(src).unwrap(); v["environment"] = serde_json::json!({ "biome": "forest", "mood": "golden_hour", "seed": 3 });
        let (p, _) = crate::game::Project::from_json(&v.to_string()).unwrap(); let rep = review_project(&p).unwrap(); assert!(rep.score >= 85 && rep.hard_pass(), "{}", rep.summary());
        let (fit, lay) = (scenedir::for_project(&p, DeviceClass::Phone).unwrap(), Layout::new(p.world.half, None)); assert!(scenedir::total_cost(&fit) <= DeviceClass::Phone.max_items() && !fit.is_empty() && lay.depth > 10.0);
        v["environment"]["density"] = serde_json::json!(9.0); assert!(crate::game::Project::from_json(&v.to_string()).is_err(), "validator rejects density 9");
    }
}
