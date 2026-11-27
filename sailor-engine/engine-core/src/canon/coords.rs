//! Coordinate convention shared by every canonical asset: right-handed, metres,
//! +Y up, -Z forward, +X right. Feet rest on y = 0 and the asset is centred on
//! the vertical axis.
use super::{finite3, Issue, Report};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CoordinateSystem {
    pub handedness: Handedness,
    pub up: Axis,
    pub forward: Axis,
    pub meters_per_unit: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Handedness { Right, Left }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis { #[serde(rename = "+x")] PosX, #[serde(rename = "-x")] NegX, #[serde(rename = "+y")] PosY, #[serde(rename = "-y")] NegY, #[serde(rename = "+z")] PosZ, #[serde(rename = "-z")] NegZ }

impl CoordinateSystem {
    pub const SAILOR: CoordinateSystem = CoordinateSystem {
        handedness: Handedness::Right, up: Axis::PosY, forward: Axis::NegZ, meters_per_unit: 1.0,
    };
    pub fn validate(&self, path: &str) -> Report {
        if *self == Self::SAILOR { vec![] } else {
            vec![Issue::new(path, "coordinate system must be right-handed, metres, +Y up, -Z forward")]
        }
    }
}

impl Default for CoordinateSystem { fn default() -> Self { Self::SAILOR } }

/// Local TRS transform. Rotation is a unit quaternion [x, y, z, w].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl Default for Transform {
    fn default() -> Self { Self { translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] } }
}

impl Transform {
    pub fn at(t: [f32; 3]) -> Self { Self { translation: t, ..Default::default() } }

    /// Transform hygiene: finite values, unit rotation, strictly positive scale
    /// (mirroring belongs in geometry, never in a transform: negative scale flips winding).
    pub fn validate(&self, path: &str) -> Report {
        let mut r = vec![];
        if !finite3(&self.translation) || !self.rotation.iter().all(|c| c.is_finite()) || !finite3(&self.scale) {
            r.push(Issue::new(path, "transform has non-finite values"));
            return r;
        }
        let n = self.rotation.iter().map(|c| c * c).sum::<f32>().sqrt();
        if (n - 1.0).abs() > 1e-3 { r.push(Issue::new(path, format!("rotation is not unit length ({n:.4})"))); }
        if self.scale.iter().any(|s| *s <= 0.0) { r.push(Issue::new(path, "scale must be strictly positive")); }
        r
    }

    pub fn to_mat4(&self) -> glam::Mat4 {
        glam::Mat4::from_scale_rotation_translation(
            self.scale.into(), glam::Quat::from_array(self.rotation).normalize(), self.translation.into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb { pub min: [f32; 3], pub max: [f32; 3] }

impl Aabb {
    pub fn of(points: &[[f32; 3]]) -> Option<Aabb> {
        let mut it = points.iter().filter(|p| finite3(p));
        let f = *it.next()?;
        let (mut mn, mut mx) = (f, f);
        for p in it { for k in 0..3 { mn[k] = mn[k].min(p[k]); mx[k] = mx[k].max(p[k]); } }
        Some(Aabb { min: mn, max: mx })
    }
    pub fn size(&self) -> [f32; 3] { [self.max[0] - self.min[0], self.max[1] - self.min[1], self.max[2] - self.min[2]] }
}

/// What normalization did, so it can be recorded in provenance and undone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormalizationRecord {
    pub offset: [f32; 3],
    pub uniform_scale: f32,
    pub source_bounds: Aabb,
    pub result_bounds: Aabb,
}

/// Centres X/Z on the origin, rests the lowest point on y = 0 and, when a target
/// height is given, scales uniformly so the asset is exactly that tall in metres.
pub fn normalize_points(points: &mut [[f32; 3]], target_height_m: Option<f32>) -> Option<NormalizationRecord> {
    let src = Aabb::of(points)?;
    let h = src.size()[1];
    let s = match target_height_m { Some(t) if t > 0.0 && h > 1e-9 => t / h, _ => 1.0 };
    let off = [-(src.min[0] + src.max[0]) * 0.5, -src.min[1], -(src.min[2] + src.max[2]) * 0.5];
    for p in points.iter_mut() { for k in 0..3 { p[k] = (p[k] + off[k]) * s; } }
    Some(NormalizationRecord { offset: off, uniform_scale: s, source_bounds: src, result_bounds: Aabb::of(points)? })
}

/// Checks the convention invariants on already-normalized points.
pub fn check_normalized(points: &[[f32; 3]], path: &str, tol: f32) -> Report {
    let mut r = vec![];
    if points.iter().any(|p| !finite3(p)) { r.push(Issue::new(path, "non-finite position")); }
    if let Some(b) = Aabb::of(points) {
        if b.min[1].abs() > tol { r.push(Issue::new(path, format!("lowest point at y={:.4}, expected 0", b.min[1]))); }
        let cx = (b.min[0] + b.max[0]) * 0.5; let cz = (b.min[2] + b.max[2]) * 0.5;
        if cx.abs() > tol || cz.abs() > tol { r.push(Issue::new(path, "not centred on the vertical axis")); }
    }
    r
}
