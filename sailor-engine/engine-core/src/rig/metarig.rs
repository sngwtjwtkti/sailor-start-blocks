//! Metarig compiler: inspects the Phase 4 skeleton and body plan and instantiates modular control
//! components (root, IK/FK limbs with pole and foot roll, spline spines and waving tails, wing
//! fold, FK chains and sliders, twist drivers, jaw driven by the face, head/eye look-at, the 52
//! facial channels and closed loops). Every component writes a `SailorRigProgram` block plus a
//! solver whose DAG fixes the evaluation order; `ControlRig` keeps the resolved indices.
use super::solve::Spline;
use crate::articulate::skeleton::{Role, Skeleton};
use crate::canon::graph::{ControlNode, Domain, JointKind, NodeRef};
use crate::canon::rig_program::{Block, BlockKind, Channel, ChannelRange, SailorRigProgram, Solver, SolverKind};
use crate::forge::assemble::Forged;
use crate::forge::plan::ChainKind;
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone)]
pub enum OpKind {
    Root { j: usize, ch: usize, loops: Vec<usize> },
    Fk { joints: Vec<(usize, usize, Option<Vec3>)> },
    Limb { chain: Vec<usize>, fk: Vec<usize>, ikfk: usize, tgt: usize, pole: usize, roll: Option<usize>, rest_pole: Vec3, bend: (f32, f32) },
    Spline { chain: Vec<usize>, fk: Vec<usize>, tip: usize, twist: usize, wave: Option<usize>, fracs: Vec<f32>, deltas: Vec<Vec3>, t0: Vec3, t1: Vec3, reach: f32 },
    Wing { chain: Vec<usize>, fk: Vec<usize>, fold: usize },
    Twist { helpers: Vec<(usize, Option<usize>, Vec3, usize)>, amount: usize },
    Jaw { j: usize, fk: usize, open: Option<usize>, axis: Vec3, min: f32 },
    Look { joints: Vec<(usize, f32)>, tgt: usize, weight: usize, rest_target: Vec3 },
    Face { base: usize, n: usize },
    Loop { a: usize, chain: Vec<usize>, weight: usize },
    Spring { chain: Vec<usize>, stiffness: f32, damping: f32, weight: usize },
}

#[derive(Debug, Clone)]
pub struct Op { pub solver: String, pub block: String, pub kind: OpKind }

#[derive(Debug, Clone)]
pub struct ControlRig {
    pub program: SailorRigProgram,
    pub sk: Skeleton,
    pub ops: Vec<Op>,
    pub order: Vec<usize>,
    pub channels: Vec<String>,
    pub defaults: Vec<f32>,
    pub ranges: Vec<ChannelRange>,
    pub face_channels: Vec<String>,
    pub unsupported_loops: usize,
    index: BTreeMap<String, usize>,
}

impl ControlRig {
    pub fn ch(&self, name: &str) -> Option<usize> { self.index.get(name).copied() }
    pub fn joint(&self, name: &str) -> Option<usize> { self.sk.index(name) }
}

