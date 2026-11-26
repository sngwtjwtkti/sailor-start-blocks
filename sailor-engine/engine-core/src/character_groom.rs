//! Guide-curve geometry shared by every procedural hairstyle. No rendered hair cap.
use glam::Vec3;

/// Cubic Hermite interpolation with length-aware tangents: repeated control points never divide by zero.
pub fn guide_point(points: &[Vec3], t: f32) -> Vec3 {
    if points.is_empty() { return Vec3::ZERO; }
    if points.len()==1 { return points[0]; }
    let f=t.clamp(0.0,1.0)*(points.len()-1) as f32;
    let i=(f as usize).min(points.len()-2); let u=f-i as f32;
    let (a,b,c,d)=(points[i.saturating_sub(1)],points[i],points[i+1],points[(i+2).min(points.len()-1)]);
    let span=b.distance(c);
    let m0=(c-a)*(span/(b.distance(a)+span).max(1e-8));
    let m1=(d-b)*(span/(span+c.distance(d)).max(1e-8));
    b*(2.0*u*u*u-3.0*u*u+1.0)+m0*(u*u*u-2.0*u*u+u)+c*(-2.0*u*u*u+3.0*u*u)+m1*(u*u*u-u*u)
}

/// Smooth guide sampled at equal arc lengths, so strand thickness, clumping and motion don't
/// depend on how densely control points happened to be placed along a lock.
pub fn resample(points:&[Vec3], samples:usize) -> Vec<Vec3> {
    if points.len()<2 || samples<2 { return points.to_vec(); }
    let dense:Vec<Vec3>=(0..=points.len()*4).map(|i|guide_point(points,i as f32/(points.len()*4) as f32)).collect();
    let mut lengths=vec![0.0f32;dense.len()];
    for i in 1..dense.len() { lengths[i]=lengths[i-1]+dense[i].distance(dense[i-1]); }
    let total=lengths.last().copied().unwrap_or(0.0);
    if total<1e-8 { return vec![points[0];samples]; }
    let mut cursor=1usize;
    (0..samples).map(|i| {
        let distance=total*i as f32/(samples-1) as f32;
        while cursor+1<lengths.len() && lengths[cursor]<distance { cursor+=1; }
        let u=(distance-lengths[cursor-1])/(lengths[cursor]-lengths[cursor-1]).max(1e-8);
        dense[cursor-1].lerp(dense[cursor],u)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn guides_preserve_roots_and_tips_and_never_nan_at_duplicate_points() {
        let p=[Vec3::ZERO,Vec3::ZERO,Vec3::X,Vec3::X+Vec3::Y];
        let a=resample(&p,40); assert_eq!(a[0],p[0]); assert!(a[39].distance(p[3])<1e-6);
        assert!(a.iter().all(|p|p.is_finite())); assert_eq!(a,resample(&p,40));
    }
    #[test] fn strand_segments_have_consistent_arc_length() {
        let p=[Vec3::ZERO,Vec3::new(0.02,0.01,0.0),Vec3::new(0.03,0.15,0.0),Vec3::new(0.02,0.4,0.02)];
        let a=resample(&p,60); let lengths:Vec<f32>=a.windows(2).map(|s|s[0].distance(s[1])).collect();
        let min=lengths.iter().copied().fold(f32::INFINITY,f32::min); let max=lengths.iter().copied().fold(0.0,f32::max);
        assert!(max/min<1.15,"arc spacing {min}..{max}");
    }
}