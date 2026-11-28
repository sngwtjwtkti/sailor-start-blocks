//! Material graph: a small deterministic scalar node graph (noise, voronoi, ramp, math) evaluated
//! on the CPU and baked to texture grids. Compiles nothing to the GPU (see `compile` for what does).
use super::procedural::{fbm, voronoi};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    Const(f32),
    Noise { scale: f32, octaves: u32, seed: u32 },
    Voronoi { scale: f32, seed: u32, cell: bool },
    /// inputs: [a, b, t]
    Mix,
    /// inputs: [a, b]
    Mul,
    Add,
    /// input: [x]; piecewise-linear over (x, y) stops sorted by x.
    Ramp(Vec<(f32, f32)>),
    /// input: [x]; clamp to [0,1].
    Saturate,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node { pub kind: Kind, pub inputs: Vec<usize> }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialGraph { pub nodes: Vec<Node>, pub output: usize }

impl MaterialGraph {
    pub fn add(&mut self, kind: Kind, inputs: &[usize]) -> usize { self.nodes.push(Node { kind, inputs: inputs.to_vec() }); self.nodes.len() - 1 }
    pub fn new() -> Self { Self { nodes: vec![], output: 0 } }

    fn arity(k: &Kind) -> usize { match k { Kind::Const(_) | Kind::Noise { .. } | Kind::Voronoi { .. } => 0, Kind::Mix => 3, Kind::Mul | Kind::Add => 2, Kind::Ramp(_) | Kind::Saturate => 1 } }

    pub fn validate(&self) -> Vec<String> {
        let mut e = Vec::new();
        if self.output >= self.nodes.len() { e.push("output node missing".into()) }
        for (i, n) in self.nodes.iter().enumerate() {
            if n.inputs.len() != Self::arity(&n.kind) { e.push(format!("node {i}: expected {} inputs, has {}", Self::arity(&n.kind), n.inputs.len())) }
            for &j in &n.inputs { if j >= self.nodes.len() { e.push(format!("node {i}: input {j} missing")) } else if j >= i { e.push(format!("node {i}: input {j} is not earlier (cycle/forward ref)")) } }
            if let Kind::Ramp(s) = &n.kind { if s.is_empty() || s.windows(2).any(|w| w[0].0 > w[1].0) { e.push(format!("node {i}: ramp stops must be non-empty and sorted")) } }
            if let Kind::Noise { scale, .. } | Kind::Voronoi { scale, .. } = &n.kind { if !(*scale > 0.0) { e.push(format!("node {i}: scale must be > 0")) } }
        }
        e
    }

    pub fn eval(&self, p: Vec3) -> f32 {
        let mut v = vec![0.0f32; self.nodes.len()];
        for (i, n) in self.nodes.iter().enumerate() {
            let a = |k: usize| v[n.inputs[k]];
            v[i] = match &n.kind {
                Kind::Const(c) => *c,
                Kind::Noise { scale, octaves, seed } => fbm(p * *scale, *octaves, *seed),
                Kind::Voronoi { scale, seed, cell } => { let (d, id) = voronoi(p * *scale, *seed); if *cell { id } else { d } }
                Kind::Mix => a(0) + (a(1) - a(0)) * a(2).clamp(0.0, 1.0),
                Kind::Mul => a(0) * a(1),
                Kind::Add => a(0) + a(1),
                Kind::Saturate => a(0).clamp(0.0, 1.0),
                Kind::Ramp(s) => { let x = a(0); if x <= s[0].0 { s[0].1 } else if x >= s[s.len() - 1].0 { s[s.len() - 1].1 } else {
                    let k = s.windows(2).position(|w| x >= w[0].0 && x <= w[1].0).unwrap(); let (x0, y0) = s[k]; let (x1, y1) = s[k + 1];
                    if x1 > x0 { y0 + (y1 - y0) * (x - x0) / (x1 - x0) } else { y1 } } }
            };
        }
        v[self.output]
    }

    /// Bake onto an n×n grid over the unit square at height `z`. Deterministic.
    pub fn bake(&self, n: usize, z: f32) -> Vec<f32> {
        (0..n * n).map(|k| self.eval(Vec3::new((k % n) as f32 / n as f32, (k / n) as f32 / n as f32, z))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scales: voronoi distance shaped by a ramp, modulated by large-scale noise.
    pub fn scales() -> MaterialGraph {
        let mut g = MaterialGraph::new();
        let v = g.add(Kind::Voronoi { scale: 14.0, seed: 5, cell: false }, &[]);
        let r = g.add(Kind::Ramp(vec![(0.0, 1.0), (0.45, 0.8), (0.7, 0.0)]), &[v]);
        let n = g.add(Kind::Noise { scale: 3.0, octaves: 3, seed: 8 }, &[]);
        let half = g.add(Kind::Const(0.5), &[]);
        let m = g.add(Kind::Mix, &[r, n, half]);
        g.output = g.add(Kind::Saturate, &[m]);
        g
    }

    #[test]
    fn graph_is_valid_deterministic_and_bounded() {
        let g = scales();
        assert!(g.validate().is_empty(), "{:?}", g.validate());
        let a = g.bake(32, 0.25); let b = g.bake(32, 0.25);
        assert_eq!(a, b);
        assert!(a.iter().all(|v| (0.0..=1.0).contains(v)));
        let (lo, hi) = a.iter().fold((1.0f32, 0.0f32), |(l, h), v| (l.min(*v), h.max(*v)));
        assert!(hi - lo > 0.4, "pattern has contrast: {lo}..{hi}");
        assert_eq!(g, serde_json::from_str::<MaterialGraph>(&serde_json::to_string(&g).unwrap()).unwrap());
    }

    #[test]
    fn invalid_graphs_are_reported() {
        let mut g = MaterialGraph::new();
        g.add(Kind::Mix, &[0, 0]);
        g.add(Kind::Ramp(vec![(1.0, 0.0), (0.0, 1.0)]), &[5]);
        g.add(Kind::Noise { scale: 0.0, octaves: 2, seed: 1 }, &[]);
        let e = g.validate().join(" | ");
        assert!(e.contains("expected 3 inputs") && e.contains("missing") && e.contains("sorted") && e.contains("scale"), "{e}");
    }

    #[test]
    fn ramp_and_mix_math() {
        let mut g = MaterialGraph::new();
        let x = g.add(Kind::Const(0.25), &[]);
        let r = g.add(Kind::Ramp(vec![(0.0, 0.0), (0.5, 1.0)]), &[x]);
        g.output = r; assert!((g.eval(Vec3::ZERO) - 0.5).abs() < 1e-6);
    }
}
