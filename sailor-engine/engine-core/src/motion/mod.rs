//! Phase 6 — universal motion & performance. ActionSpec compiler (`action`), rig conditioning
//! (`rigmap`), procedural rig-conditioned synthesis with physical constraint solving (`synth`,
//! `physics`), layering / state machine / curve editing (`layers`), learned-prior adapters
//! (`priors`) and the SG-005 benchmark (`sg005`).
#![allow(dead_code)]
pub mod action;
pub mod rigmap;
pub mod physics;
pub mod synth;
pub mod layers;
pub mod priors;
pub mod sg005;
pub mod contacts;
pub mod matching;

#[cfg(test)]
mod tests;
