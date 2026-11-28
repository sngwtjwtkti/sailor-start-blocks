//! Sprint 007 — appearance intelligence. Materials are described once in a renderer-independent IR
//! (`ir`, an OpenPBR-style parameter set plus declared texture colour spaces), built from procedural
//! graphs (`graph`, `procedural`), colour-managed in ACEScg (`color`), laid out in UDIM tiles (`uv`),
//! evolved by a surface-state model (`state`: wetness, dirt, wear), generated from a creature
//! description (`creature`), compiled to WGSL and MaterialX text (`compile`) and checked against a
//! CPU reference BRDF (`lookdev`). SA-001 (`sa001`) gates all of it with fixed thresholds.
//!
//! Honest scope: no neural texture synthesis, no UV *unwrapping* (islands are packed, not cut), no
//! DCC renderer adapters and no GPU look-dev renders here; the compile target is validated with naga,
//! not executed on a GPU in this module.
#![allow(dead_code)]
pub mod color;
pub mod ir;
pub mod procedural;
pub mod graph;
pub mod uv;
pub mod state;
pub mod creature;
pub mod compile;
pub mod lookdev;
pub mod sa001;
