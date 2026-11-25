//! Sailor character synthesis. Every character is generated from a parameter vector (`CharacterParams`):
//! a signed-distance head sculpt (skull, face mass, cheeks, jaw, chin, orbital sockets, eyelid shells cut by an
//! almond aperture, nose, lips, creases) sampled as a star-shaped continuous surface with analytic SDF normals,
//! layered optical eyes (sclera, iris lens, pupil, cornea), sculpted hair masses with strand clumps plus spline
//! locks, brows, lashes, ears, jewellery and garments. No external meshes, scans or character tools are used.
use crate::{animation::Rig, mesh::Vertex, mesh_gen::{smin, vert}};
use glam::Vec3;
use std::f32::consts::{PI, TAU};

pub const CORNEA_MESH: u32 = 17;
pub const SCLERA: f32 = 4.0;
pub const IRIS: f32 = 5.0;
pub const PUPIL: f32 = 6.0;
pub const CORNEA: f32 = 7.0;
pub const TRIM: f32 = 8.0;
pub const MOUTH: f32 = 9.0;
/// Star-shaped sampling centre of the head and hair surfaces, head-local.
const CENTRE: Vec3 = Vec3::new(0.0, 0.11, 0.005);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CharacterStyle { Stylized, Realistic }
impl CharacterStyle {
    pub fn parse(s: &str) -> Option<Self> { match s { "stylized" => Some(Self::Stylized), "realistic" => Some(Self::Realistic), _ => None } }
    pub fn selected() -> Self { std::env::var("SAILOR_CHARACTER_STYLE").ok().and_then(|s| Self::parse(&s)).unwrap_or(Self::Stylized) }
    pub fn params(self) -> CharacterParams { match self { Self::Stylized => CharacterParams::STYLIZED, Self::Realistic => CharacterParams::REALISTIC } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HairStyle { SidePartBob, LongSidePart, HighPonytail, Cropped }

/// The full description of a character. Presets are just points in this space; `from_seed` samples anywhere in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterParams {
    /// 0 = feature-animation stylization, 1 = photoreal anatomy and micro-detail.
    pub realism: f32,
    pub head_width: f32, pub cranium: f32, pub jaw_width: f32, pub chin: f32, pub cheek: f32, pub cheekbone: f32,
    pub eye_radius: f32, pub eye_spacing: f32, pub eye_height: f32, pub eye_open: f32, pub eye_low: f32, pub eye_tilt: f32, pub iris: f32,
    pub nose_size: f32, pub nose_length: f32, pub bridge: f32,
    pub lip_width: f32, pub lip_full: f32, pub smile: f32, pub brow: f32, pub neck: f32,
    pub hair: HairStyle, pub hair_tone: f32, pub iris_tone: f32, pub skin_tone: f32, pub earrings: bool,
}
impl CharacterParams {
    /// Feature-animation girl: big cranium, low large eyes, button nose, soft cheeks, golden side-part bob.
    pub const STYLIZED: Self = Self { realism: 0.0, head_width: 1.0, cranium: 1.10, jaw_width: 0.80, chin: 0.72, cheek: 0.72, cheekbone: 0.15,
        eye_radius: 0.0262, eye_spacing: 0.0405, eye_height: 0.108, eye_open: 0.60, eye_low: 0.52, eye_tilt: 0.02, iris: 0.72,
        nose_size: 0.66, nose_length: 0.009, bridge: 0.25, lip_width: 0.0160, lip_full: 0.80, smile: 1.0, brow: 0.2, neck: 0.046,
        hair: HairStyle::LongSidePart, hair_tone: 0.12, iris_tone: 0.0, skin_tone: 0.05, earrings: false };
    /// Photoreal adult woman: anatomical proportions, defined brow/nose/lips/jaw, dark high ponytail, hoops.
    pub const REALISTIC: Self = Self { realism: 1.0, head_width: 1.03, cranium: 0.97, jaw_width: 0.92, chin: 1.1, cheek: 0.55, cheekbone: 0.8,
        eye_radius: 0.0135, eye_spacing: 0.0325, eye_height: 0.122, eye_open: 0.52, eye_low: 0.46, eye_tilt: 0.12, iris: 0.50,
        nose_size: 0.80, nose_length: 0.017, bridge: 0.9, lip_width: 0.0215, lip_full: 1.12, smile: 0.25, brow: 1.0, neck: 0.047,
        hair: HairStyle::HighPonytail, hair_tone: 0.92, iris_tone: 0.85, skin_tone: 0.26, earrings: true };
    /// Any character: a deterministic sample of the whole parameter space (realism, proportions, colouring, hair).
    pub fn from_seed(seed: u32) -> Self {
        let mut s = seed.wrapping_mul(747796405).wrapping_add(2891336453);
        let mut r = || { s ^= s << 13; s ^= s >> 17; s ^= s << 5; (s & 0xffff) as f32 / 65535.0 };
        let realism = r(); let a = Self::STYLIZED; let b = Self::REALISTIC; let m = |x: f32, y: f32, j: f32| x + (y - x) * realism + j;
        let mut p = Self { realism,
            head_width: m(a.head_width, b.head_width, (r() - 0.5) * 0.08), cranium: m(a.cranium, b.cranium, (r() - 0.5) * 0.06),
            jaw_width: m(a.jaw_width, b.jaw_width, (r() - 0.5) * 0.14), chin: m(a.chin, b.chin, (r() - 0.5) * 0.3), cheek: m(a.cheek, b.cheek, (r() - 0.5) * 0.4),
            cheekbone: m(a.cheekbone, b.cheekbone, (r() - 0.5) * 0.4), eye_radius: m(a.eye_radius, b.eye_radius, (r() - 0.5) * 0.002),
            eye_spacing: 0.0, eye_height: m(a.eye_height, b.eye_height, (r() - 0.5) * 0.006), eye_open: m(a.eye_open, b.eye_open, (r() - 0.5) * 0.1),
            eye_low: m(a.eye_low, b.eye_low, (r() - 0.5) * 0.08), eye_tilt: (r() - 0.4) * 0.25, iris: m(a.iris, b.iris, 0.0),
            nose_size: m(a.nose_size, b.nose_size, (r() - 0.5) * 0.3), nose_length: m(a.nose_length, b.nose_length, (r() - 0.5) * 0.006),
            bridge: m(a.bridge, b.bridge, (r() - 0.5) * 0.4), lip_width: m(a.lip_width, b.lip_width, (r() - 0.5) * 0.004),
            lip_full: m(a.lip_full, b.lip_full, (r() - 0.5) * 0.4), smile: r(), brow: m(a.brow, b.brow, (r() - 0.5) * 0.4), neck: m(a.neck, b.neck, 0.0),
            hair: [HairStyle::SidePartBob, HairStyle::LongSidePart, HairStyle::HighPonytail, HairStyle::Cropped][(r() * 3.999) as usize],
            hair_tone: r(), iris_tone: r(), skin_tone: r(), earrings: r() > 0.6 };
        p.eye_spacing = p.eye_radius * (1.55 + 0.15 * r());
        p
    }
    /// SAILOR_CHARACTER_SEED selects a generated character; otherwise the selected style preset.
    pub fn selected() -> Self {
        std::env::var("SAILOR_CHARACTER_SEED").ok().and_then(|s| s.parse().ok()).map(Self::from_seed).unwrap_or_else(|| CharacterStyle::selected().params())
    }
}

// ---------- SDF helpers ----------
fn ell(q: Vec3, r: Vec3) -> f32 { let k0 = (q / r).length(); let k1 = (q / (r * r)).length(); if k1 < 1e-9 { -r.min_element() } else { k0 * (k0 - 1.0) / k1 } }
fn capsule(q: Vec3, a: Vec3, b: Vec3, r: f32) -> f32 { let pa = q - a; let ba = b - a; let h = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0); (pa - ba * h).length() - r }
fn smax(a: f32, b: f32, k: f32) -> f32 { -smin(-a, -b, k) }
fn sstep(e0: f32, e1: f32, x: f32) -> f32 { let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn gauss(x: f32) -> f32 { (-x * x).exp() }

/// Sculpted head with derived feature anchors. All coordinates are head-local; the face looks down -Z.
/// Facial expression weights (FACS-style action units), each 0..1. Expressions change only the face's soft tissue: the
/// skeleton, eye globes, nose and every other identity landmark stay where `Head::new` put them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Expression { pub blink: f32, pub smile: f32, pub brow_raise: f32 }
impl Expression {
    pub const SHAPES: [&'static str; 3] = ["blink", "smile", "brow_raise"];
    /// Parses "blink=1,smile=0.5"; unknown names or non-numbers are errors, weights clamp to 0..1.
    pub fn parse(s: &str) -> Result<Self, String> {
        let mut e = Self::default();
        for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (k, v) = part.split_once('=').ok_or_else(|| format!("expected name=weight, got '{part}'"))?;
            let w: f32 = v.trim().parse().map_err(|_| format!("'{v}' is not a number"))?; let w = if w.is_finite() { w.clamp(0.0, 1.0) } else { 0.0 };
            match k.trim() { "blink" => e.blink = w, "smile" => e.smile = w, "brow_raise" => e.brow_raise = w, o => return Err(format!("unknown expression '{o}'")) }
        }
        Ok(e)
    }
    pub fn selected() -> Self { std::env::var("SAILOR_EXPRESSION").ok().and_then(|s| Self::parse(&s).ok()).unwrap_or_default() }
    pub fn weights(&self) -> [f32; 3] { [self.blink, self.smile, self.brow_raise] }
    pub fn single(k: usize) -> Self { let mut w = [0.0; 3]; w[k] = 1.0; Self { blink: w[0], smile: w[1], brow_raise: w[2] } }
    pub fn is_neutral(&self) -> bool { self.weights().iter().all(|w| *w == 0.0) }
}

pub struct Head { pub p: CharacterParams, pub eyes: [Vec3; 2], nose_y: f32, tip: Vec3, mouth_y: f32, mouth_z: f32, pub ears: [Vec3; 2], brow_lift: f32, crease_open: f32 }
impl Head {
    pub fn new(p: CharacterParams) -> Self {
        let mut h = Self { p, eyes: [Vec3::ZERO; 2], nose_y: 0.0, tip: Vec3::ZERO, mouth_y: 0.0, mouth_z: 0.0, ears: [Vec3::ZERO; 2], brow_lift: 0.0, crease_open: p.eye_open };
        let r = p.eye_radius;
        for (k, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            let x = s * p.eye_spacing; let z = h.front(x, p.eye_height);
            h.eyes[k] = Vec3::new(x, p.eye_height, z + r * (0.50 + 0.20 * p.realism));
            let y = p.eye_height - 0.012; let ex = h.side(y, 0.012);
            h.ears[k] = Vec3::new(s * (ex - 0.004), y, 0.012);
        }
        h.nose_y = p.eye_height - (0.036 + 0.009 * p.realism);
        h.tip = Vec3::new(0.0, h.nose_y + 0.003, h.front(0.0, h.nose_y) - p.nose_length);
        h.mouth_y = h.nose_y - (0.026 + 0.004 * p.realism);
        h.mouth_z = h.front(0.0, h.mouth_y);
        h
    }
    /// The same face with an expression applied: landmarks are taken from the neutral head, only soft tissue moves.
    pub fn posed(p: CharacterParams, e: Expression) -> Self {
        let mut h = Self::new(p);
        h.p.eye_open = p.eye_open + (-p.eye_low * 1.04 - p.eye_open) * e.blink;
        h.p.smile = p.smile + 1.6 * e.smile;
        h.brow_lift = e.brow_raise;
        h
    }
    fn cranium(&self) -> (Vec3, Vec3) {
        let p = &self.p; (Vec3::new(0.0, 0.150, 0.012), Vec3::new(0.090 * p.head_width * p.cranium, 0.100, 0.102 * p.cranium))
    }
    /// Skull, face mass, cheeks, jaw, chin and neck: the form every feature is placed on.
    fn base(&self, q: Vec3) -> f32 {
        let p = &self.p; let w = p.head_width; let (cc, cr) = self.cranium();
        let mut d = ell(q - cc, cr);
        d = smin(d, ell(q - Vec3::new(0.0, 0.088, -0.022), Vec3::new(0.071 * w * p.jaw_width.sqrt(), 0.085, 0.080)), 0.035);
        let x = q.x.abs();
        let side = Vec3::new(x, q.y, q.z);
        if p.realism > 0.05 { d = smin(d, ell(side - Vec3::new(0.054 * w * p.jaw_width, 0.044, 0.004), Vec3::new(0.022, 0.030, 0.040) * p.realism.sqrt()), 0.03 * (1.2 - p.realism * 0.5)); }
        d = smin(d, ell(side - Vec3::new(0.038 * w, 0.068, -0.046), Vec3::new(0.036, 0.034, 0.034) * (0.6 + 0.4 * p.cheek)), 0.04);
        if p.cheekbone > 0.0 { d = smin(d, ell(side - Vec3::new(0.052 * w, 0.098, -0.048), Vec3::new(0.026, 0.016, 0.026) * p.cheekbone.max(0.3)), 0.022 * p.cheekbone); }
        d = smin(d, ell(q - Vec3::new(0.0, 0.022 + 0.004 * (1.0 - p.chin), -0.062), Vec3::new((0.022 + 0.008 * (1.0 - p.realism)) * p.chin.max(0.5) * p.jaw_width, 0.021, 0.025)), 0.022);
        smin(d, capsule(q, Vec3::new(0.0, -0.16, 0.014), Vec3::new(0.0, 0.055, 0.022), p.neck), 0.03)
    }
    fn march(f: &impl Fn(Vec3) -> f32, from: Vec3, dir: Vec3, far: f32) -> f32 {
        let (mut t, mut prev) = (far, far);
        for _ in 0..400 { let d = f(from + dir * t); if d < 0.0 { break; } prev = t; t -= (d * 0.75).max(0.00025); if t <= 0.0 { t = 0.0; break; } }
        let (mut lo, mut hi) = (t, prev);
        for _ in 0..20 { let m = (lo + hi) * 0.5; if f(from + dir * m) < 0.0 { lo = m } else { hi = m } }
        (lo + hi) * 0.5
    }
    fn front(&self, x: f32, y: f32) -> f32 { let f = |q: Vec3| self.base(q); Vec3::new(x, y, 0.0).z - Self::march(&f, Vec3::new(x, y, 0.0), -Vec3::Z, 0.2) }
    fn side(&self, y: f32, z: f32) -> f32 { let f = |q: Vec3| self.base(q); Self::march(&f, Vec3::new(0.0, y, z), Vec3::X, 0.2) }
    /// Almond eye aperture in eye-local coordinates: negative inside the opening (in front of the eye centre).
    fn aperture(&self, k: usize, q: Vec3) -> f32 {
        let p = &self.p; let e = self.eyes[k]; let s = if k == 0 { -1.0 } else { 1.0 }; let r = p.eye_radius;
        let u = (q.x - e.x) * s; let v = q.y - e.y; let a = r * (0.96 - 0.04 * p.realism);
        let t = (u / a).clamp(-1.0, 1.0); let shape = (1.0 - t * t).max(0.0).powf(0.62);
        // Inner corner sits lower and the upper lid peaks slightly toward the inside on a realistic eye.
        let peak = 1.0 + 0.12 * p.realism * (-t - 0.2);
        let top = r * p.eye_open * shape * peak + p.eye_tilt * r * t * 0.5; let bottom = -r * p.eye_low * shape + p.eye_tilt * r * t * 0.5;
        smax(smax(v - top, bottom - v, 0.0012), smax(u.abs() - a, q.z - e.z, 0.0012), 0.0008)
    }
    fn lips(&self, q: Vec3) -> f32 {
        let p = &self.p; let lw = p.lip_width; let u = q.x / lw;
        let warp = Vec3::new(q.x, q.y - p.smile * 0.0045 * u * u, q.z);
        let lf = p.lip_full; let z = self.mouth_z;
        // Cupid's bow: two soft peaks either side of the philtrum on the upper lip.
        let bow = 0.0012 * p.realism * (gauss((q.x.abs() - 0.0055) / 0.004) - 0.6 * gauss(q.x / 0.002));
        let upper = ell(warp - Vec3::new(0.0, self.mouth_y + 0.0042 + bow, z + 0.0035), Vec3::new(lw, 0.0050 * lf, 0.0065 * lf));
        let lower = ell(warp - Vec3::new(0.0, self.mouth_y - 0.0058, z + 0.0050), Vec3::new(lw * 0.86, 0.0062 * lf, 0.0072 * lf));
        upper.min(lower)
    }
    /// The finished skin surface.
    pub fn sdf(&self, q: Vec3) -> f32 {
        let p = &self.p; let r = p.eye_radius; let mut d = self.base(q);
        let front = sstep(-0.02, -0.06, q.z);
        for k in 0..2 {
            let e = self.eyes[k]; let s = if k == 0 { -1.0 } else { 1.0 };
            if p.brow > 0.0 {
                let lift = Vec3::Y * r * 0.45 * self.brow_lift;
                let a = e + lift + Vec3::new(-s * r * 0.7, r * 1.25, -r * 0.35); let b = e + lift * 0.7 + Vec3::new(s * r * 1.25, r * 1.05, r * 0.3);
                d = smin(d, capsule(q, a, b, 0.0035 + 0.0035 * p.brow), 0.012);
            }
            // Orbital hollow, then the eyelid shell wrapping the globe, then the almond opening.
            if p.realism > 0.05 { d = smax(d, -ell(q - e - Vec3::new(0.0, 0.0, -r * 0.2), Vec3::new(r * 1.3, r * 1.1, r * 0.9)), 0.008 * p.realism); }
            // Thick upper lid that sits over the globe, thin lower lid.
            let lid = 0.0004 + 0.0022 * sstep(-r * 0.2, r * 0.6, q.y - e.y) + 0.0004 * (1.0 - p.realism) * sstep(0.0, r, q.y - e.y);
            d = smin(d, (q - e).length() - (r + lid), 0.0025);
            d = smax(d, -self.aperture(k, q), 0.0009);
            // Upper-lid crease and lower-lid tear-trough, as soft dips.
            let u = ((q.x - e.x) * s / r).clamp(-1.2, 1.2); let shape = (1.0 - u * u * 0.7).max(0.0);
            // The crease is anchored to the orbit, so it stays above the globe while the lid closes.
            let lid_top = e.y + r * self.crease_open * (1.0 - (u / 1.05).powi(2)).max(0.0).powf(0.62);
            d += front * shape * gauss((q.y - lid_top - r * (0.30 + 0.12 * p.realism)) / 0.0016) * 0.0011 * (0.5 + p.realism);
            d += front * shape * gauss((q.y - e.y + r * (p.eye_low + 0.45)) / 0.0035) * 0.0008 * p.realism;
        }
        // Nose: bridge, tip and alar wings.
        let ns = p.nose_size; let t = self.tip;
        let bridge_top = Vec3::new(0.0, p.eye_height + 0.004, self.front(0.0, p.eye_height) + 0.006 - 0.005 * p.bridge);
        let mut nose = capsule(q, bridge_top, t + Vec3::new(0.0, 0.006, 0.004), 0.0040 + 0.0020 * p.bridge);
        nose = smin(nose, (q - t).length() - 0.0100 * ns, 0.006);
        let side = Vec3::new(q.x.abs(), q.y, q.z);
        nose = smin(nose, ell(side - Vec3::new(0.0112 * ns, self.nose_y - 0.002, t.z + 0.008), Vec3::new(0.0068, 0.0060, 0.0070) * ns), 0.004);
        d = smin(d, nose, 0.008);
        for s in [-1.0f32, 1.0] { d += 0.0028 * gauss((q - Vec3::new(s * 0.0058 * ns, self.nose_y - 0.0065, t.z + 0.0085)).length() / (0.0032 * ns)); }
        // Lips, mouth line, philtrum, corners and the chin-lip fold.
        d = smin(d, self.lips(q), 0.0045);
        let lw = p.lip_width; let u = q.x / lw; let line = self.mouth_y + p.smile * 0.0045 * u * u - 0.0006;
        let mask = sstep(1.12, 0.85, u.abs());
        d += front * mask * gauss((q.y - line) / 0.0009) * 0.0026;
        d += front * gauss(q.x / 0.0032) * gauss((q.y - (self.mouth_y + 0.0145)) / 0.0065) * 0.0012;
        for s in [-1.0f32, 1.0] { d += front * gauss((q - Vec3::new(s * lw * 1.04, line + 0.0012, self.mouth_z + 0.004)).length() / 0.0028) * 0.0016; }
        d += front * gauss(q.x / 0.014) * gauss((q.y - (self.mouth_y - 0.0165)) / 0.0035) * 0.0014 * (0.4 + p.realism);
        d
    }
    fn normal(f: &impl Fn(Vec3) -> f32, q: Vec3) -> Vec3 {
        let e = 0.00035;
        Vec3::new(f(q + Vec3::X * e) - f(q - Vec3::X * e), f(q + Vec3::Y * e) - f(q - Vec3::Y * e), f(q + Vec3::Z * e) - f(q - Vec3::Z * e)).normalize_or(Vec3::Y)
    }
    /// Point on the skin seen from the sampling centre toward a target, nudged out along its normal.
    fn on_skin(&self, target: Vec3, lift: f32) -> Vec3 {
        // Front-facing features project straight back onto the face; side features (temples) radially.
        let f = |q: Vec3| self.sdf(q);
        let (from, dir) = if target.x.abs() < 0.08 { (Vec3::new(target.x, target.y, 0.0), -Vec3::Z) } else { (CENTRE, (target - CENTRE).normalize()) };
        let p = from + dir * Self::march(&f, from, dir, 0.3); p + Self::normal(&f, p) * lift
    }
    fn hair_part(&self) -> Vec3 { Vec3::new(0.026, 0.25, -0.012) }
    /// Sculpted hair mass (outer surface) for the selected hair style.
    fn hair_mass(&self, q: Vec3) -> f32 {
        let p = &self.p; let (cc, cr) = self.cranium(); let w = p.head_width;
        match p.hair {
            HairStyle::SidePartBob | HairStyle::LongSidePart => {
                let long = p.hair == HairStyle::LongSidePart;
                let mut m = ell(q - cc - Vec3::new(0.0, 0.006, 0.006), cr + Vec3::new(0.017, 0.016, 0.014));
                for s in [-1.0f32, 1.0] { m = smin(m, ell(q - Vec3::new(s * 0.080 * w, 0.090, 0.012), Vec3::new(0.030, 0.105, 0.088)), 0.035); }
                m = smin(m, ell(q - Vec3::new(0.0, 0.085, 0.048), Vec3::new(0.090, 0.12, 0.072)), 0.035);
                if long {
                    // Long side drapes that fall past the jaw to the shoulders, thinning toward the ends.
                    for s in [-1.0f32, 1.0] { let th = 1.0 - 0.35 * sstep(0.05, -0.12, q.y);
                        m = smin(m, ell(q - Vec3::new(s * 0.074 * w, -0.005, 0.020), Vec3::new(0.024 * th, 0.15, 0.070 * th)), 0.03); }
                    m = smin(m, ell(q - Vec3::new(0.0, 0.0, 0.060), Vec3::new(0.085, 0.16, 0.050)), 0.03);
                }
                // Ends: a soft blunt cut that flips slightly outward (bob), or tapered, uneven clumped tips (long).
                let bottom = if long { -0.125 + 0.018 * (q.x * 140.0 + 0.8 * (q.z * 90.0).sin()).sin() + 0.012 * (q.x * 61.0).cos() }
                    else { -0.022 + 0.012 * gauss(q.x / 0.05) * sstep(0.0, -0.06, q.z) };
                m = smax(m, bottom - q.y, 0.02);
                // Face window: swept side-part bangs fall low across one side of the forehead.
                let hl = 0.192 - 0.052 * sstep(0.050, -0.080, q.x) + 0.003 * (q.x * 60.0).sin();
                let fw = 0.071 * w;
                let oval = (Vec3::new(q.x / fw, (q.y - 0.075) / 0.16, 0.0).length() - 1.0) * fw;
                let window = smax(smax(oval, q.y - hl, 0.012), q.z - 0.005, 0.012);
                // Hair thins to nothing at the hairline: a sloped edge instead of a wall the samples would stair-step.
                let full = sstep(-0.012, 0.026, window);
                m = smax(m, self.sdf(q) + 0.0045 - (0.030 + 0.009) * full, 0.004);
                // Part line and strand clumps radiating from it.
                let part = self.hair_part();
                m += 0.0035 * gauss((q.x - part.x) / 0.0028) * sstep(0.215, 0.235, q.y) * sstep(0.04, -0.02, q.z);
                let az = (q.x - part.x).atan2(q.z - part.z);
                // Broad soft clumps; finer strands are shading, not geometry the samples would alias.
                let fade = sstep(0.01, 0.05, (q - part).length());
                let freq = if long { 38.0 } else { 24.0 };
                let c = 0.5 + 0.5 * (az * freq + 2.0 * (az * 5.0).sin()).cos();
                m - (if long { 0.0013 } else { 0.0032 }) * (if long { c } else { c * c }) * fade * full
            }
            HairStyle::HighPonytail | HairStyle::Cropped => {
                let lift = if p.hair == HairStyle::Cropped { 0.012 } else { 0.0075 };
                let mut m = ell(q - cc - Vec3::new(0.0, 0.004, 0.004), cr + Vec3::new(lift, lift + 0.003, lift + 0.002));
                let lower = 0.140 + (0.035 - 0.140) * sstep(-0.035, 0.055, q.z);
                m = smax(m, self.sdf(q) + 0.0045 - (0.03 + 0.009) * sstep(0.0, 0.012, q.y - lower), 0.002);
                let hl = 0.188 + 0.022 * (q.x / 0.065).powi(2) - 0.005 * gauss(q.x / 0.012);
                let window = smax(smax(q.x.abs() - 0.066 * w, q.y - hl, 0.014), q.z + 0.02, 0.012);
                m = smax(m, self.sdf(q) + 0.0045 - (0.03 + 0.009) * sstep(-0.014, 0.004, window), 0.002);
                let root = self.ponytail_root(); let axis = (root - CENTRE).normalize();
                let b1 = axis.cross(Vec3::X).normalize(); let b2 = axis.cross(b1);
                let v = q - root; let az = v.dot(b1).atan2(v.dot(b2));
                let c = 0.5 + 0.5 * (az * 70.0 + 1.5 * (az * 9.0).sin()).cos();
                m - 0.0005 * c * c
            }
        }
    }
    fn ponytail_root(&self) -> Vec3 { Vec3::new(0.0, 0.228, 0.088) }
    fn hair_flow(&self, q: Vec3, n: Vec3) -> Vec3 {
        let d = match self.p.hair { HairStyle::SidePartBob | HairStyle::LongSidePart => q - self.hair_part(), _ => self.ponytail_root() - q };
        let t = d - n * d.dot(n); t.normalize_or(n.any_orthonormal_vector())
    }
}

#[derive(Default)]
pub struct Assembly { pub vertices: Vec<Vertex>, pub indices: Vec<u32>, pigment: f32 }
impl Assembly {
    fn vertex(&mut self, p: Vec3, region: f32, mark: f32, joint: u32) -> u32 {
        let mut v = vert(p, Vec3::Y, [region, mark]); v.joints[0] = joint; v.tangent[3] = self.pigment;
        self.vertices.push(v); (self.vertices.len() - 1) as u32
    }
    fn tri(&mut self, a: u32, b: u32, c: u32) { self.indices.extend([a, b, c]); }
    /// Closed latitude grid from precomputed points: unique poles, periodic rings, no duplicate seam vertices.
    fn grid(&mut self, pts: &[Vec3], rings: u32, sides: u32, region: f32, mark: f32, joint: u32) -> u32 {
        let first = self.vertices.len() as u32;
        for p in pts { self.vertex(*p, region, mark, joint); }
        let end = first + pts.len() as u32 - 1;
        for x in 0..sides { self.tri(first, first + 1 + x, first + 1 + (x + 1) % sides); }
        for y in 0..rings - 2 { for x in 0..sides {
            let a = first + 1 + y * sides + x; let b = first + 1 + y * sides + (x + 1) % sides;
            self.tri(a, a + sides, b); self.tri(b, a + sides, b + sides);
        } }
        let last = end - sides;
        for x in 0..sides { self.tri(last + x, end, last + (x + 1) % sides); }
        first
    }
    fn sphere(&mut self, surface: impl Fn(f32, f32) -> Vec3, rings: u32, sides: u32, region: f32, mark: f32, joint: u32) {
        let mut pts = vec![surface(0.0, 0.0)];
        for y in 1..rings { for x in 0..sides { pts.push(surface(PI * y as f32 / rings as f32, TAU * x as f32 / sides as f32)); } }
        pts.push(surface(PI, 0.0));
        self.grid(&pts, rings, sides, region, mark, joint);
    }
    fn ellipsoid(&mut self, c: Vec3, r: Vec3, region: f32, mark: f32, joint: u32) {
        self.sphere(|p, a| c + r * Vec3::new(p.sin() * a.sin(), p.cos(), p.sin() * a.cos()), 32, 48, region, mark, joint);
    }
    /// Sealed swept oval spline. Frame is parallel transported to avoid twist discontinuities.
    fn lock(&mut self, curve: impl Fn(f32) -> Vec3, width: f32, depth: f32, region: f32, joint: u32, steps: u32) {
        self.lock_taper(curve, width, depth, region, joint, steps, |t| (1.0 - t).powf(0.45) * 0.9 + 0.10);
    }
    fn lock_taper(&mut self, curve: impl Fn(f32) -> Vec3, width: f32, depth: f32, region: f32, joint: u32, steps: u32, taper: impl Fn(f32) -> f32) {
        let sides = 12; let start = self.vertices.len() as u32;
        let mut axis = Vec3::X;
        for k in 0..=steps {
            let t = k as f32 / steps as f32; let p = curve(t);
            let tangent = (curve((t + 0.001).min(1.0)) - curve((t - 0.001).max(0.0))).normalize_or(Vec3::Y);
            axis = (axis - tangent * axis.dot(tangent)).normalize_or(tangent.any_orthonormal_vector());
            let bitangent = tangent.cross(axis).normalize(); let tp = taper(t);
            for x in 0..sides { let a = TAU * x as f32 / sides as f32;
                let id = self.vertex(p + (axis * width * a.cos() + bitangent * depth * a.sin()) * tp, region, 0.0, joint);
                let w = self.pigment; self.vertices[id as usize].tangent = tangent.extend(w).into();
            }
        }
        let a = self.vertex(curve(0.0), region, 0.0, joint); let b = self.vertex(curve(1.0), region, 0.0, joint);
        for k in 0..steps { for x in 0..sides {
            let i = start + k * sides + x; let j = start + k * sides + (x + 1) % sides;
            self.tri(i, j, i + sides); self.tri(j, j + sides, i + sides);
        } }
        for x in 0..sides { self.tri(a, start + (x + 1) % sides, start + x); self.tri(b, start + steps * sides + x, start + steps * sides + (x + 1) % sides); }
    }
    fn finish(mut self) -> Self {
        // Fix each component's orientation using signed volume, then derive smooth area-weighted normals.
        let mut parent: Vec<usize> = (0..self.vertices.len()).collect();
        fn root(p: &mut [usize], mut x: usize) -> usize { while p[x] != x { p[x] = p[p[x]]; x = p[x]; } x }
        for t in self.indices.chunks_exact(3) { let a = root(&mut parent, t[0] as usize); for &b in &t[1..] { let b = root(&mut parent, b as usize); parent[b] = a; } }
        let mut volume = vec![0.0f64; self.vertices.len()];
        for t in self.indices.chunks_exact(3) { let r = root(&mut parent, t[0] as usize); let p = |i: u32| Vec3::from(self.vertices[i as usize].pos); volume[r] += p(t[0]).dot(p(t[1]).cross(p(t[2]))) as f64; }
        let mut normals = vec![Vec3::ZERO; self.vertices.len()];
        for t in self.indices.chunks_exact_mut(3) {
            if volume[root(&mut parent, t[0] as usize)] < 0.0 { t.swap(1, 2); }
            let p = |i: u32| Vec3::from(self.vertices[i as usize].pos);
            let n = (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]));
            for &i in t.iter() { normals[i as usize] += n; }
        }
        for (v, n) in self.vertices.iter_mut().zip(normals) { v.normal = n.normalize_or(Vec3::Y).into(); }
        self
    }
}