struct Builder { blocks: Vec<Block>, solvers: Vec<Solver>, ops: Vec<Op>, channels: Vec<String>, defaults: Vec<f32>, ranges: Vec<ChannelRange>, writer: BTreeMap<usize, String> }
impl Builder {
    fn add(&mut self, block: &mut Block, name: &str, range: ChannelRange, default: f32) -> usize {
        block.channels.push(Channel { name: name.into(), range, default });
        self.channels.push(format!("{}.{name}", block.name)); self.defaults.push(default); self.ranges.push(range); self.channels.len() - 1
    }
    fn fk(&mut self, block: &mut Block, sk: &Skeleton, j: usize) -> usize {
        let n = &sk.joints[j].name; let base = self.add(block, &format!("{n}.rx"), ChannelRange::Angle, 0.0);
        self.add(block, &format!("{n}.ry"), ChannelRange::Angle, 0.0); self.add(block, &format!("{n}.rz"), ChannelRange::Angle, 0.0); base
    }
    fn push(&mut self, sk: &Skeleton, block: Block, kind: SolverKind, outputs: &[usize], extra_deps: &[usize], params: &[(&str, f32)], op: OpKind) {
        let sname = format!("{}_solve", block.name);
        let mut inputs: Vec<String> = block.channels.iter().map(|c| format!("{}.{}", block.name, c.name)).collect();
        let mut deps = BTreeSet::new();
        for &o in outputs { if let Some(p) = sk.joints[o].parent { if !outputs.contains(&p) { if let Some(w) = self.writer.get(&p) { deps.insert(w.clone()); } } } }
        for d in extra_deps { if let Some(w) = self.writer.get(d) { deps.insert(w.clone()); } }
        deps.remove(&sname);
        inputs.extend(deps.into_iter().map(|d| format!("solver:{d}")));
        for &o in outputs { self.writer.insert(o, sname.clone()); }
        self.solvers.push(Solver { name: sname.clone(), kind, block: block.name.clone(), inputs, outputs: outputs.iter().map(|&o| sk.joints[o].name.clone()).collect(), params: params.iter().map(|(k, v)| (k.to_string(), *v)).collect() });
        self.ops.push(Op { solver: sname, block: block.name.clone(), kind: op });
        if !self.blocks.iter().any(|b| b.name == block.name) { self.blocks.push(block); }
    }
}

fn consecutive(sk: &Skeleton, js: &[usize]) -> bool { js.windows(2).all(|w| sk.joints[w[1]].parent == Some(w[0])) }
fn blk(name: &str, kind: BlockKind) -> Block { Block { name: name.into(), kind, channels: vec![] } }

