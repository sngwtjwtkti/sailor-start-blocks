//! StyleProfile: one data object that decides how any body is shaded, outlined, lit,
//! post-processed and timed. The body layer (geometry + rig) never changes between styles.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shading { Pbr, Stylized, Clay, Toon, Vector, Painterly }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EyeStyle { Realistic, Glossy, Bead, Flat, Vector }

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Outline { pub enabled: bool, pub px: f32, pub inner_px: f32, pub color: [f32; 3], pub hull: bool, pub hull_width: f32 }

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Timing { pub fps: u32, pub hold: u32, pub squash_stretch: f32, pub jitter: f32 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StyleProfile {
    pub name: String,
    pub shading: Shading,
    pub eyes: EyeStyle,
    /// Toon / vector tone bands (0 = continuous).
    pub bands: u8,
    pub band_soft: f32,
    pub shadow_hue_shift: f32,
    pub saturation: f32,
    pub contrast: f32,
    pub sss: f32,
    pub spec: f32,
    pub rim: f32,
    pub ao: f32,
    pub bump: f32,
    pub halftone: f32,
    pub hatch: f32,
    pub grain: f32,
    pub bloom: f32,
    pub vignette: f32,
    pub painterly_radius: u32,
    pub outline: Outline,
    pub timing: Timing,
    /// 0 = realistic proportions, 1 = strongly stylized; fed to the forge before meshing.
    pub proportion_stylization: f32,
    pub background: [[f32; 3]; 2],
    pub key_color: [f32; 3],
    pub fill_color: [f32; 3],
    pub rim_color: [f32; 3],
    pub exposure: f32,
}

fn c(r: u8, g: u8, b: u8) -> [f32; 3] { [(r as f32 / 255.0).powf(2.2), (g as f32 / 255.0).powf(2.2), (b as f32 / 255.0).powf(2.2)] }

impl StyleProfile {
    pub fn presets() -> Vec<StyleProfile> { vec![Self::pixar(), Self::realistic(), Self::clay(), Self::cel_ink(), Self::gta_vector(), Self::painterly()] }
    pub fn by_name(n: &str) -> Option<StyleProfile> { Self::presets().into_iter().find(|s| s.name == n) }

    fn base(name: &str) -> StyleProfile {
        StyleProfile {
            name: name.into(), shading: Shading::Pbr, eyes: EyeStyle::Realistic, bands: 0, band_soft: 0.1, shadow_hue_shift: 0.0, saturation: 1.0, contrast: 1.0,
            sss: 0.5, spec: 1.0, rim: 0.4, ao: 0.8, bump: 1.0, halftone: 0.0, hatch: 0.0, grain: 0.02, bloom: 0.15, vignette: 0.25, painterly_radius: 0,
            outline: Outline { enabled: false, px: 0.0, inner_px: 0.0, color: [0.02, 0.02, 0.03], hull: false, hull_width: 0.0 },
            timing: Timing { fps: 24, hold: 1, squash_stretch: 0.0, jitter: 0.0 },
            proportion_stylization: 0.4,
            background: [c(58, 66, 84), c(24, 26, 34)], key_color: [1.0, 0.93, 0.82], fill_color: c(150, 170, 215), rim_color: c(170, 205, 255), exposure: 1.0,
        }
    }

    pub fn pixar() -> Self {
        let mut s = Self::base("pixar");
        s.shading = Shading::Stylized; s.eyes = EyeStyle::Glossy; s.sss = 1.0; s.spec = 0.9; s.rim = 0.7; s.ao = 0.9; s.saturation = 1.18; s.shadow_hue_shift = 0.35;
        s.bump = 0.35; s.bloom = 0.22; s.proportion_stylization = 1.0; s.timing = Timing { fps: 24, hold: 1, squash_stretch: 0.35, jitter: 0.0 };
        s.background = [c(120, 160, 220), c(40, 52, 96)]; s
    }
    pub fn realistic() -> Self {
        let mut s = Self::base("realistic");
        s.shading = Shading::Pbr; s.eyes = EyeStyle::Realistic; s.sss = 0.9; s.spec = 1.0; s.bump = 1.4; s.proportion_stylization = 0.0; s.grain = 0.035;
        s.timing = Timing { fps: 30, hold: 1, squash_stretch: 0.0, jitter: 0.0 }; s.background = [c(70, 72, 78), c(18, 18, 22)]; s
    }
    pub fn clay() -> Self {
        let mut s = Self::base("clay");
        s.shading = Shading::Clay; s.eyes = EyeStyle::Bead; s.sss = 0.2; s.spec = 0.25; s.rim = 0.2; s.ao = 1.0; s.bump = 2.0; s.saturation = 1.08; s.grain = 0.045;
        s.proportion_stylization = 0.85; s.timing = Timing { fps: 24, hold: 2, squash_stretch: 0.2, jitter: 0.012 };
        s.background = [c(196, 176, 150), c(120, 100, 84)]; s.key_color = [1.0, 0.88, 0.7]; s
    }
    pub fn cel_ink() -> Self {
        let mut s = Self::base("cel_ink");
        s.shading = Shading::Toon; s.eyes = EyeStyle::Flat; s.bands = 3; s.band_soft = 0.03; s.shadow_hue_shift = 0.6; s.saturation = 1.25; s.sss = 0.0; s.spec = 0.4; s.rim = 0.9;
        s.ao = 0.2; s.bump = 0.0; s.hatch = 0.55; s.grain = 0.012; s.bloom = 0.08; s.proportion_stylization = 0.7;
        s.outline = Outline { enabled: true, px: 4.0, inner_px: 2.0, color: [0.015, 0.01, 0.03], hull: true, hull_width: 0.006 };
        s.timing = Timing { fps: 24, hold: 2, squash_stretch: 0.1, jitter: 0.0 }; s.background = [c(246, 232, 208), c(220, 200, 170)]; s
    }
    pub fn gta_vector() -> Self {
        let mut s = Self::base("gta_vector");
        s.shading = Shading::Vector; s.eyes = EyeStyle::Vector; s.bands = 4; s.band_soft = 0.015; s.saturation = 1.45; s.contrast = 1.25; s.sss = 0.0; s.spec = 0.5; s.rim = 1.0;
        s.ao = 0.0; s.bump = 0.0; s.halftone = 0.5; s.grain = 0.0; s.bloom = 0.05; s.vignette = 0.0; s.proportion_stylization = 0.35;
        s.outline = Outline { enabled: true, px: 5.0, inner_px: 2.5, color: [0.02, 0.01, 0.02], hull: true, hull_width: 0.008 };
        s.background = [c(255, 140, 90), c(255, 60, 120)]; s.key_color = [1.0, 0.82, 0.6]; s.rim_color = c(60, 230, 230); s
    }
    pub fn painterly() -> Self {
        let mut s = Self::base("painterly");
        s.shading = Shading::Painterly; s.eyes = EyeStyle::Glossy; s.bands = 5; s.band_soft = 0.12; s.shadow_hue_shift = 0.5; s.saturation = 1.3; s.sss = 0.3; s.spec = 0.5;
        s.rim = 0.8; s.ao = 0.5; s.bump = 0.5; s.grain = 0.04; s.painterly_radius = 4; s.proportion_stylization = 0.75; s.background = [c(34, 52, 86), c(150, 70, 90)];
        s.outline = Outline { enabled: true, px: 2.0, inner_px: 1.0, color: [0.06, 0.03, 0.08], hull: false, hull_width: 0.0 }; s
    }

    /// Hard validity limits so a profile can never produce NaNs or invisible characters.
    pub fn validate(&self) -> Result<(), String> {
        let ok = |v: f32, lo: f32, hi: f32, n: &str| if v.is_finite() && v >= lo && v <= hi { Ok(()) } else { Err(format!("{}: {n}={v} outside {lo}..{hi}", self.name)) };
        ok(self.saturation, 0.0, 3.0, "saturation")?; ok(self.contrast, 0.3, 3.0, "contrast")?; ok(self.sss, 0.0, 2.0, "sss")?;
        ok(self.exposure, 0.1, 4.0, "exposure")?; ok(self.outline.px, 0.0, 20.0, "outline.px")?; ok(self.proportion_stylization, 0.0, 1.0, "proportion_stylization")?;
        ok(self.band_soft, 0.0, 1.0, "band_soft")?; ok(self.timing.fps as f32, 1.0, 240.0, "fps")?;
        if self.bands > 12 { return Err(format!("{}: too many bands", self.name)); }
        Ok(())
    }
}
