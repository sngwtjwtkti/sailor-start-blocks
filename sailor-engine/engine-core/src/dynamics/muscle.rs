//! Sprint 006 Stage 4 — anatomical muscle deformation: a spindle of cross-section rings between an
//! origin and an insertion. Volume is conserved as the muscle lengthens/shortens and contraction
//! bulges the belly, so flexed limbs gain mass in the middle instead of collapsing like a tube.
use glam::Vec3;

#[derive(Debug, Clone)]
pub struct Muscle {
    pub rest_len: f32,
    /// Radius profile along the belly at rest, sampled at ring centres (0 = origin end, 1 = insertion).
    pub profile: Vec<f32>,
    /// How much the belly swells at full activation (fraction of rest radius).
    pub bulge: f32,
}

impl Muscle {
    /// Fusiform profile: thin tendons, full belly.
    pub fn fusiform(rest_len: f32, belly_radius: f32, rings: usize, bulge: f32) -> Self {
        let profile = (0..rings).map(|i| { let t = (i as f32 + 0.5) / rings as f32; belly_radius * (0.25 + 0.75 * (std::f32::consts::PI * t).sin().powf(0.8)) }).collect();
        Self { rest_len, profile, bulge }
    }

    fn volume_of(&self, len: f32, radii: &[f32]) -> f32 {
        let dz = len / radii.len() as f32;
        radii.iter().map(|r| std::f32::consts::PI * r * r * dz).sum()
    }

    pub fn rest_volume(&self) -> f32 { self.volume_of(self.rest_len, &self.profile) }

    /// Ring radii for a given length and activation (0..1). Volume equals rest volume (plus the
    /// requested contraction bulge is redistributed, not created): radii are rescaled to conserve it.
    pub fn radii(&self, len: f32, activation: f32) -> Vec<f32> {
        let n = self.profile.len();
        let raw: Vec<f32> = (0..n).map(|i| {
            let t = (i as f32 + 0.5) / n as f32;
            let belly = (std::f32::consts::PI * t).sin();
            self.profile[i] * (1.0 + self.bulge * activation.clamp(0.0, 1.0) * belly)
        }).collect();
        let v = self.volume_of(len, &raw);
        let k = (self.rest_volume() / v).sqrt();
        raw.iter().map(|r| r * k).collect()
    }

    /// World-space ring centres, radii and the axis for the current origin/insertion.
    pub fn deform(&self, origin: Vec3, insertion: Vec3, activation: f32) -> (Vec<Vec3>, Vec<f32>, Vec3) {
        let axis = insertion - origin; let len = axis.length();
        let dir = if len > 1e-9 { axis / len } else { Vec3::Y };
        let radii = self.radii(len.max(1e-4), activation);
        let n = radii.len();
        let centres = (0..n).map(|i| origin + dir * (len * (i as f32 + 0.5) / n as f32)).collect();
        (centres, radii, dir)
    }

    pub fn volume(&self, origin: Vec3, insertion: Vec3, activation: f32) -> f32 {
        let (_, r, _) = self.deform(origin, insertion, activation);
        self.volume_of((insertion - origin).length(), &r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_is_conserved_across_stretch_and_contraction() {
        let m = Muscle::fusiform(0.3, 0.04, 16, 0.25);
        let v0 = m.rest_volume();
        let mut worst = 0.0f32;
        for stretch in [0.7, 0.85, 1.0, 1.15, 1.3] {
            for act in [0.0, 0.5, 1.0] {
                let v = m.volume(Vec3::ZERO, Vec3::new(0.0, 0.3 * stretch, 0.0), act);
                worst = worst.max(((v - v0) / v0).abs());
            }
        }
        assert!(worst < 1e-4, "volume drift {worst}");
    }

    #[test]
    fn shortening_bulges_and_lengthening_thins() {
        let m = Muscle::fusiform(0.3, 0.04, 16, 0.25);
        let rest = m.radii(0.3, 0.0)[8];
        let short = m.radii(0.2, 0.0)[8];
        let long = m.radii(0.4, 0.0)[8];
        assert!(short > rest && long < rest, "{short} {rest} {long}");
        let flexed = m.radii(0.3, 1.0);
        assert!(flexed[8] > m.radii(0.3, 0.0)[8], "belly swells under activation");
        assert!(flexed[0] < m.radii(0.3, 0.0)[0] * 1.01, "tendon ends do not swell as much");
    }

    #[test]
    fn rings_follow_the_attachments() {
        let m = Muscle::fusiform(0.3, 0.04, 8, 0.2);
        let (c, r, d) = m.deform(Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.3), 0.4);
        assert_eq!(c.len(), 8); assert_eq!(r.len(), 8);
        assert!((d - Vec3::Z).length() < 1e-6);
        assert!((c[0].z - 0.01875).abs() < 1e-5 && (c[7].z - 0.28125).abs() < 1e-5);
    }
}