pub fn compile(f: &Forged, sk: &Skeleton) -> Result<ControlRig, String> {
    if sk.joints.is_empty() { return Err("skeleton has no joints".into()); }
    let plan = &f.plan; let nseg = plan.segments.len();
    let mut b = Builder { blocks: vec![], solvers: vec![], ops: vec![], channels: vec![], defaults: vec![], ranges: vec![], writer: BTreeMap::new() };
    let mut owned: BTreeSet<usize> = BTreeSet::new();
    let name = |i: usize| sk.joints[i].name.clone();

    // Root: translation + rotation of the whole body; closed-loop weights live here too.
    let root = (0..sk.joints.len()).find(|&i| sk.joints[i].parent.is_none()).unwrap();
    let mut rb = blk("root", BlockKind::Root { joint: name(root) });
    let ch = b.add(&mut rb, "tx", ChannelRange::Free, 0.0); for c in ["ty", "tz", "rx", "ry", "rz"] { b.add(&mut rb, c, if c.starts_with('t') { ChannelRange::Free } else { ChannelRange::Angle }, 0.0); }
    let mut loop_w = vec![];
    for (i, _) in sk.loops.iter().enumerate() { loop_w.push(b.add(&mut rb, &format!("loop{i}"), ChannelRange::Unit, 0.0)); }
    owned.insert(root);
    b.push(sk, rb, SolverKind::Fk, &[root], &[], &[], OpKind::Root { j: root, ch, loops: loop_w.clone() });

    let mut limbs: Vec<(usize, Vec<usize>)> = vec![]; // (op index, chain)
    let mut tails: Vec<(String, Vec<usize>)> = vec![];
    for c in &plan.chains {
        let mut js: Vec<usize> = c.segments.iter().copied().filter(|i| *i < nseg && !owned.contains(i)).collect();
        if matches!(c.kind, ChainKind::Leg | ChainKind::Arm) {
            if let Some(&last) = c.segments.last() { if let Some(e) = plan.segments.iter().position(|s| s.parent == Some(last) && matches!(s.part.as_str(), "hand" | "foot")) { if !owned.contains(&e) && !js.contains(&e) { js.push(e); } } }
        }
        if js.is_empty() { continue; }
        let bname = c.name.replace('.', "_");
        let ok = consecutive(sk, &js);
        match c.kind {
            ChainKind::Leg | ChainKind::Arm if js.len() >= 3 && ok => {
                let mut bl = blk(&bname, BlockKind::LimbIkFk { chain: js.iter().map(|&i| name(i)).collect(), pole: format!("{bname}.pole") });
                let ikfk = b.add(&mut bl, "ikfk", ChannelRange::Unit, 0.0);
                let tgt = b.add(&mut bl, "ik_x", ChannelRange::Free, 0.0); b.add(&mut bl, "ik_y", ChannelRange::Free, 0.0); b.add(&mut bl, "ik_z", ChannelRange::Free, 0.0);
                let pole = b.add(&mut bl, "pole_x", ChannelRange::Free, 0.0); b.add(&mut bl, "pole_y", ChannelRange::Free, 0.0); b.add(&mut bl, "pole_z", ChannelRange::Free, 0.0);
                let roll = if c.kind == ChainKind::Leg { let r = b.add(&mut bl, "roll", ChannelRange::Signed, 0.0); b.add(&mut bl, "bank", ChannelRange::Signed, 0.0); Some(r) } else { None };
                let fk: Vec<usize> = js.iter().map(|&j| b.fk(&mut bl, sk, j)).collect();
                let (a, m, e) = (sk.joints[js[0]].head, sk.joints[js[1]].head, sk.joints[js[2]].head);
                let l1 = (m - a).length(); let axis = (e - a).normalize_or_zero();
                let mut bend = (m - a) - axis * (m - a).dot(axis);
                if bend.length() < 1e-3 * l1.max(1e-6) { bend = if c.kind == ChainKind::Leg { Vec3::NEG_Z } else { Vec3::Z }; }
                let rest_pole = m + bend.normalize() * l1;
                for &j in &js { owned.insert(j); }
                limbs.push((b.ops.len(), js.clone()));
                b.push(sk, bl, SolverKind::TwoBoneIk, &js, &[], &[], OpKind::Limb { chain: js.clone(), fk, ikfk, tgt, pole, roll, rest_pole, bend: bend_range(sk, &js) });
            }
            ChainKind::Spine | ChainKind::Neck | ChainKind::Tail if js.len() >= 2 && ok => {
                let wave = c.kind == ChainKind::Tail;
                let names: Vec<String> = js.iter().map(|&i| name(i)).collect();
                let mut bl = blk(&bname, if wave { BlockKind::TailWave { chain: names } } else { BlockKind::SplineSpine { chain: names } });
                let tip = b.add(&mut bl, "tip_x", ChannelRange::Free, 0.0); b.add(&mut bl, "tip_y", ChannelRange::Free, 0.0); b.add(&mut bl, "tip_z", ChannelRange::Free, 0.0);
                let twist = b.add(&mut bl, "twist", ChannelRange::Angle, 0.0);
                let wv = if wave { let a = b.add(&mut bl, "wave_amp", ChannelRange::Unit, 0.0); b.add(&mut bl, "wave_phase", ChannelRange::Angle, 0.0); b.add(&mut bl, "wave_freq", ChannelRange::Free, 1.0); Some(a) } else { None };
                let fk: Vec<usize> = js.iter().map(|&j| b.fk(&mut bl, sk, j)).collect();
                let mut pts: Vec<Vec3> = js.iter().map(|&j| sk.joints[j].head).collect(); pts.push(sk.joints[*js.last().unwrap()].tail);
                let cum: Vec<f32> = std::iter::once(0.0).chain(pts.windows(2).scan(0.0, |s, w| { *s += (w[1] - w[0]).length(); Some(*s) })).collect();
                let reach = *cum.last().unwrap(); if reach <= 1e-6 { return Err(format!("degenerate spline chain {bname}")); }
                let fracs: Vec<f32> = cum.iter().map(|c| c / reach).collect();
                let t0 = (pts[1] - pts[0]).normalize_or_zero(); let n = pts.len(); let t1 = (pts[n - 1] - pts[n - 2]).normalize_or_zero();
                let rs = Spline::new(pts[0], t0, pts[n - 1], t1, reach);
                let deltas: Vec<Vec3> = pts.iter().zip(&fracs).map(|(p, f)| *p - rs.at(*f)).collect();
                for &j in &js { owned.insert(j); }
                if wave { tails.push((bname.clone(), js.clone())); }
                b.push(sk, bl, SolverKind::SplineIk, &js, &[], &[], OpKind::Spline { chain: js.clone(), fk, tip, twist, wave: wv, fracs, deltas, t0, t1, reach });
            }
            ChainKind::Wing if js.len() >= 2 && ok => {
                let mut bl = blk(&bname, BlockKind::WingFold { chain: js.iter().map(|&i| name(i)).collect() });
                let fold = b.add(&mut bl, "fold", ChannelRange::Unit, 0.0);
                let fk: Vec<usize> = js.iter().map(|&j| b.fk(&mut bl, sk, j)).collect();
                for &j in &js { owned.insert(j); }
                b.push(sk, bl, SolverKind::Fk, &js, &[], &[], OpKind::Wing { chain: js.clone(), fk, fold });
            }
            _ => { add_fk(&mut b, sk, &bname, &js, &mut owned); }
        }
    }
    // Every remaining body joint gets plain FK so nothing is left without a control.
    let rest: Vec<usize> = (0..sk.joints.len()).filter(|i| sk.joints[*i].role == Role::Body && !owned.contains(i)).collect();
    if !rest.is_empty() { add_fk(&mut b, sk, "fk_misc", &rest, &mut owned); }
    let eyes: Vec<usize> = sk.eyes.clone();
    if !eyes.is_empty() { add_fk(&mut b, sk, "eyes_fk", &eyes, &mut owned); }

    // Twist helpers take a share of the child bone's axial twist.
    let helpers: Vec<usize> = (0..sk.joints.len()).filter(|i| sk.joints[*i].role == Role::Twist).collect();
    if !helpers.is_empty() {
        let mut bl = blk("twist", BlockKind::Mechanical { joints: helpers.iter().map(|&i| name(i)).collect() });
        let amount = b.add(&mut bl, "amount", ChannelRange::Unit, 0.5);
        let mut hs = vec![]; let mut drivers = vec![];
        for &h in &helpers {
            let p = sk.joints[h].parent.unwrap();
            let drv = sk.children(p).find(|&c| sk.joints[c].role == Role::Body);
            let axis = (sk.joints[p].tail - sk.joints[p].head).normalize_or_zero();
            let fk = b.fk(&mut bl, sk, h); hs.push((h, drv, axis, fk)); if let Some(d) = drv { drivers.push(d); }
            owned.insert(h);
        }
        b.push(sk, bl, SolverKind::Driver, &helpers, &drivers, &[], OpKind::Twist { helpers: hs, amount });
    }

    // Look-at layers: neck+head, then eyes.
    if let Some(h) = plan.head {
        let mut js = vec![(h, 1.0)]; if let Some(p) = sk.joints[h].parent { if p != root { js.insert(0, (p, 0.35)); } }
        let ids: Vec<usize> = js.iter().map(|x| x.0).collect();
        let head = sk.joints[h].head; let dist = (sk.joints[h].radius * 8.0).max(0.5);
        let mut bl = blk("look", BlockKind::LookAt { joints: ids.iter().map(|&i| name(i)).collect() });
        let tgt = b.add(&mut bl, "x", ChannelRange::Free, 0.0); b.add(&mut bl, "y", ChannelRange::Free, 0.0); b.add(&mut bl, "z", ChannelRange::Free, 0.0);
        let weight = b.add(&mut bl, "weight", ChannelRange::Unit, 1.0);
        b.push(sk, bl, SolverKind::LookAt, &ids, &ids, &[], OpKind::Look { joints: js, tgt, weight, rest_target: head + Vec3::NEG_Z * dist });
        if !eyes.is_empty() {
            let c = eyes.iter().map(|&e| sk.joints[e].head).sum::<Vec3>() / eyes.len() as f32;
            let mut bl = blk("eyes", BlockKind::LookAt { joints: eyes.iter().map(|&i| name(i)).collect() });
            let tgt = b.add(&mut bl, "x", ChannelRange::Free, 0.0); b.add(&mut bl, "y", ChannelRange::Free, 0.0); b.add(&mut bl, "z", ChannelRange::Free, 0.0);
            let weight = b.add(&mut bl, "weight", ChannelRange::Unit, 1.0);
            let mut deps = eyes.clone(); deps.push(h);
            b.push(sk, bl, SolverKind::LookAt, &eyes, &deps, &[], OpKind::Look { joints: eyes.iter().map(|&e| (e, 1.0)).collect(), tgt, weight, rest_target: c + Vec3::NEG_Z * dist });
        }
    }

    // Face: 52 channels; the jaw joint is driven by jawOpen.
    let face_channels: Vec<String> = f.bundle.articulation.as_ref().map(|a| a.shapes.iter().map(|s| s.channel.clone()).collect()).unwrap_or_default();
    let mut face_open = None;
    if !face_channels.is_empty() {
        let mut bl = blk("face", BlockKind::FaceChannels { channels: face_channels.clone() });
        let base = b.channels.len(); for c in &face_channels { b.add(&mut bl, c, ChannelRange::Unit, 0.0); }
        face_open = face_channels.iter().position(|c| c == "jawOpen").map(|i| base + i);
        let solver = Solver { name: "face_solve".into(), kind: SolverKind::Blendshape, block: "face".into(), inputs: bl.channels.iter().map(|c| format!("face.{}", c.name)).collect(), outputs: face_channels.iter().map(|c| format!("face.{c}")).collect(), params: Default::default() };
        b.solvers.push(solver); b.ops.push(Op { solver: "face_solve".into(), block: "face".into(), kind: OpKind::Face { base, n: face_channels.len() } }); b.blocks.push(bl);
    }
    if let Some(j) = sk.jaw {
        let mut bl = blk("jaw", BlockKind::Mechanical { joints: vec![name(j)] });
        let fk = b.fk(&mut bl, sk, j);
        let d = sk.joints[j].dofs.first().cloned();
        let (axis, min) = d.map(|d| (Vec3::from(d.axis), d.min)).unwrap_or((Vec3::X, -0.45));
        b.push(sk, bl, SolverKind::Driver, &[j], &[sk.joints[j].parent.unwrap_or(j)], &[], OpKind::Jaw { j, fk, open: face_open, axis, min });
        if let Some(s) = b.solvers.last_mut() { if face_open.is_some() { s.inputs.push("face.jawOpen".into()); s.inputs.push("solver:face_solve".into()); } }
        owned.insert(j);
    }

    // Secondary dynamics on tails (stateful; only active in time-stepped evaluation).
    for (bname, js) in &tails {
        let weight = b.channels.len();
        let bi = b.blocks.iter().position(|x| &x.name == bname).unwrap();
        let mut bl = std::mem::replace(&mut b.blocks[bi], blk("_", BlockKind::Root { joint: String::new() }));
        b.add(&mut bl, "dyn_weight", ChannelRange::Unit, 0.0); b.blocks[bi] = bl;
        let sname = format!("{bname}_dyn_solve");
        b.solvers.push(Solver { name: sname.clone(), kind: SolverKind::Spring, block: bname.clone(), inputs: vec![format!("{bname}.dyn_weight"), format!("solver:{bname}_solve")], outputs: js.iter().map(|&j| name(j)).collect(), params: [("stiffness".to_string(), 120.0), ("damping".to_string(), 18.0)].into_iter().collect() });
        b.ops.push(Op { solver: sname, block: bname.clone(), kind: OpKind::Spring { chain: js.clone(), stiffness: 120.0, damping: 18.0, weight } });
    }

    // Closed loops: the second joint must be a limb's end effector.
    let mut unsupported = 0;
    for (i, &(a, bj)) in sk.loops.iter().enumerate() {
        let Some((_, chain)) = limbs.iter().find(|(_, c)| c[2] == bj).cloned() else { unsupported += 1; continue };
        let mut deps = chain.clone(); deps.push(a);
        let sname = format!("loop{i}_solve");
        let mut inputs = vec![format!("root.loop{i}")];
        for d in &deps { if let Some(w) = b.writer.get(d) { let s = format!("solver:{w}"); if !inputs.contains(&s) { inputs.push(s); } } }
        b.solvers.push(Solver { name: sname.clone(), kind: SolverKind::ClosedLoop, block: "root".into(), inputs, outputs: chain[..3].iter().map(|&j| name(j)).collect(), params: Default::default() });
        b.ops.push(Op { solver: sname, block: "root".into(), kind: OpKind::Loop { a, chain: chain[..3].to_vec(), weight: loop_w[i] } });
    }
    let _ = JointKind::Fixed;

    let mut program = SailorRigProgram::new(&f.rig.asset_id, sk.joints.iter().map(|j| j.name.clone()).collect());
    program.graph_hash = f.rig.graph_hash.clone();
    program.blocks = b.blocks; program.solvers = b.solvers;
    let order = program.execution_order().map_err(|c| format!("solver cycle: {c:?}"))?;
    let index = b.channels.iter().enumerate().map(|(i, c)| (c.clone(), i)).collect();
    Ok(ControlRig { program, sk: sk.clone(), ops: b.ops, order, channels: b.channels, defaults: b.defaults, ranges: b.ranges, face_channels, unsupported_loops: unsupported, index })
}

