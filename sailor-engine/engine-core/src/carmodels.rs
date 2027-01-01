//! Built-in vehicle models, as parts (forward is -z, offsets measured from the ground under the car).
use crate::game::{Part, Shape, VehicleKind};

const DARK: [f32; 4] = [0.12, 0.13, 0.15, 1.0];
const CHROME: [f32; 4] = [0.82, 0.84, 0.88, 1.0];
const GLASS: [f32; 4] = [0.55, 0.78, 0.95, 0.5];
const WHITE: [f32; 4] = [0.96, 0.96, 0.94, 1.0];
const HEAD: [f32; 4] = [1.0, 0.93, 0.7, 1.0];
const TAIL: [f32; 4] = [0.95, 0.12, 0.1, 1.0];
const SKIN: [f32; 4] = [0.95, 0.78, 0.6, 1.0];

fn b(at: [f32; 3], size: [f32; 3], color: [f32; 4]) -> Part { Part { shape: Shape::Box, at, size, color, swing: 0.0 } }
fn s(at: [f32; 3], size: [f32; 3], color: [f32; 4]) -> Part { Part { shape: Shape::Sphere, at, size, color, swing: 0.0 } }
fn shade(c: [f32; 4], k: f32) -> [f32; 4] { [(c[0] * k).min(1.0), (c[1] * k).min(1.0), (c[2] * k).min(1.0), c[3]] }

fn wheels(out: &mut Vec<Part>, x: f32, zf: f32, zr: f32, r: f32) {
    for sx in [-1.0f32, 1.0] { for z in [zf, zr] {
        out.push(s([sx * x, r, z], [0.19, r, r], DARK));
        out.push(s([sx * (x + 0.1), r, z], [0.1, r * 0.55, r * 0.55], CHROME));
    } }
}

pub fn parts(kind: VehicleKind, c: [f32; 4]) -> Vec<Part> {
    let mut v = vec![];
    match kind {
        VehicleKind::Sportscar | VehicleKind::Taxi => {
            v.push(b([0.0, 0.55, 0.0], [0.95, 0.3, 1.95], c));
            v.push(b([0.0, 0.8, -1.25], [0.82, 0.1, 0.7], shade(c, 1.08)));
            v.push(b([0.0, 1.06, 0.3], [0.8, 0.26, 0.95], c));
            v.push(b([0.0, 1.1, 0.3], [0.84, 0.19, 0.8], GLASS));
            v.push(b([0.0, 1.34, 0.3], [0.78, 0.05, 0.86], shade(c, 0.92)));
            v.push(s([-0.28, 1.12, 0.3], [0.19, 0.19, 0.19], SKIN));
            v.push(b([0.0, 0.88, 0.0], [0.2, 0.02, 1.9], if kind == VehicleKind::Taxi { DARK } else { WHITE }));
            v.push(b([0.0, 0.36, -2.02], [0.95, 0.1, 0.1], CHROME)); v.push(b([0.0, 0.36, 2.02], [0.95, 0.1, 0.1], CHROME));
            for sx in [-1.0f32, 1.0] { v.push(s([sx * 0.68, 0.64, -1.98], [0.17, 0.14, 0.1], HEAD)); v.push(b([sx * 0.72, 0.66, 1.97], [0.2, 0.09, 0.05], TAIL)); }
            v.push(b([0.0, 1.3, 1.85], [0.88, 0.035, 0.2], DARK));
            if kind == VehicleKind::Taxi { v.push(b([0.0, 1.5, 0.3], [0.3, 0.1, 0.16], [1.0, 0.85, 0.2, 1.0])); }
            wheels(&mut v, 1.0, -1.25, 1.25, 0.42);
        }
        VehicleKind::Ship => {} // a scanned hull, see ship.rs
        VehicleKind::Pickup => {
            v.push(b([0.0, 0.7, 0.0], [1.0, 0.3, 2.1], c));
            v.push(b([0.0, 1.2, -0.75], [0.88, 0.32, 0.8], c));
            v.push(b([0.0, 1.24, -0.75], [0.92, 0.22, 0.66], GLASS));
            v.push(s([-0.3, 1.25, -0.7], [0.19, 0.19, 0.19], SKIN));
            v.push(b([0.0, 1.5, -0.75], [0.86, 0.05, 0.78], shade(c, 0.9)));
            // open bed: floor + three walls
            v.push(b([0.0, 1.02, 1.15], [0.9, 0.04, 0.95], DARK));
            v.push(b([-0.95, 1.2, 1.15], [0.05, 0.2, 0.95], shade(c, 0.95))); v.push(b([0.95, 1.2, 1.15], [0.05, 0.2, 0.95], shade(c, 0.95))); v.push(b([0.0, 1.2, 2.08], [0.95, 0.2, 0.05], shade(c, 0.95)));
            v.push(b([0.0, 0.42, -2.18], [1.0, 0.12, 0.1], CHROME)); v.push(b([0.0, 0.42, 2.18], [1.0, 0.12, 0.1], CHROME));
            for sx in [-1.0f32, 1.0] { v.push(s([sx * 0.7, 0.78, -2.1], [0.18, 0.15, 0.1], HEAD)); v.push(b([sx * 0.8, 0.8, 2.12], [0.18, 0.1, 0.05], TAIL)); }
            wheels(&mut v, 1.06, -1.35, 1.35, 0.5);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn every_kind_has_a_body_four_wheels_and_finite_parts() {
        for k in [VehicleKind::Sportscar, VehicleKind::Pickup, VehicleKind::Taxi] {
            let p = parts(k, [0.9, 0.2, 0.2, 1.0]);
            assert!(p.len() >= 14 && p.len() <= 40, "{k:?} {}", p.len());
            assert!(p.iter().all(|x| x.at.iter().chain(x.size.iter()).all(|n| n.is_finite()) && x.size.iter().all(|n| *n > 0.0)));
            assert!(p.iter().filter(|x| x.shape == Shape::Sphere && x.color == DARK).count() == 4, "four tyres");
        }
    }
}