/// Samples a closed star-shaped implicit surface around CENTRE in parallel: positions plus analytic SDF normals.
fn star_surface(f: &(impl Fn(Vec3) -> f32 + Sync), rings: u32, sides: u32) -> (Vec<Vec3>, Vec<Vec3>) {
    let mut dirs = vec![Vec3::Y];
    for y in 1..rings { let th = PI * y as f32 / rings as f32; for x in 0..sides { let ph = TAU * x as f32 / sides as f32;
        dirs.push(Vec3::new(th.sin() * ph.sin(), th.cos(), th.sin() * ph.cos())); } }
    dirs.push(-Vec3::Y);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 16);
    let chunk = dirs.len().div_ceil(threads);
    let mut out = vec![(Vec3::ZERO, Vec3::ZERO); dirs.len()];
    std::thread::scope(|s| {
        for (ds, os) in dirs.chunks(chunk).zip(out.chunks_mut(chunk)) {
            s.spawn(move || for (d, o) in ds.iter().zip(os.iter_mut()) {
                let p = CENTRE + *d * Head::march(f, CENTRE, *d, 0.34); *o = (p, Head::normal(f, p));
            });
        }
    });
    out.into_iter().unzip()
}

fn bezier(a: Vec3, b: Vec3, c: Vec3, d: Vec3, t: f32) -> Vec3 { let u = 1.0 - t; a*u*u*u + b*3.0*u*u*t + c*3.0*u*t*t + d*t*t*t }
pub fn head_origin(rig: &Rig) -> Vec3 { rig.bind_world[2].w_axis.truncate() - Vec3::Y * 0.09 }
/// Head-to-body proportion: feature-animation characters carry a larger head on a shorter neck. Applied as one uniform
/// transform about the chin to every head part (skin, eyes, hair, brows, ears), so landmarks keep their relations.
pub fn head_scale(p: &CharacterParams) -> (f32, f32) { (1.0 + 0.16 * (1.0 - p.realism), 0.030 * (1.0 - p.realism)) }
pub fn head_transform(p: &CharacterParams, o: Vec3) -> impl Fn(Vec3) -> Vec3 {
    let (s, drop) = head_scale(p); let pivot = o + Vec3::Y * 0.02;
    move |w: Vec3| pivot + (w - pivot) * s - Vec3::Y * drop
}
fn transform_from(a: &mut Assembly, first: usize, f: &impl Fn(Vec3) -> Vec3) { for v in &mut a.vertices[first..] { v.pos = f(Vec3::from(v.pos)).into(); } }

