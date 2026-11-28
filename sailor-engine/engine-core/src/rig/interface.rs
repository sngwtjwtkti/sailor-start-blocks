//! Sprint 004 §15 — the animator interface is generated with the rig: control items with shapes,
//! colours and sides, collections and selection sets, pick-walk relationships, property panels and
//! the three audience modes (simple / animator / technical).
//!
//! Generation reads only channel names and the joint hierarchy, so it works for any compiled rig
//! and can be tested without building a character.
use super::metarig::ControlRig;
use crate::forge::sg001::Gate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Mode { Simple, Animator, Technical }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side { Left, Right, Center }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape { Square, Cube, Circle, Diamond, Sphere, Eye, Slider, Arrow, Gear }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    pub block: String,
    pub channels: Vec<usize>,
    pub shape: Shape,
    pub side: Side,
    pub color: [f32; 3],
    pub min_mode: Mode,
    pub parent: Option<usize>,
    pub joint: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Panel { pub title: String, pub block: String, pub switches: Vec<usize>, pub sliders: Vec<usize> }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigInterface { pub items: Vec<Item>, pub sets: BTreeMap<String, Vec<usize>>, pub panels: Vec<Panel> }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir { Up, Down, Left, Right }

fn side_of(s: &str) -> Side {
    let mut left = false; let mut right = false;
    for tok in s.split(|c: char| c == '.' || c == '_' || c == '-') {
        let l = tok.to_lowercase();
        if l == "l" || l == "left" { left = true }
        if l == "r" || l == "right" { right = true }
        // camelCase suffix such as legL / wingR
        let cs: Vec<char> = tok.chars().collect();
        if cs.len() >= 2 && cs[cs.len() - 2].is_lowercase() {
            if cs[cs.len() - 1] == 'L' { left = true }
            if cs[cs.len() - 1] == 'R' { right = true }
        }
    }
    match (left, right) { (true, false) => Side::Left, (false, true) => Side::Right, _ => Side::Center }
}

/// Splits "block.rest" and classifies `rest` into a (stem, is_fk_joint) pair.
fn stem_of(rest: &str) -> (String, Option<String>) {
    // FK joint channel: "<joint>.rx|ry|rz" or slider "<joint>.t"
    if let Some((j, ax)) = rest.rsplit_once('.') {
        if matches!(ax, "rx" | "ry" | "rz" | "t") { return (format!("fk:{j}"), Some(j.to_string())); }
    }
    for ax in ["_x", "_y", "_z"] {
        if let Some(s) = rest.strip_suffix(ax) { return (s.to_string(), None); }
    }
    match rest {
        "tx" | "ty" | "tz" | "rx" | "ry" | "rz" => ("root".into(), None),
        "x" | "y" | "z" => ("target".into(), None),
        other => (other.to_string(), None),
    }
}

fn classify(stem: &str) -> (Shape, Mode, [f32; 3]) {
    const BLUE: [f32; 3] = [0.20, 0.45, 0.95]; const RED: [f32; 3] = [0.92, 0.25, 0.22];
    const YELLOW: [f32; 3] = [0.95, 0.80, 0.20]; const GREEN: [f32; 3] = [0.25, 0.75, 0.40]; const GREY: [f32; 3] = [0.6, 0.6, 0.6];
    if stem.starts_with("fk:") { return (Shape::Circle, Mode::Animator, GREEN); }
    match stem {
        "root" => (Shape::Square, Mode::Simple, YELLOW),
        "ik" | "tip" => (Shape::Cube, Mode::Simple, RED),
        "target" => (Shape::Eye, Mode::Simple, YELLOW),
        "ikfk" | "fold" => (Shape::Arrow, Mode::Simple, GREY),
        "pole" => (Shape::Diamond, Mode::Animator, BLUE),
        "roll" | "bank" | "twist" | "wave_amp" | "wave_phase" | "wave_freq" => (Shape::Slider, Mode::Animator, GREY),
        "weight" | "amount" | "dyn_weight" => (Shape::Gear, Mode::Technical, GREY),
        s if s.starts_with("loop") => (Shape::Gear, Mode::Technical, GREY),
        _ => (Shape::Slider, Mode::Animator, GREY),
    }
}

