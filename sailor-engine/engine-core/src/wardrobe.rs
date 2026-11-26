//! Character body and wardrobe. The body is an anatomical skin surface of its own; every garment is a separate,
//! individually sealed mesh (its own `Part`) fitted over that body with ease, folds and hems, so clothes can be taken
//! off, swapped, exported or simulated without touching the skin underneath. Nothing here comes from external assets.
use crate::{animation::Rig, character::{Assembly, CharacterParams, Outfit}, mesh_gen::{bones, capsule, ellipsoid, smax, smin, surface_nets_par}};
use glam::Vec3;

/// Region codes the shader understands: 0 skin, 1 upper garment, 2 lower garment, 3 footwear.
const SKIN: f32 = 0.0; const UPPER: f32 = 1.0; const LOWER: f32 = 2.0; const FOOTWEAR: f32 = 3.0;
pub const BODY_STEP: f32 = 0.005; pub const CLOTH_STEP: f32 = 0.0035;
/// Fabric sits this far outside the skin; a fitted garment is a solid this much bigger than the body.
pub const EASE: f32 = 0.0045;

fn sstep(e0: f32, e1: f32, x: f32) -> f32 { let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn j(rig: &Rig, i: usize) -> Vec3 { rig.bind_world[i].w_axis.truncate() }
pub fn waist_y(rig: &Rig) -> f32 { j(rig, 0).y + 0.17 }

/// Anatomical body (no head: the sculpted head and its neck cover the top). Proportions are slender and tapered:
/// narrow waist, sloped shoulders, slim limbs, hands with four fingers and a thumb, arched feet.
pub fn body_sdf(rig: &Rig, p: &CharacterParams) -> impl Fn(Vec3) -> f32 + Sync {
    let layers = body_layers(rig, p); let cap_y = crate::character::head_origin(rig).y - 0.06;
    move |q: Vec3| { let (t, a) = layers(q); smin(smin(t, a[0], 0.05), a[1], 0.05).max(q.y - cap_y - 0.06) }
}
/// The body as separate anatomical layers: (trunk with neck and legs, [left arm, right arm]). Skin weights use them to
/// decide which limb a surface point belongs to, so a hand resting by the hip never takes hip weight and vice versa.
pub fn body_layers(rig: &Rig, p: &CharacterParams) -> impl Fn(Vec3) -> (f32, [f32; 2]) + Sync {
    let js: Vec<Vec3> = (0..17).map(|i| j(rig, i)).collect();
    let slim = 1.0 - 0.08 * (1.0 - p.realism);
    move |q: Vec3| {
        let (hip, chest) = (js[0], js[1]);
        // Pelvis, waist and ribcage as elliptical masses: wide-hipped, narrow-waisted, shallow front to back.
        let mut d = ellipsoid(q, hip + Vec3::new(0.0, 0.0, 0.004), Vec3::new(0.142, 0.112, 0.098) * slim);
        d = smin(d, ellipsoid(q, hip + Vec3::Y * 0.19, Vec3::new(0.106, 0.10, 0.080) * slim), 0.06);
        d = smin(d, ellipsoid(q, chest - Vec3::Y * 0.085, Vec3::new(0.126, 0.150, 0.090) * slim), 0.05);
        for s in [-1.0f32, 1.0] {
            d = smin(d, ellipsoid(q, chest + Vec3::new(0.056 * s, -0.115, -0.058), Vec3::new(0.052, 0.048, 0.044) * slim), 0.035); // bust
            d = smin(d, ellipsoid(q, chest + Vec3::new(0.065 * s, -0.04, 0.05), Vec3::new(0.06, 0.07, 0.035) * slim), 0.04); // shoulder blades
            d = smin(d, capsule(q, chest + Vec3::new(0.0, 0.03, 0.012), chest + Vec3::new(s * 0.125, 0.0, 0.004), 0.034, 0.020), 0.05); // trapezius sloping from the neck into narrow shoulders
        }
        // Neck rising into the head's own neck.
        d = smin(d, capsule(q, chest + Vec3::Y * 0.01, chest + Vec3::new(0.0, 0.25, 0.012), 0.048, 0.039), 0.045);
        for (hp, kn, ft) in [(js[9], js[10], js[11]), (js[12], js[13], js[14])] {
            d = smin(d, ellipsoid(q, hp + Vec3::new(0.0, -0.03, 0.04), Vec3::new(0.074, 0.085, 0.064) * slim), 0.05); // glutes
            d = smin(d, capsule(q, hp + Vec3::Y * 0.02, kn, 0.064 * slim, 0.043), 0.045);
            d = smin(d, ellipsoid(q, hp.lerp(kn, 0.35), Vec3::new(0.056, 0.14, 0.060) * slim), 0.035); // thigh
            d = smin(d, capsule(q, kn, ft - Vec3::Y * 0.02, 0.042, 0.026), 0.03);
            d = smin(d, ellipsoid(q, kn.lerp(ft, 0.28) + Vec3::Z * 0.016, Vec3::new(0.041, 0.10, 0.042) * slim), 0.03); // calf
            let heel = ft + Vec3::new(0.0, -0.045, 0.03);
            let foot = smin(capsule(q, heel, ft + Vec3::new(0.0, -0.055, -0.12), 0.028, 0.026), ellipsoid(q, ft + Vec3::new(0.0, -0.06, -0.13), Vec3::new(0.034, 0.02, 0.045)), 0.02);
            d = smin(d, foot, 0.025);
        }
        let mut arms = [0.0f32; 2];
        for (k, (sh, el, ha)) in [(js[3], js[4], js[5]), (js[6], js[7], js[8])].into_iter().enumerate() {
            let s = sh.x.signum();
            // The shoulder cap sits under the trapezius line, not on top of it: start the arm masses below the joint.
            let sh = sh - Vec3::Y * 0.022 + (el - sh) * 0.06;
            let mut a = ellipsoid(q, sh + Vec3::new(s * 0.002, -0.02, 0.0), Vec3::new(0.034, 0.048, 0.036) * slim); // deltoid, lean
            a = smin(a, capsule(q, sh, el, 0.035 * slim, 0.029), 0.03);
            a = smin(a, ellipsoid(q, sh.lerp(el, 0.45) + Vec3::Z * -0.008, Vec3::new(0.034, 0.075, 0.036) * slim), 0.02); // biceps
            a = smin(a, capsule(q, el, ha, 0.029, 0.019), 0.02);
            a = smin(a, ellipsoid(q, el.lerp(ha, 0.25), Vec3::new(0.031, 0.07, 0.033) * slim), 0.02);
            let palm = ha - Vec3::Y * 0.048;
            a = smin(a, ellipsoid(q, palm, Vec3::new(0.012, 0.042, 0.032)), 0.014);
            for f in 0..4 { let z = -0.019 + f as f32 * 0.0127; let len = [0.068, 0.076, 0.072, 0.058][f];
                let p0 = palm + Vec3::new(0.0, -0.036, z); let p1 = p0 + Vec3::new(-s * 0.004, -len, z * 0.15 - 0.006);
                a = smin(a, capsule(q, p0, p1, 0.0068, 0.0055), 0.006); }
            let ta = palm + Vec3::new(-s * 0.006, 0.012, -0.026);
            a = smin(a, capsule(q, ta, ta + Vec3::new(-s * 0.008, -0.045, -0.018), 0.0085, 0.0065), 0.008); // thumb
            arms[k] = a;
        }
        (d, arms)
    }
}

/// Covered-region mask (negative inside) for the upper arm from the shoulder down to `t` of its length.
fn sleeve(q: Vec3, sh: Vec3, el: Vec3, t: f32) -> f32 { let ax = el - sh; let u = (q - sh).dot(ax) / ax.length_squared(); u - t }
/// Folds: soft vertical drape waves that grow toward a hem.
fn folds(q: Vec3, centre: Vec3, count: f32, amp: f32) -> f32 { let a = (q.x - centre.x).atan2(q.z - centre.z); amp * (a * count + 1.7 * (a * 3.0).sin()).cos() }

/// Which bones may move a garment: lower garments and footwear never follow the arms; sleeves follow only the upper arm.
#[derive(Clone, Copy, PartialEq)]
pub enum Follows { Torso, Legs }
pub struct Garment { pub name: &'static str, pub follows: Follows, pub region: f32, pub colour: Vec3, pub rough: f32, pub sdf: Box<dyn Fn(Vec3) -> f32 + Sync>, pub lo: Vec3, pub hi: Vec3, pub hip_bias: f32 }

/// The garments for an outfit, each a closed volume around the body.
pub fn garments(rig: &Rig, p: &CharacterParams) -> Vec<Garment> {
    let js: Vec<Vec3> = (0..17).map(|i| j(rig, i)).collect();
    let (hip, chest) = (js[0], js[1]); let wy = waist_y(rig);
    let body = std::sync::Arc::new(body_sdf(rig, p));
    let mut out = vec![];
    let shoe = { let b = body.clone(); let fy = js[11].y.max(js[14].y);
        move |q: Vec3| (b(q) - 0.0045 - 0.0025 * sstep(fy - 0.04, fy - 0.085, q.y)).max(q.y - (fy + 0.035)) };
    match p.outfit {
        Outfit::Dress => {
            let b = body.clone(); let (l3, l4, r6, r7) = (js[3], js[4], js[6], js[7]);
            let hem = js[10].y + 0.06;
            let dress = move |q: Vec3| {
                // Fitted rustic tunic with set-in sleeves and a crew neckline.
                let mut top = b(q) - EASE - 0.003 * sstep(wy + 0.02, wy - 0.03, q.y);
                // Past the ribcage the bodice becomes a sleeve that stops a third of the way down the upper arm, puffed at its end.
                let (sh, el) = if q.x < 0.0 { (l3, l4) } else { (r6, r7) };
                // Fitted set-in sleeve to mid upper arm, no puff: the shoulder line follows the body.
                if q.x.abs() > 0.148 { let u = sleeve(q, sh, el, 0.40) * (el - sh).length(); top = top.max(u); }
                // Short gathered cap sleeve: a soft puff over the shoulder with gathers at the seam and the cuff.
                let f = sleeve(q, sh, el, 0.0); let arm = sstep(0.13, 0.16, q.x.abs());
                if arm > 0.0 && f > -0.1 && f < 0.45 { let ax = (el - sh).normalize(); let r = q - sh - ax * (q - sh).dot(ax);
                    let ang = r.z.atan2(r.y); let bump = (std::f32::consts::PI * (f / 0.40).clamp(0.0, 1.0)).sin();
                    top -= arm * (0.0085 * bump + 0.0018 * bump * (ang * 9.0).cos()); }
                // Rustic scoop neck with a raw, notched edge: wider and lower at the front.
                let dip = 0.032 * sstep(-0.01, -0.05, q.z) * (1.0 - (q.x / 0.085).powi(2)).max(0.0) + 0.0028 * (q.x * 420.0 + 1.3).sin() * sstep(-0.02, -0.05, q.z);
                let scoop = q.y - (chest.y + 0.095 - dip);
                top = top.max(scoop).max(wy - 0.03 - q.y);
                // A-line skirt: an elliptical flared shell from the waist to the knee, with drape folds deepening downward.
                let t = ((wy - q.y) / (wy - hem)).clamp(0.0, 1.2);
                let rx = 0.13 + 0.12 * t.powf(0.7) + 0.03 * t * t; let rz = rx * (0.82 + 0.06 * t);
                let c = hip + Vec3::new(0.0, 0.0, 0.006);
                let fold = folds(q, c, 9.0, 0.010 * t * t) + folds(q, c, 23.0, 0.0025 * t);
                let e = (Vec3::new((q.x - c.x) / rx, 0.0, (q.z - c.z) / rz).length() - 1.0) * rx.min(rz) - fold;
                let wavy_hem = hem + 0.008 * ((q.x - c.x).atan2(q.z - c.z) * 9.0).cos();
                let skirt = smax(e, -(e + 0.0085), 0.0015).max(q.y - wy - 0.01).max(wavy_hem - q.y);
                top.min(skirt)
            };
            out.push(Garment { name: "dress", follows: Follows::Torso, region: UPPER, colour: Vec3::new(0.105, 0.072, 0.032), rough: 0.82, sdf: Box::new(dress),
                lo: Vec3::new(-0.36, js[10].y - 0.02, -0.34), hi: Vec3::new(0.36, chest.y + 0.16, 0.34), hip_bias: 0.55 });
            let belt = { let b = body.clone(); move |q: Vec3| (b(q) - EASE - 0.0075).max((q.y - wy).abs() - 0.014) };
            out.push(Garment { name: "sash", follows: Follows::Legs, region: FOOTWEAR, colour: Vec3::new(0.30, 0.17, 0.07), rough: 0.6, sdf: Box::new(belt),
                lo: Vec3::new(-0.2, wy - 0.03, -0.16), hi: Vec3::new(0.2, wy + 0.03, 0.16), hip_bias: 0.0 });
            out.push(Garment { name: "boots", follows: Follows::Legs, region: FOOTWEAR, colour: Vec3::new(0.06, 0.032, 0.018), rough: 0.55, sdf: Box::new(shoe),
                lo: Vec3::new(-0.26, -0.04, -0.24), hi: Vec3::new(0.26, js[11].y + 0.06, 0.12), hip_bias: 0.0 });
        }
        Outfit::TopAndJeans => {
            let b = body.clone(); let (l3, r6) = (js[3], js[6]);
            let top = move |q: Vec3| {
                let mut d = b(q) - EASE;
                // Tank top: straps over the shoulders, bare arms, hem just above the waist.
                let strap = (q.x.abs() - 0.085).abs() - 0.016;
                let neck = q.y - (chest.y + 0.005) + sstep(0.0, -0.06, q.z) * 0.05;
                d = d.max(neck.min(strap).max(q.y - (chest.y + 0.12)));
                let arm_cut = q.x.abs() - (l3.x.abs().min(r6.x.abs()) - 0.045);
                d = d.max(arm_cut).max(wy + 0.015 - q.y);
                d - 0.0012 * (q.y * 140.0 + (q.x * 40.0).sin() * 2.0).sin() * sstep(wy + 0.12, wy + 0.02, q.y)
            };
            out.push(Garment { name: "top", follows: Follows::Torso, region: UPPER, colour: Vec3::new(0.70, 0.66, 0.60), rough: 0.82, sdf: Box::new(top),
                lo: Vec3::new(-0.24, wy - 0.02, -0.2), hi: Vec3::new(0.24, chest.y + 0.16, 0.2), hip_bias: 0.0 });
            let b = body.clone(); let (k0, k1, f0, hp9) = (js[10], js[13], js[11], js[9].y);
            let jeans = move |q: Vec3| {
                let mut d = b(q) - EASE - 0.004 * sstep(hp9, k0.y, q.y) - 0.003 * (-((q.y - k0.y) / 0.06).powi(2)).exp();
                // Knee and ankle bunching: horizontal wrinkles where denim compresses.
                let knee = (-((q.y - k0.y.min(k1.y)) / 0.05).powi(2)).exp(); let ankle = sstep(f0.y + 0.2, f0.y + 0.06, q.y);
                d -= (0.0016 * knee + 0.0022 * ankle) * (q.y * 220.0 + (q.x * 60.0).sin() * 1.5).sin().max(-0.3);
                d.max(q.y - (wy + 0.005)).max(f0.y + 0.055 - q.y).max(q.x.abs() - 0.19)
            };
            out.push(Garment { name: "jeans", follows: Follows::Legs, region: LOWER, colour: Vec3::new(0.045, 0.075, 0.15), rough: 0.88, sdf: Box::new(jeans),
                lo: Vec3::new(-0.27, js[11].y - 0.02, -0.22), hi: Vec3::new(0.27, wy + 0.03, 0.22), hip_bias: 0.0 });
            out.push(Garment { name: "shoes", follows: Follows::Legs, region: FOOTWEAR, colour: Vec3::new(0.62, 0.60, 0.57), rough: 0.6, sdf: Box::new(shoe),
                lo: Vec3::new(-0.26, -0.04, -0.24), hi: Vec3::new(0.26, js[11].y + 0.06, 0.12), hip_bias: 0.0 });
        }
    }
    out
}

/// Two nearest allowed bones (thickness-relative distance, inverse^6 blend), preferring a parent/child pair.
fn nearest_bones(rig: &Rig, bs: &[(usize, Vec3, Vec3, f32)], p: Vec3) -> ([u32; 4], [f32; 4]) {
    let dist = |a: Vec3, b: Vec3| { let ab = b - a; let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0); (p - (a + ab * t)).length() };
    let mut best: Vec<(usize, f32)> = bs.iter().map(|(o, a, b, r)| (*o, dist(*a, *b) / r)).collect();
    best.sort_by(|a, b| a.1.total_cmp(&b.1));
    let linked = |a: usize, b: usize| rig.joints[a].parent == Some(b) || rig.joints[b].parent == Some(a);
    let Some(second) = best.iter().find(|b| b.0 != best[0].0 && linked(b.0, best[0].0)).or_else(|| best.iter().find(|b| b.0 != best[0].0)).copied() else { return ([best[0].0 as u32, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]) };
    let (w0, w1) = (1.0 / (best[0].1 + 0.05).powi(6), 1.0 / (second.1 + 0.05).powi(6)); let w1n = w1 / (w0 + w1);
    ([best[0].0 as u32, second.0 as u32, 0, 0], [1.0 - w1n, w1n, 0.0, 0.0])
}
/// Uniform hash grid over skinned body points, for nearest-point weight transfer onto garments.
struct SkinGrid { cell: f32, map: std::collections::HashMap<(i32, i32, i32), Vec<(Vec3, [u32; 4], [f32; 4])>> }
impl SkinGrid {
    fn new(pts: Vec<(Vec3, [u32; 4], [f32; 4])>) -> Self {
        let cell = 0.02; let mut map: std::collections::HashMap<_, Vec<_>> = Default::default();
        for p in pts { map.entry(Self::key(p.0, cell)).or_default().push(p); }
        Self { cell, map }
    }
    fn key(q: Vec3, cell: f32) -> (i32, i32, i32) { ((q.x / cell).floor() as i32, (q.y / cell).floor() as i32, (q.z / cell).floor() as i32) }
    /// Nearest point within 8 cells (16 cm), searched in growing shells so the closest one always wins.
    fn nearest(&self, q: Vec3) -> Option<([u32; 4], [f32; 4])> {
        let c = Self::key(q, self.cell); let mut best: Option<(f32, [u32; 4], [f32; 4])> = None;
        for r in 0..8i32 {
            for x in -r..=r { for y in -r..=r { for z in -r..=r {
                if x.abs().max(y.abs()).max(z.abs()) != r { continue; }
                for p in self.map.get(&(c.0 + x, c.1 + y, c.2 + z)).into_iter().flatten() {
                    let d = p.0.distance_squared(q); if best.map_or(true, |b| d < b.0) { best = Some((d, p.1, p.2)); } } } } }
            // Anything in a further shell is at least r cells away.
            if let Some(b) = best { if b.0.sqrt() < r as f32 * self.cell { break; } }
        }
        best.map(|b| (b.1, b.2))
    }
}
/// Builds the body and every garment as separate parts of `out`.
pub fn dress(out: &mut Assembly, rig: &Rig, p: &CharacterParams) {
    let bs = bones(rig);
    let body = body_sdf(rig, p);
    let (pos, nrm, tris) = surface_nets_par(&body, Vec3::new(-0.42, -0.04, -0.25), Vec3::new(0.42, crate::character::head_origin(rig).y + 0.06, 0.22), BODY_STEP);
    let tone = crate::character::skin_albedo(p);
    let layers = body_layers(rig, p);
    let trunk_bones: Vec<_> = bs.iter().copied().filter(|b| !(3..=8).contains(&b.0)).collect();
    let arm_bones: [Vec<_>; 2] = [bs.iter().copied().filter(|b| [1, 3, 4, 5].contains(&b.0)).collect(), bs.iter().copied().filter(|b| [1, 6, 7, 8].contains(&b.0)).collect()];
    // The limb a point belongs to decides which bones may move it.
    let skin_weights = |q: Vec3| { let (t, a) = layers(q); let k = if a[0] < a[1] { 0 } else { 1 };
        if a[k] < t { nearest_bones(rig, &arm_bones[k], q) } else { nearest_bones(rig, &trunk_bones, q) } };
    let body_w: Vec<(Vec3, [u32; 4], [f32; 4])> = crate::character::par_map(&pos, &|q: &Vec3| { let (jn, w) = skin_weights(*q); (*q, jn, w) });
    out.mesh_part("body", 0, j(rig, 0), &pos, &nrm, &tris, SKIN, |q| {
        let (jn, w) = skin_weights(q);
        // Knees, elbows and knuckles are a touch warmer; the paint is the body's colour map.
        let warm = ((-((q - j(rig, 10)).length() / 0.05).powi(2)).exp() + (-((q - j(rig, 13)).length() / 0.05).powi(2)).exp()) * 0.5;
        (jn, w, tone * Vec3::new(1.0 + 0.05 * warm, 1.0 - 0.08 * warm, 1.0 - 0.08 * warm), 0.55) });
    for g in garments(rig, p) {
        let (pos, nrm, tris) = surface_nets_par(&*g.sdf, g.lo, g.hi, CLOTH_STEP);
        let hip_bias = g.hip_bias; let colour = g.colour; let rough = g.rough;
        let allowed: Vec<_> = bs.iter().copied().filter(|b| match g.follows { Follows::Legs => !(3..=8).contains(&b.0), Follows::Torso => ![4, 5, 7, 8].contains(&b.0) }).collect();
        // Weight transfer: fabric takes the skin weights of the nearest body point it is allowed to follow, so cloth and
        // skin deform together and the body never pokes through when joints bend.
        let ok = |jn: &[u32; 4], w: &[f32; 4]| jn.iter().zip(w).all(|(j, w)| *w < 0.01 || allowed.iter().any(|b| b.0 == *j as usize));
        let source = SkinGrid::new(body_w.iter().filter(|(_, jn, w)| ok(jn, w)).copied().collect());
        out.mesh_part(g.name, if g.region == FOOTWEAR && g.name != "sash" { 11 } else { 0 }, j(rig, 0), &pos, &nrm, &tris, g.region, |q| {
            let (mut jn, mut w) = source.nearest(q).unwrap_or_else(|| nearest_bones(rig, &allowed, q));
            // Skirts hang from the hips: most of their weight stays on the pelvis so they swing instead of splitting between the legs.
            if hip_bias > 0.0 && q.y < waist_y(rig) - 0.02 { let t = hip_bias; jn = [0, jn[0], jn[1], 0]; w = [t, w[0] * (1.0 - t), w[1] * (1.0 - t), 0.0]; }
            // Fabric colour map: a woven value variation plus darker folds (cavities) from the surface normal later.
            let grain = 1.0 + 0.05 * ((q.y * 900.0).sin() * (q.x * 700.0 + q.z * 600.0).sin());
            (jn, w, colour * grain, rough) });
        if g.name == "dress" { stitches(out, rig, &*g.sdf); }
    }
}
/// Hand-sewn turquoise yarn stitches: three down the front placket and two along each shoulder seam, each a short yarn
/// tube lying on the tunic. Their own part on the chest bone.
fn stitches(out: &mut Assembly, rig: &Rig, cloth: &(dyn Fn(Vec3) -> f32 + Sync)) {
    let chest = j(rig, 1);
    let top = |x: f32, z: f32| { let mut y = chest.y + 0.25; while y > chest.y - 0.1 && cloth(Vec3::new(x, y, z)) > 0.0 { y -= 0.0004; } Vec3::new(x, y + 0.0012, z) };
    let hit = |x: f32, y: f32| { let mut z = -0.30f32; while z < 0.1 && cloth(Vec3::new(x, y, z)) > 0.0 { z += 0.0004; } Vec3::new(x, y, z - 0.0012) };
    let first = out.vertices.len();
    out.part("stitches", 1, chest);
    let put = |a: Vec3, b: Vec3, out: &mut Assembly| out.lock_taper(|t| a.lerp(b, t), 0.0019, 0.0015, UPPER, 1, 6, |t| 0.7 + 0.3 * (std::f32::consts::PI * t).sin());
    for k in 0..3 { let y = chest.y + 0.030 - k as f32 * 0.030; put(hit(-0.009, y + 0.002), hit(0.009, y - 0.002), out); }
    for s in [-1.0f32, 1.0] { for k in 0..2 { let x = s * (0.105 + k as f32 * 0.02); put(top(x, -0.012), top(x, 0.010), out); } }
    for v in &mut out.vertices[first..] { v.uv[1] = crate::character::PAINTED; v.tangent = [0.03, 0.20, 0.21, 0.7]; }
}