/// Layered optical eye: sclera globe, iris lens following the globe, pupil cap, cornea dome (glass pass).
fn eyes(out: &mut Assembly, glass: &mut Assembly, o: Vec3, h: &Head) {
    let p = &h.p; let r = p.eye_radius;
    let cap = |c: Vec3, outer: f32, inner: f32, amax: f32| move |th: f32, ph: f32| {
        let (a, rad) = if th <= PI * 0.5 { (th / (PI * 0.5) * amax, outer) } else { ((PI - th) / (PI * 0.5) * amax, inner) };
        c + Vec3::new(a.sin() * ph.cos(), a.sin() * ph.sin(), -a.cos()) * rad
    };
    for k in 0..2 {
        let e = o + h.eyes[k];
        out.pigment = 0.0; out.sphere(|th, ph| e + Vec3::new(th.sin() * ph.sin(), th.cos(), th.sin() * ph.cos()) * r, 40, 64, SCLERA, -0.4, 2);
        let ai = p.iris.asin(); let ap = (p.iris * (0.40 - 0.06 * (1.0 - p.realism))).asin();
        out.pigment = p.iris_tone;
        let first = out.vertices.len();
        out.sphere(cap(e, r + 0.00030, r - 0.0012, ai), 24, 64, IRIS, -1.0, 2);
        // Radial iris coordinate for the shader: uv.y = -1 - radius/iris radius.
        for v in &mut out.vertices[first..] { let d = (Vec3::from(v.pos) - e).normalize(); v.uv[1] = -1.0 - (d.z.clamp(-1.0, 1.0).acos() / ai).min(0.999); }
        out.sphere(cap(e, r + 0.00032, r - 0.0004, ap), 12, 48, PUPIL, -1.0, 2);
        glass.pigment = 0.0;
        // Cornea: a bulge over the iris that blends into the sclera at the limbus, so it has no visible rim.
        let ac = ai * 1.35;
        glass.sphere(move |th: f32, ph: f32| { let outer = th <= PI * 0.5;
            let a = if outer { th / (PI * 0.5) * ac } else { (PI - th) / (PI * 0.5) * ac };
            let rad = if outer { r + 0.00012 + 0.0014 * (1.0 - (a / ai).powi(2)).max(0.0).powf(0.8) } else { r - 0.0002 };
            e + Vec3::new(a.sin() * ph.cos(), a.sin() * ph.sin(), -a.cos()) * rad }, 24, 64, CORNEA, 0.0, 2);
        // Upper lash line (liner) and lashes along the true aperture edge on the lid shell.
        let s = if k == 0 { -1.0 } else { 1.0 }; let lr = r + 0.0021;
        let edge = |t: f32, upper: bool| {
            let a = r * (0.96 - 0.04 * p.realism); let u = (t * 2.0 - 1.0) * a * 0.97; let tt = u / a; let shape = (1.0 - tt * tt).max(0.0).powf(0.62);
            let peak = 1.0 + 0.12 * p.realism * (-tt - 0.2);
            let v = if upper { r * p.eye_open * shape * peak } else { -r * p.eye_low * shape } + p.eye_tilt * r * tt * 0.5;
            let lift = if upper { 0.0004 } else { -0.0004 };
            let start = e + Vec3::new(u * s, v + lift, -lr - 0.03);
            // First skin hit marching back toward the face from in front of the eye: the real lid margin.
            let mut t = 0.0; while t < 0.06 && h.sdf(start - o + Vec3::Z * t) > 0.0 { t += 0.0002; }
            start + Vec3::Z * (t - 0.0003)
        };
        out.pigment = 1.0;
        let st = 1.0 - p.realism;
        out.lock_taper(|t| edge(t, true) + Vec3::new(0.0, 0.0004 + 0.0006 * st, -0.0002 - 0.0004 * st), 0.0009 + 0.0016 * st, 0.0006 + 0.0006 * st, -1.0, 2, 48,
            |t| 0.30 + 0.70 * (PI * t.powf(0.8)).sin().max(0.0).sqrt());
        if st > 0.5 {
            // Feature-animation lash mass: thickest toward the outer corner, sweeping out and up into a wing.
            let w0 = edge(0.93, true);
            out.lock_taper(|t| w0 + Vec3::new(s * r * 0.50 * t, r * (0.10 * t + 0.16 * t * t), -0.0010 * t), 0.0016 * st, 0.0009 * st, -1.0, 2, 24, |t| (1.0 - t).powf(0.7) * 0.9 + 0.08);
        }
        let n_lash = if p.realism > 0.5 { 22 } else { 0 };
        for i in 0..n_lash {
            let f = i as f32 / (n_lash - 1) as f32; let t = if p.realism > 0.5 { 0.08 + 0.86 * f } else { 0.38 + 0.58 * f }; let root = edge(t, true);
            let out_dir = (-Vec3::Z + Vec3::Y * (0.45 - 0.1 * p.realism) + Vec3::X * s * (t - 0.4) * 0.9).normalize(); let lat = Vec3::ZERO;
            let len = (0.0045 + 0.0030 * (1.0 - p.realism)) * (0.6 + 0.4 * (PI * t).sin());
            let wid = if p.realism > 0.5 { 0.00028 } else { 0.00075 };
            out.lock(|u| root + (out_dir + lat) * len * u + Vec3::Y * len * 0.9 * u * u - Vec3::Z * len * 0.2 * u * u, wid, wid * 0.8, -1.0, 2, 8);
        }
        if p.realism > 0.5 { for i in 0..14 { let t = 0.2 + 0.7 * i as f32 / 13.0; let root = edge(t, false);
            out.lock(|u| root + Vec3::new(0.0, -0.0022 * u, -0.0012 * u), 0.00012, 0.0001, -1.0, 2, 4); } }
        // Eyebrow: a fan of strands following the brow ridge arch.
        out.pigment = (p.hair_tone + 0.18 + 0.08 * (1.0 - p.realism)).min(1.0);
        let strands = if p.realism > 0.5 { 26 } else { 12 };
        for i in 0..strands {
            let f = i as f32 / (strands - 1) as f32; let jitter = ((i as f32 * 12.9898).sin() * 43758.5).fract() - 0.5;
            let arch = |t: f32| { let x = h.eyes[k].x + s * (-r * 0.85 + t * r * 2.25); let y = h.eyes[k].y + r * (1.55 + 0.35 * (PI * t * 0.85).sin() + 0.45 * h.brow_lift * (1.0 - 0.3 * t)) + 0.0016 * (f - 0.5) * (1.0 + p.brow);
                o + h.on_skin(Vec3::new(x, y, h.eyes[k].z - 0.05), 0.0005) };
            let (t0, t1) = (f * 0.25 + 0.0 + jitter * 0.05, 0.75 + f * 0.25);
            if p.realism < 0.5 {
                // Feature-animation brow: one soft painted mass, full at the head and tapering to a fine tail.
                if i == 0 { out.lock_taper(|t| arch(0.02 + 0.96 * t), 0.0040 + 0.0012 * p.brow, 0.0011, -1.0, 2, 48, |t| (1.0 - t).powf(0.6) * 0.85 + 0.15 * (1.0 - t) + 0.08); }
                continue;
            }
            let w = (0.0009 + 0.0006 * p.brow) * 0.45;
            out.lock(|t| arch(t0 + (t1 - t0) * t), w, w * 0.5, -1.0, 2, 24);
        }
    }
}

