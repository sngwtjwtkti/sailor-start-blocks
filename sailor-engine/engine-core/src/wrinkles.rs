//! Expression -> wrinkle-map blend weights. A shader blends the "compressed" wrinkle normal map per region with these weights
//! (and fades the stretched-skin look in the opposite direction). The wrinkle TEXTURES themselves must be authored or generated;
//! this module only decides how strongly each region wrinkles for a given `Controls` frame.
use crate::facial_channels::Controls;

pub const REGIONS: [&str; 9] = ["forehead", "glabella", "crowsFeetL", "crowsFeetR", "nasolabialL", "nasolabialR", "noseBridge", "chin", "lipsPucker"];

pub fn weights(c: &Controls) -> [f32; 9] {
    let g = |n: &str| c.get(n); let m = |a: f32, b: f32| a.max(b);
    let clamp = |x: f32| x.clamp(0.0, 1.0);
    [
        clamp(m(g("browInnerUp") * 0.9, (g("browOuterUpLeft") + g("browOuterUpRight")) * 0.5)),
        clamp((g("browDownLeft") + g("browDownRight")) * 0.5 * 0.9 + g("noseSneerLeft") * 0.15 + g("noseSneerRight") * 0.15),
        clamp(g("eyeSquintLeft") * 0.6 + g("cheekSquintLeft") * 0.6 + g("mouthSmileLeft") * 0.3),
        clamp(g("eyeSquintRight") * 0.6 + g("cheekSquintRight") * 0.6 + g("mouthSmileRight") * 0.3),
        clamp(g("mouthSmileLeft") * 0.7 + g("noseSneerLeft") * 0.4 + g("cheekSquintLeft") * 0.3),
        clamp(g("mouthSmileRight") * 0.7 + g("noseSneerRight") * 0.4 + g("cheekSquintRight") * 0.3),
        clamp((g("noseSneerLeft") + g("noseSneerRight")) * 0.5 * 1.1),
        clamp(g("mouthShrugLower") * 0.8 + g("mouthPressLeft") * 0.2 + g("mouthPressRight") * 0.2),
        clamp(g("mouthPucker") * 0.8 + g("mouthFunnel") * 0.3),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn w(spec: &str) -> [f32; 9] { weights(&Controls::parse(spec).unwrap()) }
    #[test] fn neutral_has_no_wrinkles() { assert!(weights(&Controls::default()).iter().all(|x| *x == 0.0)); }
    #[test] fn surprise_wrinkles_forehead_not_glabella() { let a = w("browInnerUp=1,browOuterUpLeft=1,browOuterUpRight=1"); assert!(a[0] > 0.8 && a[1] == 0.0); }
    #[test] fn anger_wrinkles_glabella_and_nose() { let a = w("browDownLeft=1,browDownRight=1,noseSneerLeft=1,noseSneerRight=1"); assert!(a[1] > 0.8 && a[6] > 0.9 && a[0] == 0.0); }
    #[test] fn one_sided_smile_is_asymmetric() { let a = w("mouthSmileLeft=1,cheekSquintLeft=1"); assert!(a[2] > 0.6 && a[3] == 0.0 && a[4] > a[5]); }
    #[test] fn all_weights_stay_in_range() { let a = weights(&Controls([1.0; 52])); assert!(a.iter().all(|x| (0.0..=1.0).contains(x))); }
}