fn add_fk(b: &mut Builder, sk: &Skeleton, bname: &str, js: &[usize], owned: &mut BTreeSet<usize>) {
    let mut bl = blk(bname, BlockKind::Mechanical { joints: js.iter().map(|&i| sk.joints[i].name.clone()).collect() });
    let mut joints = vec![];
    for &j in js {
        let base = b.fk(&mut bl, sk, j);
        let slider = if sk.joints[j].kind == JointKind::Slider { b.add(&mut bl, &format!("{}.t", sk.joints[j].name), ChannelRange::Free, 0.0); sk.joints[j].dofs.first().map(|d| Vec3::from(d.axis).normalize_or_zero()) } else { None };
        joints.push((j, base, slider)); owned.insert(j);
    }
    b.push(sk, bl, SolverKind::Fk, js, &[], &[], OpKind::Fk { joints });
}

/// Writes the compiled control rig into the canonical rig program and the graph's control domain.
pub fn install(f: &mut Forged, cr: &ControlRig) {
    let g = &mut f.graph;
    let kref = |g: &crate::canon::graph::SailorCharacterGraph, n: &str| NodeRef { domain: Domain::Kinematic, id: g.id(Domain::Kinematic, n) };
    g.control = cr.program.blocks.iter().map(|b| {
        let targets: Vec<NodeRef> = b.kind.joints().iter().filter(|j| g.kinematic.iter().any(|k| k.name == ***j)).map(|j| kref(g, j)).collect();
        let targets = if targets.is_empty() { vec![kref(g, &cr.sk.joints[0].name)] } else { targets };
        ControlNode { id: g.id(Domain::Control, &b.name), name: b.name.clone(), rig_block: b.name.clone(), targets }
    }).collect();
    let h = g.content_hash();
    f.bundle.graph_hash = Some(h.clone());
    let mut p = cr.program.clone(); p.graph_hash = Some(h);
    f.rig = p;
}


/// Allowed flexion range (radians) of a limb's mid joint, from its first hinge DOF and the rest
/// bend. Ranges narrower than 0.1 rad are treated as placeholders, not limits, so they never lock a limb.
pub fn bend_range(sk: &Skeleton, js: &[usize]) -> (f32, f32) {
    use std::f32::consts::PI;
    let free = (0.0, PI - 0.02);
    let (a, m, e) = (sk.joints[js[0]].head, sk.joints[js[1]].head, sk.joints[js[2]].head);
    let bend0 = super::solve::bend_angle(a, m, e);
    let Some(d) = sk.joints[js[1]].dofs.first() else { return free };
    let (lo, hi) = (d.min.min(d.max), d.min.max(d.max));
    let flex = lo.abs().max(hi.abs());
    if flex < 0.1 { return free; }
    let ext = if lo < 0.0 && hi > 0.0 { lo.abs().min(hi.abs()) } else { 0.0 };
    ((bend0 - ext).max(0.0), (bend0 + flex).min(PI - 0.02))
}
