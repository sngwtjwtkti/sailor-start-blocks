//! Scene graph with parent-child transforms, a plain-text diffable world format (RON), and a spatial grid for region queries.
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    Empty,
    Mesh { asset: String },
    Light { color: [f32; 3], intensity: f32, range: f32 },
    Spawn { tag: String },
    Trigger { half: [f32; 3], event: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NodeDef {
    pub name: String,
    pub parent: Option<String>,
    pub pos: [f32; 3],
    pub yaw_deg: f32,
    pub scale: [f32; 3],
    pub kind: Kind,
}
impl NodeDef {
    pub fn new(name: &str, parent: Option<&str>, pos: [f32; 3], kind: Kind) -> Self {
        Self { name: name.into(), parent: parent.map(Into::into), pos, yaw_deg: 0.0, scale: [1.0; 3], kind }
    }
    fn local(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(Vec3::from(self.scale), Quat::from_rotation_y(self.yaw_deg.to_radians()), Vec3::from(self.pos))
    }
}

/// The on-disk world: one node per line group, stable order, so version control shows exactly what changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldDef { pub name: String, pub nodes: Vec<NodeDef> }
impl WorldDef {
    pub fn to_text(&self) -> String {
        let cfg = ron::ser::PrettyConfig::new().depth_limit(4).indentor("  ".into());
        ron::ser::to_string_pretty(self, cfg).unwrap_or_default()
    }
    pub fn from_text(s: &str) -> Result<Self, String> { ron::from_str(s).map_err(|e| e.to_string()) }
}

#[derive(Clone, Debug)]
pub struct SceneGraph { defs: Vec<NodeDef>, order: Vec<usize>, index: BTreeMap<String, usize>, world: Vec<Mat4> }
impl SceneGraph {
    pub fn build(def: &WorldDef) -> Result<Self, String> {
        let mut index = BTreeMap::new();
        for (i, n) in def.nodes.iter().enumerate() { if index.insert(n.name.clone(), i).is_some() { return Err(format!("duplicate node '{}'", n.name)); } }
        for n in &def.nodes { if let Some(p) = &n.parent { if !index.contains_key(p) { return Err(format!("node '{}' has missing parent '{p}'", n.name)); } } }
        let mut order = vec![]; let mut done = BTreeSet::new();
        while order.len() < def.nodes.len() {
            let before = order.len();
            for (i, n) in def.nodes.iter().enumerate() {
                if done.contains(&i) { continue; }
                if n.parent.as_ref().map_or(true, |p| done.contains(&index[p])) { order.push(i); done.insert(i); }
            }
            if order.len() == before { return Err("cycle in parent links".into()); }
        }
        let mut g = Self { defs: def.nodes.clone(), order, index, world: vec![Mat4::IDENTITY; def.nodes.len()] };
        g.update(); Ok(g)
    }
    /// Recompute every world matrix, parents before children.
    pub fn update(&mut self) {
        for &i in &self.order {
            let local = self.defs[i].local();
            self.world[i] = match &self.defs[i].parent { Some(p) => self.world[self.index[p]] * local, None => local };
        }
    }
    pub fn set_pos(&mut self, name: &str, pos: [f32; 3]) -> bool {
        let Some(&i) = self.index.get(name) else { return false }; self.defs[i].pos = pos; self.update(); true
    }
    pub fn world_pos(&self, name: &str) -> Option<Vec3> { self.index.get(name).map(|&i| self.world[i].w_axis.truncate()) }
    pub fn world_matrix(&self, name: &str) -> Option<Mat4> { self.index.get(name).map(|&i| self.world[i]) }
    pub fn names(&self) -> impl Iterator<Item = &str> { self.defs.iter().map(|d| d.name.as_str()) }
    pub fn kind(&self, name: &str) -> Option<&Kind> { self.index.get(name).map(|&i| &self.defs[i].kind) }
    pub fn to_def(&self, name: &str) -> WorldDef { WorldDef { name: name.into(), nodes: self.defs.clone() } }
    pub fn spatial(&self, cell: f32) -> SpatialGrid {
        let mut g = SpatialGrid::new(cell);
        for (i, d) in self.defs.iter().enumerate() { g.insert(&d.name, self.world[i].w_axis.truncate()); }
        g
    }
}

/// Uniform grid on XZ. Queries return names sorted, so results never depend on hash order.
#[derive(Clone, Debug)]
pub struct SpatialGrid { cell: f32, cells: BTreeMap<(i32, i32), Vec<(String, Vec3)>> }
impl SpatialGrid {
    pub fn new(cell: f32) -> Self { Self { cell, cells: BTreeMap::new() } }
    fn key(&self, p: Vec3) -> (i32, i32) { ((p.x / self.cell).floor() as i32, (p.z / self.cell).floor() as i32) }
    pub fn insert(&mut self, name: &str, p: Vec3) { let k = self.key(p); self.cells.entry(k).or_default().push((name.into(), p)); }
    pub fn query_radius(&self, c: Vec3, r: f32) -> Vec<String> {
        let (x0, z0) = self.key(c - Vec3::new(r, 0.0, r)); let (x1, z1) = self.key(c + Vec3::new(r, 0.0, r));
        let mut out = vec![];
        for z in z0..=z1 { for x in x0..=x1 { if let Some(v) = self.cells.get(&(x, z)) {
            out.extend(v.iter().filter(|(_, p)| (p.x - c.x).hypot(p.z - c.z) <= r).map(|(n, _)| n.clone()));
        } } }
        out.sort(); out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> WorldDef {
        let mut car = NodeDef::new("car", None, [10.0, 0.0, 0.0], Kind::Mesh { asset: "car.glb".into() }); car.yaw_deg = 90.0;
        WorldDef { name: "city".into(), nodes: vec![
            car,
            NodeDef::new("headlight", Some("car"), [1.0, 0.0, 0.0], Kind::Light { color: [1.0, 0.9, 0.7], intensity: 5.0, range: 20.0 }),
            NodeDef::new("start", None, [0.0, 0.0, 0.0], Kind::Spawn { tag: "player".into() }),
            NodeDef::new("door", None, [50.0, 0.0, 50.0], Kind::Trigger { half: [1.0, 2.0, 1.0], event: "enter_shop".into() }),
        ] }
    }
    #[test]
    fn text_format_round_trips_and_is_stable() {
        let w = sample(); let t = w.to_text();
        assert_eq!(WorldDef::from_text(&t).unwrap(), w);
        assert_eq!(t, w.to_text());
        assert!(t.contains("enter_shop") && t.contains("car.glb"), "human readable");
    }
    #[test]
    fn one_change_touches_one_node_in_a_diff() {
        let a = sample(); let mut b = sample(); b.nodes[3].pos = [60.0, 0.0, 50.0];
        let (ta, tb) = (a.to_text(), b.to_text());
        let changed = ta.lines().zip(tb.lines()).filter(|(x, y)| x != y).count();
        assert_eq!(ta.lines().count(), tb.lines().count()); assert!(changed <= 2, "{changed} lines changed");
    }
    #[test]
    fn child_inherits_parent_transform_and_follows_it() {
        let mut g = SceneGraph::build(&sample()).unwrap();
        let p = g.world_pos("headlight").unwrap(); assert!((p - Vec3::new(10.0, 0.0, -1.0)).length() < 1e-4, "{p:?}");
        g.set_pos("car", [20.0, 0.0, 5.0]);
        let p = g.world_pos("headlight").unwrap(); assert!((p - Vec3::new(20.0, 0.0, 4.0)).length() < 1e-4, "{p:?}");
    }
    #[test]
    fn bad_graphs_are_rejected_with_clear_errors() {
        let mut w = sample(); w.nodes.push(NodeDef::new("car", None, [0.0; 3], Kind::Empty));
        assert!(SceneGraph::build(&w).unwrap_err().contains("duplicate"));
        let mut w = sample(); w.nodes[1].parent = Some("ghost".into());
        assert!(SceneGraph::build(&w).unwrap_err().contains("missing parent"));
        let w = WorldDef { name: "x".into(), nodes: vec![NodeDef::new("a", Some("b"), [0.0; 3], Kind::Empty), NodeDef::new("b", Some("a"), [0.0; 3], Kind::Empty)] };
        assert!(SceneGraph::build(&w).unwrap_err().contains("cycle"));
    }
    #[test]
    fn children_may_be_listed_before_parents() {
        let mut w = sample(); w.nodes.reverse();
        assert!(SceneGraph::build(&w).unwrap().world_pos("headlight").is_some());
    }
    #[test]
    fn spatial_query_returns_only_nearby_sorted() {
        let g = SceneGraph::build(&sample()).unwrap().spatial(8.0);
        assert_eq!(g.query_radius(Vec3::new(10.0, 0.0, 0.0), 3.0), ["car", "headlight"]);
        assert_eq!(g.query_radius(Vec3::new(50.0, 0.0, 50.0), 2.0), ["door"]);
        assert!(g.query_radius(Vec3::new(-100.0, 0.0, 0.0), 5.0).is_empty());
    }
}
