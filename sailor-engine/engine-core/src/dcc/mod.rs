//! Sailor DCC kernel: the modeling/sculpting layer that sits *before* rendering.
//! Phase A: half-edge topology, Euler operators, modeling ops, voxel booleans.
//! Phase B: sculpt brushes + dynamic topology, multires with creases, field-guided remesh.
#![allow(dead_code)]
pub mod mesh;
pub mod ops;
pub mod boolean;
pub mod sculpt;
pub mod multires;
pub mod remesh;
