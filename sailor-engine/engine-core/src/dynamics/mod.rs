//! Sprint 006 — dynamics intelligence. A character's cloth, hair, fur, feathers, tails and muscles
//! are described once in `SimulationIR` (versioned, hashable, solver-independent), routed to a
//! solver by `SolverRegistry`, executed by a deterministic XPBD core (`xpbd`), and built
//! automatically from a character description by `autopilot`, which also diagnoses and repairs a
//! failing setup. SG-006 (`sg006`) gates the result with fixed thresholds.
//!
//! Honest scope: this is the Stage 1–5 foundation (IR, registry, XPBD cloth/strands, anatomical
//! muscle deformation, autonomous setup). Learned acceleration (Stage 6), fluids, GPU solvers and
//! DCC cache adapters (Stage 7) are not here.
#![allow(dead_code)]
pub mod ir;
pub mod xpbd;
pub mod muscle;
pub mod strands;
pub mod autopilot;
pub mod sg006;
