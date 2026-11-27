//! Phase 2 — multi-route geometry generation. A prompt is compiled into a typed
//! `CharacterSpec`, a parametric `BodyPlan` is derived from its counts and
//! proportions (no fixed templates), a route turns the plan into geometry, the
//! normalization service heals and grounds it, and `assemble` writes the
//! canonical graph / bundle / rig from Phase 1. `sg001` benchmarks six archetypes.
#![allow(dead_code)]
pub mod spec;
pub mod plan;
pub mod sdf;
pub mod mesher;
pub mod routes;
pub mod normalize;
pub mod assemble;
pub mod sg001;

#[cfg(test)]
mod tests;
