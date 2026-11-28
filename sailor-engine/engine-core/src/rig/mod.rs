//! Phase 5 — animator control-rig compiler. Turns the Phase 4 skeleton into modular animator
//! controls (`metarig`), evaluates them with deterministic solvers (`solve`) forward and backward
//! (`eval`), bakes clips into reduced control curves (`bake`), exports glTF / OpenUSD / Blender
//! (`export`) and scores everything with the SG-004 benchmark (`sg004`).
#![allow(dead_code)]
pub mod solve;
pub mod metarig;
pub mod eval;
pub mod bake;
pub mod export;
pub mod sg004;
pub mod spaces;
pub mod interface;

#[cfg(test)]
mod tests;

use crate::articulate::skeleton;
use crate::forge::assemble::Forged;

/// Compiles the control rig for an articulated character and installs it as the canonical rig.
pub fn compile_and_install(f: &mut Forged) -> Result<metarig::ControlRig, String> {
    if f.bundle.articulation.is_none() { return Err("character is not articulated (run Phase 4 first)".into()); }
    let sk = skeleton::compile(f)?;
    let mut cr = metarig::compile(f, &sk)?;
    metarig::install(f, &cr);
    crate::articulate::rebind_articulation_ir(f);
    cr.program = f.rig.clone();
    Ok(cr)
}
