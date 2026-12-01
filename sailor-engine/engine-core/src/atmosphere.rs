//! Physically based sky: single-scattering Rayleigh + Mie light transport through an Earth-sized atmosphere (Nishita 1993),
//! sun position from time of day, sun colour through the air, aerial perspective for distant terrain, and ground bounce.
//! The same math is mirrored in tonemap.wgsl `sky()` so the visible sky, reflections and ambient light come from one model.
use glam::Vec3;

pub const R_EARTH: f32 = 6_360_000.0; pub const R_ATMO: f32 = 6_420_000.0;
pub const H_RAYLEIGH: f32 = 7_994.0; pub const H_MIE: f32 = 1_200.0;
pub const BETA_R: Vec3 = Vec3::new(5.8e-6, 13.5e-6, 33.1e-6); pub const BETA_M: f32 = 21e-6; pub const MIE_G: f32 = 0.76;
pub const BETA_O: Vec3 = Vec3::new(0.65e-6, 1.881e-6, 0.085e-6);
fn ozone(h: f32) -> f32 { (1.0 - (h - 25_000.0).abs() / 15_000.0).max(0.0) }
pub const SUN_INTENSITY: f32 = 20.0; pub const VIEW_STEPS: usize = 16; pub const LIGHT_STEPS: usize = 8;
pub const EYE_HEIGHT: f32 = 2.0;

fn hit_sphere(o: Vec3, d: Vec3, r: f32) -> Option<(f32, f32)> {
    let b = o.dot(d); let c = o.dot(o) - r * r; let disc = b * b - c; if disc < 0.0 { return None; } let s = disc.sqrt(); Some((-b - s, -b + s))
}
fn phase_r(mu: f32) -> f32 { 3.0 / (16.0 * std::f32::consts::PI) * (1.0 + mu * mu) }
fn phase_m(mu: f32) -> f32 { let g = MIE_G; 3.0 / (8.0 * std::f32::consts::PI) * ((1.0 - g * g) * (1.0 + mu * mu)) / ((2.0 + g * g) * (1.0 + g * g - 2.0 * g * mu).powf(1.5)) }

/// Optical depth (Rayleigh, Mie) from `p` toward the sun, or None when the planet blocks the sun.
fn light_depth(p: Vec3, l: Vec3) -> Option<(f32, f32, f32)> {
    if let Some((t0, t1)) = hit_sphere(p, l, R_EARTH) { if t1 > 0.0 && t0 < 0.0 + 1.0 || t0 > 0.0 { return None; } }
    let (_, t1) = hit_sphere(p, l, R_ATMO)?; let (mut dr, mut dm, mut dz) = (0.0, 0.0, 0.0);
    for i in 0..LIGHT_STEPS { let (a, b) = (i as f32 / LIGHT_STEPS as f32, (i + 1) as f32 / LIGHT_STEPS as f32); let (t0, tt) = (t1 * a * a, t1 * b * b); let ds = tt - t0;
        let q = p + l * (0.5 * (t0 + tt)); let h = (q.length() - R_EARTH).max(0.0); dr += (-h / H_RAYLEIGH).exp() * ds; dm += (-h / H_MIE).exp() * ds; dz += ozone(h) * ds; }
    Some((dr, dm, dz))
}
fn transmittance(dr: f32, dm: f32, dz: f32) -> Vec3 { let t = BETA_R * dr + Vec3::splat(BETA_M * 1.1 * dm) + BETA_O * dz; Vec3::new((-t.x).exp(), (-t.y).exp(), (-t.z).exp()) }

/// Colour of direct sunlight reaching the ground, 1.0 = unattenuated. Redder when the sun is low.
pub fn sun_transmittance(l: Vec3) -> Vec3 { light_depth(Vec3::new(0.0, R_EARTH + EYE_HEIGHT, 0.0), l.normalize()).map_or(Vec3::ZERO, |(r, m, z)| transmittance(r, m, z)) }