fn hair(out: &mut Assembly, o: Vec3, h: &Head) {
    let p = &h.p;
    out.pigment = p.hair_tone;
    if p.hair == HairStyle::HighPonytail {
        let root = o + h.ponytail_root();
        for k in 0..11 {
            let a = k as f32 * 2.399; let off = Vec3::new(a.sin() * 0.008, a.cos() * 0.006, 0.0);
            let swing = ((k as f32 * 1.7).sin()) * 0.010;
            out.lock_taper(|t| bezier(root + off, root + off * 1.6 + Vec3::new(0.0, 0.045, 0.040), root + Vec3::new(swing, -0.040, 0.115), root + Vec3::new(swing * 2.0, -0.215, 0.070), t),
                0.0085, 0.0065, -1.0, 2, 48, |t| 0.55 + 0.45 * (1.0 - t).powf(0.7) + 0.25 * (PI * t * 1.2).sin().max(0.0));
        }
        out.pigment = 1.0;
        out.lock_taper(|t| { let a = TAU * t; root + Vec3::new(a.cos() * 0.014, a.sin() * 0.012, 0.004) }, 0.0035, 0.0045, -1.0, 2, 48, |_| 1.0);
        out.pigment = p.hair_tone;
        // Loose baby hairs and flyaways at the temples.
        for (k, s) in [-1.0f32, 1.0, -1.0, 1.0].into_iter().enumerate() {
            let a = o + h.on_skin(Vec3::new(s * 0.060, 0.170 + k as f32 * 0.006, -0.06), 0.002);
            out.lock(|t| a + Vec3::new(s * 0.004 * t, -0.020 * t, -0.004 * t * t), 0.00025, 0.0002, -1.0, 2, 12);
        }
    }
    if p.earrings { for k in 0..2 { let s = if k == 0 { -1.0 } else { 1.0 }; let c = o + h.ears[k] + Vec3::new(s * 0.008, -0.040, -0.002);
        out.pigment = 0.0; out.lock_taper(|t| { let a = TAU * t; c + Vec3::new(0.0, a.cos() * 0.016, a.sin() * 0.016) }, 0.0011, 0.0011, TRIM, 2, 64, |_| 1.0); } }
}