/// Core generator on plain data: `channels` are "block.rest" names, `joints` are (name, parent).
pub fn generate_from(channels: &[String], joints: &[(String, Option<usize>)]) -> RigInterface {
    let joint_ix: BTreeMap<&str, usize> = joints.iter().enumerate().map(|(i, (n, _))| (n.as_str(), i)).collect();
    // group channels into items, preserving first-seen order for stable output
    let mut order: Vec<(String, String)> = Vec::new();
    let mut groups: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    for (i, name) in channels.iter().enumerate() {
        let (block, rest) = name.split_once('.').unwrap_or(("rig", name.as_str()));
        let (stem, _) = stem_of(rest);
        // face channels share a block and are all independent sliders
        let key = (block.to_string(), if block.contains("face") { rest.to_string() } else { stem });
        if !groups.contains_key(&key) { order.push(key.clone()); }
        groups.entry(key).or_default().push(i);
    }
    let mut items: Vec<Item> = Vec::new();
    for key in &order {
        let (block, stem) = key;
        let (mut shape, mut mode, color) = classify(stem);
        if block.contains("face") { shape = Shape::Slider; mode = Mode::Animator; }
        let joint = stem.strip_prefix("fk:").and_then(|j| joint_ix.get(j).copied());
        let label = if let Some(j) = stem.strip_prefix("fk:") { format!("{j}_fk") } else { format!("{block}_{stem}") };
        items.push(Item { name: label, block: block.clone(), channels: groups[key].clone(), shape, side: side_of(&format!("{block}.{stem}")), color, min_mode: mode, parent: None, joint });
    }
    // pick-walk parents: FK items follow the joint hierarchy; everything else hangs off the root item.
    let by_joint: BTreeMap<usize, usize> = items.iter().enumerate().filter_map(|(i, it)| it.joint.map(|j| (j, i))).collect();
    let root_item = items.iter().position(|it| it.name.ends_with("_root") || it.name == "root_root");
    for i in 0..items.len() {
        let parent = match items[i].joint {
            Some(j) => {
                let mut cur = joints[j].1; let mut found = None;
                while let Some(p) = cur { if let Some(&it) = by_joint.get(&p) { found = Some(it); break } cur = joints[p].1; }
                found.or(root_item)
            }
            None => root_item,
        };
        items[i].parent = parent.filter(|&p| p != i);
    }
    // selection sets
    let mut sets: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, it) in items.iter().enumerate() {
        sets.entry("All".into()).or_default().push(i);
        sets.entry(match it.side { Side::Left => "Left", Side::Right => "Right", Side::Center => "Center" }.into()).or_default().push(i);
        sets.entry(match it.min_mode { Mode::Simple => "Simple", Mode::Animator => "Animator", Mode::Technical => "Technical" }.into()).or_default().push(i);
        sets.entry(if it.name.ends_with("_fk") { "FK" } else if it.shape == Shape::Cube { "IK" } else { "Other" }.into()).or_default().push(i);
        sets.entry(format!("Block:{}", it.block)).or_default().push(i);
    }
    // modes are cumulative: Animator includes Simple, Technical includes everything
    let simple = sets.get("Simple").cloned().unwrap_or_default();
    sets.entry("Animator".into()).or_default().extend(simple);
    let anim = sets.get("Animator").cloned().unwrap_or_default();
    sets.entry("Technical".into()).or_default().extend(anim);
    for v in sets.values_mut() { v.sort_unstable(); v.dedup(); }
    // panels: any block with an IK/FK switch or sliders gets a property panel
    let mut panels = Vec::new();
    let mut blocks: Vec<&String> = order.iter().map(|k| &k.0).collect(); blocks.dedup();
    let mut seen = std::collections::BTreeSet::new();
    for b in blocks {
        if !seen.insert(b.clone()) { continue }
        let sw: Vec<usize> = items.iter().enumerate().filter(|(_, it)| &it.block == b && it.shape == Shape::Arrow).flat_map(|(_, it)| it.channels.clone()).collect();
        let sl: Vec<usize> = items.iter().enumerate().filter(|(_, it)| &it.block == b && matches!(it.shape, Shape::Slider | Shape::Gear)).flat_map(|(_, it)| it.channels.clone()).collect();
        if !sw.is_empty() || (!sl.is_empty() && !b.contains("face")) { panels.push(Panel { title: b.clone(), block: b.clone(), switches: sw, sliders: sl }); }
    }
    RigInterface { items, sets, panels }
}

pub fn generate(rig: &ControlRig) -> RigInterface {
    let joints: Vec<(String, Option<usize>)> = rig.sk.joints.iter().map(|j| (j.name.clone(), j.parent)).collect();
    generate_from(&rig.channels, &joints)
}

impl RigInterface {
    /// Items visible to an audience mode.
    pub fn visible(&self, mode: Mode) -> Vec<usize> { self.items.iter().enumerate().filter(|(_, it)| it.min_mode <= mode).map(|(i, _)| i).collect() }

    pub fn children(&self, i: usize) -> Vec<usize> { self.items.iter().enumerate().filter(|(_, it)| it.parent == Some(i)).map(|(k, _)| k).collect() }

    /// Pick-walk with the DCC convention: up = parent, down = first child, left/right = siblings.
    pub fn pick_walk(&self, i: usize, dir: Dir, mode: Mode) -> Option<usize> {
        let vis = |k: &usize| self.items[*k].min_mode <= mode;
        match dir {
            Dir::Up => { let mut p = self.items[i].parent; while let Some(q) = p { if vis(&q) { return Some(q) } p = self.items[q].parent } None }
            Dir::Down => self.children(i).into_iter().find(vis),
            Dir::Left | Dir::Right => {
                let sibs: Vec<usize> = self.items.iter().enumerate().filter(|(_, it)| it.parent == self.items[i].parent).map(|(k, _)| k).filter(vis).collect();
                let at = sibs.iter().position(|&k| k == i)?;
                if dir == Dir::Left { at.checked_sub(1).map(|k| sibs[k]) } else { sibs.get(at + 1).copied() }
            }
        }
    }