/// Linear HDR sky radiance for a view direction `dir`; `l` points toward the sun. Below the horizon: lit ground.
pub fn radiance(dir: Vec3, l: Vec3) -> Vec3 {
    let (d, l) = (dir.normalize(), l.normalize()); let o = Vec3::new(0.0, R_EARTH + EYE_HEIGHT, 0.0);
    let sky_dir = if d.y < 0.0 { Vec3::new(d.x, 0.0005, d.z).normalize() } else { d };
    let Some((_, tmax)) = hit_sphere(o, sky_dir, R_ATMO) else { return Vec3::ZERO };
    let (mut sr, mut sm, mut odr, mut odm) = (Vec3::ZERO, Vec3::ZERO, 0.0f32, 0.0f32); let mut odz = 0.0f32;
    let mu = sky_dir.dot(l);
    for i in 0..VIEW_STEPS {
        let (a, b) = (i as f32 / VIEW_STEPS as f32, (i + 1) as f32 / VIEW_STEPS as f32); let (t0, tt) = (tmax * a * a, tmax * b * b); let ds = tt - t0;
        let p = o + sky_dir * (0.5 * (t0 + tt)); let h = (p.length() - R_EARTH).max(0.0);
        let (hr, hm) = ((-h / H_RAYLEIGH).exp() * ds, (-h / H_MIE).exp() * ds); odr += hr; odm += hm; odz += ozone(h) * ds;
        let Some((lr, lm, lz)) = light_depth(p, l) else { continue };
        let tr = transmittance(odr + lr, odm + lm, odz + lz); sr += tr * hr; sm += tr * hm;
    }
    let mut c = (sr * BETA_R * phase_r(mu) + sm * BETA_M * phase_m(mu)) * SUN_INTENSITY;
    if d.y < 0.0 {
        let albedo = Vec3::new(0.20, 0.21, 0.17); let up_sky = if d.y < -0.999 { c } else { radiance(Vec3::Y, l) };
        let lit = sun_transmittance(l) * l.y.max(0.0) * 1.2 + up_sky * 1.6; let ground = albedo * lit;
        c = c.lerp(ground, (-d.y * 6.0).min(1.0));
    } else if d.dot(l) > 0.99985 { c += sun_transmittance(l) * 60.0 * smooth(0.99985, 0.99995, d.dot(l)); }
    c
}
fn smooth(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// Direction TOWARD the sun for a local solar hour (0-24), day of year and latitude (degrees). +Z is south at noon in the northern hemisphere.
pub fn sun_direction(hour: f32, day_of_year: f32, latitude_deg: f32) -> Vec3 {
    let decl = 23.44f32.to_radians() * ((360.0 / 365.0) * (day_of_year + 284.0)).to_radians().sin();
    let (lat, ha) = (latitude_deg.to_radians(), ((hour - 12.0) * 15.0).to_radians());
    let sin_alt = lat.sin() * decl.sin() + lat.cos() * decl.cos() * ha.cos(); let alt = sin_alt.clamp(-1.0, 1.0).asin();
    let cos_az = ((decl.sin() - alt.sin() * lat.sin()) / (alt.cos() * lat.cos()).max(1e-5)).clamp(-1.0, 1.0); let mut az = cos_az.acos(); if ha > 0.0 { az = std::f32::consts::TAU - az; }
    Vec3::new(az.sin() * alt.cos(), alt.sin(), -az.cos() * alt.cos()).normalize()
}

/// Distance haze: fraction of the surface colour that survives, and the sky light added, over `dist` metres along the ground.
/// `density` scales the air (1.0 = clear day; higher for fog or dust).
pub fn aerial(dist: f32, view_dir: Vec3, l: Vec3, density: f32) -> (Vec3, Vec3) {
    let k = (BETA_R * 1.0 + Vec3::splat(BETA_M * 2.0)) * density * 6.0;
    let t = Vec3::new((-k.x * dist).exp(), (-k.y * dist).exp(), (-k.z * dist).exp());
    let hdir = Vec3::new(view_dir.x, 0.02, view_dir.z).normalize();
    (t, radiance(hdir, l) * (Vec3::ONE - t))
}

fn lum(c: Vec3) -> f32 { c.dot(Vec3::new(0.2126, 0.7152, 0.0722)) }

#[cfg(test)]
mod tests {
    use super::*;
    fn noon() -> Vec3 { sun_direction(12.0, 172.0, 35.0) }
    #[test] fn a_clear_noon_sky_is_blue_and_brightest_near_the_horizon() {
        let l = noon(); let z = radiance(Vec3::new(0.0, 0.5, -1.0), l); let h = radiance(Vec3::new(1.0, 0.03, 0.0), l);
        assert!(z.z > z.y && z.y > z.x, "zenith should be blue: {z:?}"); assert!(lum(h) > lum(z), "horizon is brighter and whiter: {h:?} vs {z:?}");
        assert!(h.x / h.z > z.x / z.z, "horizon is less saturated than the zenith");
    }
    #[test] fn sunset_turns_the_sun_side_horizon_red_and_the_far_side_stays_blue() {
        let l = Vec3::new(0.0, 0.02, 1.0).normalize(); let near = radiance(Vec3::new(0.0, 0.03, 1.0), l); let far = radiance(Vec3::new(0.0, 3.0, -1.0), l);
        assert!(near.x > near.z * 1.5, "sun-side sky is red/orange: {near:?}"); assert!(far.z >= far.x, "opposite upper sky stays blue: {far:?}");
    }
    #[test] fn sunlight_reddens_as_the_sun_drops_and_dies_at_night() {
        let high = sun_transmittance(Vec3::new(0.0, 0.9, 0.4)); let low = sun_transmittance(Vec3::new(0.0, 0.05, 1.0)); let night = sun_transmittance(Vec3::new(0.0, -0.3, 1.0));
        assert!(high.x > 0.55 && high.z / high.x > 0.55, "{high:?}"); assert!(low.z / low.x < 0.25, "low sun is much redder: {low:?}"); assert_eq!(night, Vec3::ZERO);
    }
    #[test] fn night_is_dark_and_dawn_brightens_monotonically() {
        let night = radiance(Vec3::Y, sun_direction(0.0, 172.0, 35.0)); assert!(lum(night) < 0.02, "{night:?}");
        let mut prev = -1.0; for h in [4.0f32, 5.0, 5.5, 6.0, 7.0, 9.0] { let v = lum(radiance(Vec3::Y, sun_direction(h, 172.0, 35.0))); assert!(v >= prev - 1e-4, "hour {h}: {v} < {prev}"); prev = v; }
    }
    #[test] fn the_sun_disc_is_far_brighter_than_the_sky_and_only_where_the_sun_is() {
        let l = noon(); let at = radiance(l, l); let beside = radiance((l + Vec3::new(0.05, 0.0, 0.0)).normalize(), l); assert!(lum(at) > 10.0 * lum(beside), "{at:?} {beside:?}");
    }
    #[test] fn the_ground_is_lit_by_the_sun_and_the_sky_and_dark_at_night() {
        let day = radiance(Vec3::new(0.0, -0.5, 1.0), noon()); let night = radiance(Vec3::new(0.0, -0.5, 1.0), sun_direction(0.0, 172.0, 35.0)); assert!(lum(day) > 20.0 * lum(night).max(1e-4), "{day:?} {night:?}");
    }
    #[test] fn sun_position_follows_the_seasons_and_the_clock() {
        let (summer, winter) = (sun_direction(12.0, 172.0, 35.0), sun_direction(12.0, 355.0, 35.0)); assert!(summer.y > winter.y + 0.2, "{} {}", summer.y, winter.y);
        assert!(sun_direction(12.0, 80.0, 0.0).y > 0.99, "equinox noon on the equator is overhead"); assert!(sun_direction(6.0, 80.0, 0.0).x.abs() > 0.9, "sunrise is on the horizon, east-west");
        assert!(sun_direction(18.0, 172.0, 35.0).x * sun_direction(8.0, 172.0, 35.0).x < 0.0, "morning and evening are on opposite sides");
    }
    #[test] fn aerial_perspective_fades_distance_toward_the_sky_colour() {
        let l = noon(); let (t1, _) = aerial(100.0, Vec3::X, l, 1.0); let (t2, s2) = aerial(10_000.0, Vec3::X, l, 1.0);
        assert!(t1.x > 0.95 && t2.x < t1.x && t2.z < t2.x, "blue scatters out first so distance goes blue: {t1:?} {t2:?}"); assert!(lum(s2) > 0.0);
        let (_, thick) = aerial(2000.0, Vec3::X, l, 5.0); let (_, thin) = aerial(2000.0, Vec3::X, l, 1.0); assert!(lum(thick) > lum(thin), "denser air adds more haze");
    }
    #[test] fn output_is_finite_in_every_direction_and_hour() {
        for h in 0..24 { for (i, d) in [Vec3::Y, -Vec3::Y, Vec3::X, Vec3::new(0.3, 0.001, 1.0), Vec3::new(0.0, -0.001, 1.0)].iter().enumerate() { let c = radiance(*d, sun_direction(h as f32, 100.0, 60.0)); assert!(c.is_finite() && c.min_element() >= 0.0, "hour {h} dir {i}: {c:?}"); } }
    }
}
