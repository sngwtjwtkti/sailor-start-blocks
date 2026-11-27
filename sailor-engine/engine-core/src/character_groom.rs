//! Guide-curve geometry shared by every procedural hairstyle. No rendered hair cap.
use glam::Vec3;

/// Two-tier groom controls apply to any guide field; no rendered shell or character-specific mesh is introduced.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GroomSettings {
    pub child_clumps: u32, pub attraction: f32, pub taper: f32, pub child_radius: f32,
    pub frizz: f32, pub curl_turns: f32, pub curl_radius: f32, pub flyaway_share: f32,
}
impl Default for GroomSettings {
    fn default()->Self { Self {child_clumps:4,attraction:0.82,taper:0.75,child_radius:0.0018,
        frizz:0.00035,curl_turns:0.7,curl_radius:0.00055,flyaway_share:0.035} }
}
impl GroomSettings {
    pub fn selected()->Self {
        let mut s=Self::default();
        let number=|name:&str,default:f32,min:f32,max:f32|std::env::var(name).ok().and_then(|v|v.parse::<f32>().ok())
            .filter(|v|v.is_finite()).unwrap_or(default).clamp(min,max);
        s.attraction=number("SAILOR_GROOM_CLUMP",s.attraction,0.0,0.98);
        s.frizz=number("SAILOR_GROOM_FRIZZ",s.frizz,0.0,0.003);
        s.curl_turns=number("SAILOR_GROOM_CURL",s.curl_turns,0.0,20.0);
        s.curl_radius=number("SAILOR_GROOM_CURL_RADIUS",s.curl_radius,0.0,0.015);
        s.flyaway_share=number("SAILOR_GROOM_FLYAWAYS",s.flyaway_share,0.0,0.15);s
    }
}
fn random(seed:u32)->f32 {
    let mut h=seed.wrapping_mul(0x9E3779B9)^0x85EBCA6B;h^=h>>15;h=h.wrapping_mul(0x2C1B3C6D);h^=h>>12;
    (h&65535) as f32/65535.0
}
/// Parallel-transported child clump and fibre offsets. Roots remain anchored; curl/frizz are continuous in arc length.
pub fn child_curve(guide:&[Vec3],root:Vec3,parent:u32,child:u32,seed:u32,s:GroomSettings)->(Vec<Vec3>,bool) {
    if guide.len()<2{return (Vec::new(),false);}
    let initial=(guide[1]-guide[0]).normalize_or(Vec3::Y);
    let mut tangent=initial;let mut axis=initial.any_orthonormal_vector();
    let off=root-guide[0];let along=off.dot(initial);let a=off.dot(axis);let b=off.dot(initial.cross(axis));
    let cs=parent.wrapping_mul(7919)^child.wrapping_mul(977)^0xC1A0;
    let angle=random(cs)*std::f32::consts::TAU;let radius=s.child_radius*(0.45+0.55*random(cs^23));
    let phase=random(seed^17)*std::f32::consts::TAU;let fly=random(seed^0xF1F1)<s.flyaway_share;
    let freq=2.0+random(seed^31)*3.0;
    let points=guide.iter().enumerate().map(|(k,q)|{
        let next=(guide[(k+1).min(guide.len()-1)]-guide[k.saturating_sub(1)]).normalize_or(tangent);
        axis=glam::Quat::from_rotation_arc(tangent,next)*axis;
        axis=(axis-next*axis.dot(next)).normalize_or(next.any_orthonormal_vector());tangent=next;
        let side=tangent.cross(axis);let t=k as f32/(guide.len()-1) as f32;
        let envelope=t*t*(3.0-2.0*t);
        let attraction=(1.0-s.attraction*t.powf(s.taper)).max(0.02);
        let parent_offset=axis*a+side*b+tangent*along;
        let child_offset=(axis*angle.cos()+side*angle.sin())*radius*envelope*(1.0-0.80*t);
        let curl_angle=phase+t*s.curl_turns*std::f32::consts::TAU;
        let curl=(axis*(curl_angle.cos()-phase.cos())+side*(curl_angle.sin()-phase.sin()))*s.curl_radius*envelope;
        let frizz=axis*((phase+t*freq*std::f32::consts::TAU).sin()-phase.sin())*s.frizz*envelope;
        let stray=if fly {(axis*(0.006+0.008*random(seed^11))+side*0.003)*t*t} else {Vec3::ZERO};
        *q+parent_offset*attraction+child_offset+curl+frizz+stray
    }).collect();(points,fly)
}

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
    #[test] fn hierarchical_children_keep_roots_and_form_distinct_subclumps() {
        let guide=resample(&[Vec3::ZERO,Vec3::Y*0.1,Vec3::Y*0.3],60);let root=Vec3::X*0.008;
        let s=GroomSettings {frizz:0.0,curl_radius:0.0,flyaway_share:0.0,..Default::default()};
        let (a,_)=child_curve(&guide,root,3,0,17,s);let (b,_)=child_curve(&guide,root,3,1,17,s);
        assert!((a[0]-root).length()<1e-6);assert!(a[30].distance(b[30])>0.0001);
        assert!(a[59].distance(guide[59])<root.length()*0.4);
        assert_eq!(a,child_curve(&guide,root,3,0,17,s).0);
    }
    #[test] fn groom_flyaways_are_bounded_and_curves_are_finite_through_repeated_controls() {
        let guide=resample(&[Vec3::ZERO,Vec3::ZERO,Vec3::Y*0.15,Vec3::new(0.1,0.2,0.0)],60);
        let s=GroomSettings::default();let mut fly=0;
        for seed in 0..2000 {let (c,f)=child_curve(&guide,Vec3::X*0.003,5,seed%4,seed,s);
            fly+=usize::from(f);assert!(c.iter().all(|p|p.is_finite()));
            assert!(c.iter().zip(&guide).all(|(p,g)|p.distance(*g)<0.025));}
        assert!((20..140).contains(&fly),"flyaways {fly}");
    }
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