    /// Mechanical validation of the generated interface (gates are fixed, never relaxed).
    pub fn validate(&self, channel_count: usize) -> Vec<Gate> {
        let g = |n: &str, ok: bool, d: String| Gate { name: n.into(), passed: ok, detail: d };
        let mut cover = vec![0usize; channel_count];
        for it in &self.items { for &c in &it.channels { if c < channel_count { cover[c] += 1 } } }
        let missing = cover.iter().filter(|&&n| n == 0).count();
        let dup = cover.iter().filter(|&&n| n > 1).count();
        let mut acyclic = true;
        for i in 0..self.items.len() {
            let (mut cur, mut steps) = (self.items[i].parent, 0);
            while let Some(p) = cur { steps += 1; if steps > self.items.len() { acyclic = false; break } cur = self.items[p].parent }
        }
        let (s, a, t) = (self.visible(Mode::Simple).len(), self.visible(Mode::Animator).len(), self.visible(Mode::Technical).len());
        let names: std::collections::BTreeSet<&String> = self.items.iter().map(|i| &i.name).collect();
        vec![
            g("every channel has exactly one control", missing == 0 && dup == 0, format!("{missing} unreachable, {dup} duplicated of {channel_count}")),
            g("pick-walk hierarchy is acyclic", acyclic, format!("{} items", self.items.len())),
            g("modes nest and simple mode is usable", s > 0 && s <= a && a <= t && s * 3 <= t.max(1) * 2 + 3, format!("simple {s} ≤ animator {a} ≤ technical {t}")),
            g("control names are unique", names.len() == self.items.len(), format!("{} unique of {}", names.len(), self.items.len())),
            g("selection sets cover every control", self.sets.get("All").map_or(0, |v| v.len()) == self.items.len(), format!("{} sets", self.sets.len())),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Vec<String>, Vec<(String, Option<usize>)>) {
        let mut ch: Vec<String> = Vec::new();
        for c in ["tx", "ty", "tz", "rx", "ry", "rz"] { ch.push(format!("root.{c}")); }
        for c in ["ikfk", "ik_x", "ik_y", "ik_z", "pole_x", "pole_y", "pole_z", "roll", "bank"] { ch.push(format!("legL.{c}")); }
        for j in ["thigh.L", "shin.L"] { for a in ["rx", "ry", "rz"] { ch.push(format!("legL.{j}.{a}")); } }
        for c in ["x", "y", "z", "weight"] { ch.push(format!("look.{c}")); }
        for c in ["jawOpen", "browInnerUp"] { ch.push(format!("face.{c}")); }
        ch.push("twist.amount".into());
        let joints = vec![("root".to_string(), None), ("thigh.L".to_string(), Some(0)), ("shin.L".to_string(), Some(1))];
        (ch, joints)
    }

    #[test]
    fn interface_covers_every_channel_and_validates() {
        let (ch, j) = sample();
        let ui = generate_from(&ch, &j);
        let gates = ui.validate(ch.len());
        assert!(gates.iter().all(|g| g.passed), "{gates:#?}");
    }

    #[test]
    fn modes_nest_and_hide_technical_controls_from_simple() {
        let (ch, j) = sample();
        let ui = generate_from(&ch, &j);
        let simple: Vec<&str> = ui.visible(Mode::Simple).iter().map(|&i| ui.items[i].name.as_str()).collect();
        assert!(simple.iter().any(|n| n.contains("ik")), "IK target is a simple control: {simple:?}");
        assert!(!simple.iter().any(|n| n.contains("amount") || n.contains("weight")), "technical controls hidden: {simple:?}");
        assert!(ui.visible(Mode::Technical).len() == ui.items.len());
    }

    #[test]
    fn sides_and_panels_are_derived() {
        let (ch, j) = sample();
        let ui = generate_from(&ch, &j);
        assert!(ui.items.iter().any(|i| i.side == Side::Left && i.name.contains("legL")));
        assert!(ui.panels.iter().any(|p| p.block == "legL" && !p.switches.is_empty()), "limb gets an IK/FK panel");
        assert!(ui.sets.contains_key("FK") && ui.sets.contains_key("IK") && ui.sets.contains_key("Left"));
    }

    #[test]
    fn pick_walk_follows_the_joint_hierarchy() {
        let (ch, j) = sample();
        let ui = generate_from(&ch, &j);
        let thigh = ui.items.iter().position(|i| i.name == "thigh.L_fk").unwrap();
        let shin = ui.items.iter().position(|i| i.name == "shin.L_fk").unwrap();
        assert_eq!(ui.pick_walk(thigh, Dir::Down, Mode::Animator), Some(shin));
        assert_eq!(ui.pick_walk(shin, Dir::Up, Mode::Animator), Some(thigh));
        // the thigh's parent is the root control
        assert_eq!(ui.items[ui.pick_walk(thigh, Dir::Up, Mode::Animator).unwrap()].name, "root_root");
    }
}