fn garments(out: &mut Assembly, rig: &Rig) {
    let j = |i: usize| rig.bind_world[i].w_axis.truncate(); let chest = j(1); let hip = j(0);
    out.pigment = 0.0;
    for s in [-1.0, 1.0] {
        let a = chest + Vec3::new(s*0.034, 0.064, -0.052); let b = chest + Vec3::new(s*0.079, -0.022, -0.126);
        out.lock(|t| a.lerp(b,t) + Vec3::new(0.0, 0.006*(PI*t).sin(), -0.008*(PI*t).sin()), 0.014, 0.004, 1.0, 1, 24);
        out.lock(|t| a.lerp(b,t) - Vec3::Z*0.006, 0.0011, 0.0008, TRIM, 1, 24);
        for k in 0..16 { let p = a.lerp(b, k as f32/16.0) - Vec3::Z*0.007;
            out.lock(|t| p + Vec3::new(s*0.003*(t-0.5), 0.0, -0.0005), 0.0004, 0.0003, TRIM, 1, 3); }
    }
    for k in 0..4 { out.ellipsoid(chest + Vec3::new(0.0, -0.07-k as f32*0.035, -0.152), Vec3::new(0.003, 0.003, 0.0018), TRIM, 0.0, 1); }
    for (el, sh) in [(4,3),(7,6)] { let a = j(el); let axis = (a-j(sh)).normalize(); let x = Vec3::Z; let z = axis.cross(x).normalize();
        out.lock(|t| a + (x*(TAU*t).cos()+z*(TAU*t).sin())*0.048, 0.0016, 0.0014, TRIM, sh as u32, 64); }
    out.lock(|t| hip + Vec3::new((TAU*t).sin()*0.174, 0.085, (TAU*t).cos()*0.133), 0.0018, 0.0013, TRIM, 0, 64);
    for s in [-1.0, 1.0] { out.lock(|t| hip + Vec3::new(s*(0.082+t*0.025), 0.058-t*0.08, -0.128+t*0.010), 0.0009, 0.0007, TRIM, 0, 20); }
}

