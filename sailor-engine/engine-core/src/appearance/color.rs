//! Colour management: sRGB transfer, linear sRGB and ACEScg (AP1) working space.
use glam::{Mat3, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Space { Srgb, LinearSrgb, AcesCg }

pub fn srgb_to_linear(c: f32) -> f32 { if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }
pub fn linear_to_srgb(c: f32) -> f32 { let c = c.max(0.0); if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } }

/// Linear Rec.709/sRGB (D65) → ACEScg (AP1, D60 via Bradford). Rows sum to 1 so white stays white.
pub fn srgb_to_acescg() -> Mat3 {
    Mat3::from_cols_array(&[0.613097, 0.070194, 0.020616, 0.339523, 0.916354, 0.109570, 0.047379, 0.013452, 0.869815])
}
pub fn acescg_to_srgb() -> Mat3 { srgb_to_acescg().inverse() }

pub fn to_linear_srgb(c: Vec3, from: Space) -> Vec3 {
    match from {
        Space::Srgb => c.map(srgb_to_linear),
        Space::LinearSrgb => c,
        Space::AcesCg => acescg_to_srgb() * c,
    }
}
pub fn from_linear_srgb(c: Vec3, to: Space) -> Vec3 {
    match to {
        Space::Srgb => c.map(linear_to_srgb),
        Space::LinearSrgb => c,
        Space::AcesCg => srgb_to_acescg() * c,
    }
}
pub fn convert(c: Vec3, from: Space, to: Space) -> Vec3 { if from == to { c } else { from_linear_srgb(to_linear_srgb(c, from), to) } }

pub fn luminance_srgb(c: Vec3) -> f32 { 0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_transfer_round_trips_and_is_monotone() {
        let mut prev = -1.0;
        for i in 0..=255 {
            let c = i as f32 / 255.0; let l = srgb_to_linear(c);
            assert!((linear_to_srgb(l) - c).abs() < 1e-5, "{i}");
            assert!(l > prev || i == 0); prev = l;
        }
        assert!((srgb_to_linear(0.5) - 0.2140).abs() < 1e-3);
    }

    #[test]
    fn acescg_keeps_white_and_round_trips() {
        let w = srgb_to_acescg() * Vec3::ONE;
        assert!((w - Vec3::ONE).abs().max_element() < 2e-3, "white {w:?}");
        for c in [Vec3::new(0.8, 0.2, 0.1), Vec3::new(0.05, 0.4, 0.9), Vec3::splat(0.18)] {
            let back = convert(convert(c, Space::LinearSrgb, Space::AcesCg), Space::AcesCg, Space::LinearSrgb);
            assert!((back - c).abs().max_element() < 1e-5);
        }
        let grey = convert(Vec3::splat(0.18), Space::LinearSrgb, Space::AcesCg);
        assert!((grey - Vec3::splat(0.18)).abs().max_element() < 1e-3, "neutral stays neutral");
    }

    #[test]
    fn display_chain_srgb_to_acescg_and_back_is_lossless() {
        let c = Vec3::new(0.9, 0.35, 0.12);
        let r = convert(convert(c, Space::Srgb, Space::AcesCg), Space::AcesCg, Space::Srgb);
        assert!((r - c).abs().max_element() < 1e-4);
    }
}