pub fn cornea_for(p: &CharacterParams) -> Assembly {
    let rig = Rig::humanoid(); let h = Head::new(*p); let mut unused = Assembly::default(); let mut glass = Assembly::default();
    let o = head_origin(&rig); eyes(&mut unused, &mut glass, o, &h); transform_from(&mut glass, 0, &head_transform(p, o)); glass.finish()
}
/// Shader eye height, eye spacing and realism, derived from the same bind skeleton as the geometry.
pub fn eye_parameters_for(p: &CharacterParams) -> [f32; 3] {
    let o = head_origin(&Rig::humanoid()); let (s, _) = head_scale(p);
    [head_transform(p, o)(o + Vec3::Y * p.eye_height).y, p.eye_spacing * s, p.realism]
}

/// Facial blendshapes for one character: the neutral skin surface plus, for every `Expression::SHAPES` entry, a per-vertex
/// offset. All shapes share the neutral vertex order (same sampling directions), so they blend linearly and export as
/// morph targets on the head mesh.
pub fn face_blendshapes(p: &CharacterParams) -> (Vec<Vec3>, Vec<(&'static str, Vec<Vec3>)>) {
    face_blendshapes_at(p, HEAD_RINGS, HEAD_SIDES)
}
fn face_blendshapes_at(p: &CharacterParams, rings: u32, sides: u32) -> (Vec<Vec3>, Vec<(&'static str, Vec<Vec3>)>) {
    let n = Head::new(*p); let (base, _) = star_surface(&|q: Vec3| n.sdf(q), rings, sides);
    let shapes = Expression::SHAPES.iter().enumerate().map(|(k, name)| {
        let h = Head::posed(*p, Expression::single(k)); let (pts, _) = star_surface(&|q: Vec3| h.sdf(q), rings, sides);
        (*name, pts.iter().zip(&base).map(|(a, b)| { let d = *a - *b; if d.length() < 2e-5 { Vec3::ZERO } else { d } }).collect())
    }).collect();
    (base, shapes)
}

const HEAD_RINGS: u32 = 420; const HEAD_SIDES: u32 = 512; const HAIR_RINGS: u32 = 360; const HAIR_SIDES: u32 = 512;
#[cfg(test)]
fn generate(style: CharacterStyle) -> (Assembly, Assembly) { generate_params(&style.params()) }
pub fn generate_params(p: &CharacterParams) -> (Assembly, Assembly) {
    generate_posed(p, Expression::selected())
}
/// A character wearing an expression. Skin is the neutral surface plus weighted blendshapes; lashes and brows follow the
/// posed lids and brow, so the same identity is kept across every expression.
pub fn generate_posed(p: &CharacterParams, expr: Expression) -> (Assembly, Assembly) {
    let rig = Rig::humanoid(); let o = head_origin(&rig); let h = Head::posed(*p, expr);
    let (v, i) = crate::mesh_gen::body_mesh();
    let mut out = Assembly { vertices: v, indices: i, pigment: 0.0 }; let mut glass = Assembly::default();
    for v in &mut out.vertices { v.tangent[3] = if v.uv[0] == 0.0 { p.skin_tone } else { 0.0 }; }
    // Skin: sculpted SDF head sampled as a continuous surface with analytic normals.
    let neutral = Head::new(*p); let skin = |q: Vec3| neutral.sdf(q);
    let (mut pts, mut nrm) = star_surface(&skin, HEAD_RINGS, HEAD_SIDES);
    if !expr.is_neutral() {
        let (_, shapes) = face_blendshapes(p);
        for ((_, d), w) in shapes.iter().zip(expr.weights()) { if w > 0.0 { for (q, d) in pts.iter_mut().zip(d) { *q += *d * w; } } }
        let posed = |q: Vec3| h.sdf(q); nrm = pts.iter().map(|q| Head::normal(&posed, *q)).collect();
    }
    out.pigment = p.skin_tone;
    let head_start = out.vertices.len();
    let world: Vec<Vec3> = pts.iter().map(|q| o + *q).collect();
    let head_first = out.grid(&world, HEAD_RINGS, HEAD_SIDES, 0.0, 0.0, 2) as usize;
    let mut fixed: Vec<(usize, Vec3)> = nrm.iter().enumerate().map(|(k, n)| (head_first + k, *n)).collect();
    for (k, q) in pts.iter().enumerate() { let v = &mut out.vertices[head_first + k];
        if q.y < 0.0 { let blend = ((q.y + 0.13) / 0.13).clamp(0.0, 1.0); v.joints = [2, 1, 0, 0]; v.weights = [blend, 1.0 - blend, 0.0, 0.0]; }
        // Vermilion: the lips' cross-section seen from the front, so the colour border is crisp and follows the lip shape.
        let l = h.lips(Vec3::new(q.x, q.y, h.mouth_z + 0.0045)); if q.z < -0.03 { v.uv[1] = 0.6 * sstep(0.0009, -0.0007, l); }
    }
    // Hair mass: outer sculpted surface, falling back just inside the skin where there is no hair.
    let hair_sdf = |q: Vec3| h.hair_mass(q).min(h.sdf(q) + 0.0045);
    let (hp, hn) = star_surface(&hair_sdf, HAIR_RINGS, HAIR_SIDES);
    out.pigment = p.hair_tone;
    let hw: Vec<Vec3> = hp.iter().map(|q| o + *q).collect();
    let hair_first = out.grid(&hw, HAIR_RINGS, HAIR_SIDES, -1.0, 0.0, 2) as usize;
    for (k, (q, n)) in hp.iter().zip(&hn).enumerate() {
        fixed.push((hair_first + k, *n)); let t = h.hair_flow(*q, *n);
        out.vertices[hair_first + k].tangent = t.extend(p.hair_tone).into();
    }
    // Ears.
    out.pigment = p.skin_tone;
    for k in 0..2 { let s = if k == 0 { -1.0 } else { 1.0 }; let e = o + h.ears[k];
        out.ellipsoid(e + Vec3::new(s * 0.004, 0.0, 0.0), Vec3::new(0.010, 0.027 - 0.003 * p.realism, 0.019), 0.0, 0.0, 2);
        out.ellipsoid(e + Vec3::new(s * 0.0125, 0.0, -0.003), Vec3::new(0.0035, 0.017, 0.0024), 0.0, 0.28, 2); }
    // Sealed mouth line tube sitting in the carved crease.
    let lw = p.lip_width;
    out.pigment = p.skin_tone;
    out.lock_taper(|t| { let x = (t - 0.5) * 2.0 * lw * 0.98; let y = h.mouth_y + p.smile * 0.0045 * (x / lw).powi(2) - 0.0006;
        o + h.on_skin(Vec3::new(x, y, h.mouth_z - 0.02), -0.0002) }, 0.00075, 0.0006, MOUTH, 2, 64, |t| 0.4 + 0.6 * (PI * t).sin().max(0.0).sqrt());
    eyes(&mut out, &mut glass, o, &h); hair(&mut out, o, &h);
    transform_from(&mut out, head_start, &head_transform(p, o)); garments(&mut out, &rig);
    let mut out = out.finish();
    for (k, n) in fixed { out.vertices[k].normal = n.into(); }
    (out, glass.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn stylized_heads_are_larger_and_realistic_heads_keep_true_proportion() {
        let o = Vec3::new(0.0, 1.6, 0.0);
        let (s, d) = head_scale(&CharacterParams::STYLIZED); assert!(s > 1.1 && d > 0.0);
        let real = head_transform(&CharacterParams::REALISTIC, o); let top = o + Vec3::Y * 0.25; assert!(real(top).distance(top) < 1e-6);
        let sty = head_transform(&CharacterParams::STYLIZED, o); assert!(sty(top).y - sty(o).y > 0.25 * 1.1);
    }
    fn manifold(a: &Assembly) {
        use std::collections::HashMap;
        let mut edges = HashMap::new();
        for t in a.indices.chunks_exact(3) { let p = |i: u32| Vec3::from(a.vertices[i as usize].pos);
            assert!((p(t[1])-p(t[0])).cross(p(t[2])-p(t[0])).length_squared() > 1e-24, "no collapsed triangles");
            for k in 0..3 { let (x,y)=(t[k],t[(k+1)%3]); let e=edges.entry((x.min(y),x.max(y))).or_insert((0,0i32)); e.0+=1; e.1+=if x<y {1} else {-1}; }
        }
        assert!(edges.values().all(|&(n,w)| n==2 && w==0), "every component is sealed and consistently wound");
        for v in &a.vertices { assert!(v.pos.iter().chain(&v.normal).all(|x|x.is_finite())); assert!((Vec3::from(v.normal).length()-1.0).abs()<1e-3); assert!((v.weights.iter().sum::<f32>()-1.0).abs()<1e-5); }
    }
    #[test] fn both_character_styles_have_sealed_face_eyes_hair_and_garments() {
        for style in [CharacterStyle::Stylized,CharacterStyle::Realistic] { let (a,g)=generate(style); manifold(&a); manifold(&g);
            for r in [-1.0,0.0,1.0,2.0,3.0,SCLERA,IRIS,PUPIL,TRIM,MOUTH] { assert!(a.vertices.iter().filter(|v|v.uv[0]==r).count()>20,"region {r}"); }
            assert!(g.vertices.iter().all(|v|v.uv[0]==CORNEA && v.joints[0]==2));
        }
    }
    #[test] fn style_changes_proportions_and_hair_without_changing_bone_ownership() {
        let a = Head::new(CharacterParams::STYLIZED); let b = Head::new(CharacterParams::REALISTIC);
        // Feature-animation eyes are far larger relative to the head and sit lower on it.
        assert!(a.p.eye_radius > b.p.eye_radius * 1.6 && a.p.eye_height < b.p.eye_height);
        // The realistic nose projects further from the face.
        assert!(b.tip.z < a.tip.z - 0.004);
        let (x,_) = generate(CharacterStyle::Stylized); let (y,_) = generate(CharacterStyle::Realistic);
        assert!(x.vertices.iter().chain(&y.vertices).all(|v|v.joints.iter().all(|j|*j<17)));
    }
    #[test] fn eyes_sit_behind_the_lid_aperture_and_lids_cover_the_globe_edge() {
        for p in [CharacterParams::STYLIZED, CharacterParams::REALISTIC] { let h = Head::new(p);
            for e in h.eyes { let r = p.eye_radius;
                // The centre of the cornea is visible (outside the skin), the top of the globe is under the lid.
                assert!(h.sdf(e - Vec3::Z * (r + 0.0005)) > 0.0, "front of the eye is exposed");
                assert!(h.sdf(e + Vec3::new(0.0, r * 0.99, -0.0)) < 0.0 || h.sdf(e + Vec3::new(0.0, r * 1.0, -r * 0.3)) < 0.002, "top of the globe is lidded");
            } }
    }
    #[test] fn seeds_generate_distinct_valid_characters() {
        let a = CharacterParams::from_seed(1); let b = CharacterParams::from_seed(2);
        assert_ne!(a, b); assert_eq!(a, CharacterParams::from_seed(1));
        for s in 0..24 { let p = CharacterParams::from_seed(s); let h = Head::new(p);
            assert!((0.0..=1.0).contains(&p.realism) && p.eye_spacing > p.eye_radius * 1.4);
            assert!(h.sdf(CENTRE) < 0.0 && h.tip.z < h.eyes[0].z); }
    }
    #[test] fn blendshapes_move_only_their_own_region_and_keep_identity() {
        for p in [CharacterParams::STYLIZED, CharacterParams::REALISTIC, CharacterParams::from_seed(7)] {
            let h = Head::new(p); let (base, shapes) = face_blendshapes_at(&p, 140, 180);
            let mouth = Vec3::new(0.0, h.mouth_y, h.mouth_z);
            for (name, d) in &shapes { assert_eq!(d.len(), base.len(), "{name} shares the neutral topology");
                let moved: Vec<Vec3> = base.iter().zip(d).filter(|(_, d)| d.length() > 1e-4).map(|(b, _)| *b).collect();
                assert!(!moved.is_empty(), "{name} changes the face");
                for b in &moved { let near_eye = h.eyes.iter().map(|e| b.distance(*e)).fold(1.0, f32::min);
                    match *name { "blink" => assert!(near_eye < p.eye_radius * 2.2, "blink only moves the eyelids"),
                        "smile" => assert!(b.distance(mouth) < 0.04 && b.y < h.eyes[0].y, "smile only moves the mouth and cheeks: {:.3}", b.distance(mouth)),
                        _ => assert!(near_eye < p.eye_radius * 3.5 && b.y > h.eyes[0].y - p.eye_radius * 0.2, "brow raise only moves the brow") } } }
            // The nose tip and the skull never move: the character stays the same person.
            let tip = base.iter().enumerate().min_by(|a, b| a.1.distance(h.tip).total_cmp(&b.1.distance(h.tip))).unwrap().0;
            for (_, d) in &shapes { assert_eq!(d[tip], Vec3::ZERO); assert_eq!(d[0], Vec3::ZERO); }
        }
    }
    #[test] fn blink_closes_the_eye_and_smile_lifts_the_mouth_corners() {
        for p in [CharacterParams::STYLIZED, CharacterParams::REALISTIC] { let n = Head::new(p);
            let shut = Head::posed(p, Expression::single(0));
            for e in n.eyes { let front = e - Vec3::Z * (p.eye_radius + 0.0005); assert!(n.sdf(front) > 0.0 && shut.sdf(front) < 0.0, "lid covers the cornea"); }
            let s = Head::posed(p, Expression::single(1)); let corner = |h: &Head| h.mouth_y + h.p.smile * 0.0045;
            assert!(corner(&s) > corner(&n) + 0.004, "mouth corners rise");
            assert_eq!(s.eyes, n.eyes); assert_eq!(s.tip, n.tip);
        }
    }
    #[test] fn expressions_parse_and_reject_unknown_names() {
        assert_eq!(Expression::parse("blink=1, smile=0.5").unwrap(), Expression { blink: 1.0, smile: 0.5, brow_raise: 0.0 });
        assert_eq!(Expression::parse("brow_raise=3").unwrap().brow_raise, 1.0);
        assert!(Expression::parse("wink=1").is_err() && Expression::parse("blink=x").is_err());
    }
    #[test] fn character_geometry_is_byte_repeatable_for_each_style() {
        for style in [CharacterStyle::Stylized,CharacterStyle::Realistic] { let (a,g)=generate(style); let (b,hh)=generate(style);
            assert_eq!(a.indices,b.indices); assert_eq!(g.indices,hh.indices); assert_eq!(bytemuck::cast_slice::<Vertex,u8>(&a.vertices),bytemuck::cast_slice::<Vertex,u8>(&b.vertices));
            assert_eq!(bytemuck::cast_slice::<Vertex,u8>(&g.vertices),bytemuck::cast_slice::<Vertex,u8>(&hh.vertices)); }
    }
}
