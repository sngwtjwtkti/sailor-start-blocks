//! 52 ARKit-compatible controls, NOT 52 FACS action units. Targets are engine-authored
//! anatomical displacement fields baked sparsely on the actual identity mesh.
//! This is not a scanned/calibrated commercial facial performance library.
use crate::facs::{delta, Au, Landmarks, Unit};
use glam::{Quat, Vec3};
use serde::{Serialize, Deserialize};

pub const NAMES: [&str;52] = [
    "eyeBlinkLeft","eyeLookDownLeft","eyeLookInLeft","eyeLookOutLeft","eyeLookUpLeft","eyeSquintLeft","eyeWideLeft",
    "eyeBlinkRight","eyeLookDownRight","eyeLookInRight","eyeLookOutRight","eyeLookUpRight","eyeSquintRight","eyeWideRight",
    "jawForward","jawLeft","jawRight","jawOpen","mouthClose","mouthFunnel","mouthPucker","mouthLeft","mouthRight",
    "mouthSmileLeft","mouthSmileRight","mouthFrownLeft","mouthFrownRight","mouthDimpleLeft","mouthDimpleRight",
    "mouthStretchLeft","mouthStretchRight","mouthRollLower","mouthRollUpper","mouthShrugLower","mouthShrugUpper",
    "mouthPressLeft","mouthPressRight","mouthLowerDownLeft","mouthLowerDownRight","mouthUpperUpLeft","mouthUpperUpRight",
    "browDownLeft","browDownRight","browInnerUp","browOuterUpLeft","browOuterUpRight",
    "cheekPuff","cheekSquintLeft","cheekSquintRight","noseSneerLeft","noseSneerRight","tongueOut"
];
#[derive(Clone,Debug,PartialEq)]
pub struct Controls(pub [f32;52]);
impl Default for Controls { fn default()->Self { Self([0.0;52]) } }
impl Controls {
    pub fn parse(s:&str)->Result<Self,String> {
        let mut c=Self::default();
        for field in s.split(',').map(str::trim).filter(|s|!s.is_empty()) {
            let (name,value)=field.split_once('=').ok_or_else(||format!("expected channel=weight: {field}"))?;
            let i=NAMES.iter().position(|n|*n==name.trim()).ok_or_else(||format!("unknown facial channel: {name}"))?;
            let w:f32=value.trim().parse().map_err(|_|format!("invalid weight: {value}"))?;
            if !w.is_finite() { return Err("facial weights must be finite".into()); }
            c.0[i]=w.clamp(0.0,1.0);
        }
        Ok(c)
    }
    pub fn selected()->Self { crate::envx::var("SAILOR_FACE_CHANNELS").ok().and_then(|s|Self::parse(&s).ok()).unwrap_or_default() }
    pub fn get(&self,name:&str)->f32 { NAMES.iter().position(|n|*n==name).map_or(0.0,|i|self.0[i].clamp(0.0,1.0)) }
    pub fn neutral(&self)->bool { self.0.iter().all(|w|*w==0.0) }
    pub fn single(i:usize)->Self { let mut c=Self::default(); if let Some(w)=c.0.get_mut(i) {*w=1.0;} c }
}
fn fall(q:Vec3,c:Vec3,r:Vec3)->f32 { (-2.0*((q-c)/r).length_squared()).exp() }
fn sided(q:Vec3,s:f32)->f32 { if s==0.0 {1.0} else {(0.5+0.5*(q.x*s/0.002).tanh()).clamp(0.0,1.0)} }
pub fn jaw_point(l:&Landmarks,q:Vec3,c:&Controls)->Vec3 {
    let w=l.mouth_half_width;
    let hinge=l.mouth+Vec3::new(0.0,w*2.0,-w*4.0);
    hinge+Quat::from_rotation_x(c.get("jawOpen")*0.30)*(q-hinge)
        +Vec3::new((c.get("jawRight")-c.get("jawLeft"))*w*0.22,0.0,c.get("jawForward")*w*0.35)
}
/// The +Z face coordinate convention matches facs.rs; character.rs mirrors at its boundary.
pub fn target(l:&Landmarks,i:usize,q:Vec3)->Vec3 {
    let Some(&name)=NAMES.get(i) else {return Vec3::ZERO};
    let s=if name.ends_with("Left") {-1.0} else if name.ends_with("Right") {1.0} else {0.0};
    let side=s as i8; let w=l.mouth_half_width; let er=l.eye_radius; let m=l.mouth;
    let au=match name {
        "eyeBlinkLeft"|"eyeBlinkRight"=>Some(Au::EyesClosed),
        "eyeWideLeft"|"eyeWideRight"=>Some(Au::UpperLidRaise),
        "mouthSmileLeft"|"mouthSmileRight"=>Some(Au::LipCornerPull),
        "mouthFrownLeft"|"mouthFrownRight"=>Some(Au::LipCornerDepress),
        "browDownLeft"|"browDownRight"=>Some(Au::BrowLower),
        "browInnerUp"=>Some(Au::InnerBrowRaise),
        "browOuterUpLeft"|"browOuterUpRight"=>Some(Au::OuterBrowRaise),
        "cheekSquintLeft"|"cheekSquintRight"=>Some(Au::CheekRaise),
        "noseSneerLeft"|"noseSneerRight"=>Some(Au::NoseWrinkle), _=>None
    };
    if let Some(au)=au {return delta(l,Unit{au,side},q);}
    let lip=fall(q,m,Vec3::new(w*1.5,w*0.60,w*1.5));
    let corner=m+Vec3::X*s*w;
    let k=fall(q,corner,Vec3::new(w*0.70,w*0.70,w*1.2))*sided(q,s);
    let upper=(0.5+0.5*((q.y-m.y)/(w*0.10)).tanh()).clamp(0.0,1.0);
    let lower=1.0-upper;
    // Lips get an almost rigid jaw handover; broad cheek falloff previously folded the thin mouth bag.
    let jaw=(0.5+0.5*((m.y-q.y)/(w*0.075)).tanh())
        *(-((q.x/(w*4.0)).powi(4))).exp()
        * (0.5+0.5*((m.y+w*2.5-q.y)/(w*0.8)).tanh());
    match name {
        "jawOpen"|"jawForward"|"jawLeft"|"jawRight"=>{let c=Controls::single(i); (jaw_point(l,q,&c)-q)*jaw},
        "mouthClose"=>-Vec3::Y*(q.y-m.y).signum()*w*0.18*lip,
        "mouthFunnel"=>Vec3::new(-q.x*0.22,(q.y-m.y)*0.25,w*0.25)*lip,
        "mouthPucker"=>Vec3::new(-q.x*0.35,-(q.y-m.y)*0.20,w*0.40)*lip,
        "mouthLeft"=>-Vec3::X*w*0.22*lip,
        "mouthRight"=>Vec3::X*w*0.22*lip,
        "mouthDimpleLeft"|"mouthDimpleRight"=>Vec3::new(s*w*0.07,0.0,-w*0.14)*k,
        "mouthStretchLeft"|"mouthStretchRight"=>Vec3::X*s*w*0.30*k,
        "mouthRollLower"=>Vec3::new(0.0,w*0.11,-w*0.20)*lip*lower,
        "mouthRollUpper"=>Vec3::new(0.0,-w*0.11,-w*0.20)*lip*upper,
        "mouthShrugLower"=>Vec3::Y*w*0.22*lip*lower,
        "mouthShrugUpper"=>Vec3::Y*w*0.20*lip*upper,
        "mouthPressLeft"|"mouthPressRight"=>Vec3::new(0.0,-(q.y-m.y)*0.25,w*0.05)*lip*sided(q,s),
        "mouthLowerDownLeft"|"mouthLowerDownRight"=>-Vec3::Y*w*0.30*lip*lower*sided(q,s),
        "mouthUpperUpLeft"|"mouthUpperUpRight"=>Vec3::Y*w*0.28*lip*upper*sided(q,s),
        "cheekPuff"=>{let mut d=Vec3::ZERO; for s in [-1.0,1.0] {
            let c=m+Vec3::new(s*w*2.5,w*0.7,-w*0.8);
            d+=Vec3::new(s*w*0.23,0.0,w*0.24)*fall(q,c,Vec3::new(w*1.6,w*1.8,w*3.0)); } d},
        n if n.starts_with("eye")=>{let e=l.eyes[if s<0.0 {0}else{1}]; let k=fall(q,e+Vec3::Z*er*0.7,Vec3::new(er*1.4,er*0.9,er))*sided(q,s);
            if n.contains("Squint") { Vec3::Y * -(q.y-e.y).signum()*er*0.15*k }
            else if n.contains("Up") {Vec3::Y*er*0.12*k}
            else if n.contains("Down") {-Vec3::Y*er*0.12*k}
            else {Vec3::X*s*er*0.10*k*if n.contains("In") {-1.0}else{1.0}} },
        "tongueOut"=>Vec3::ZERO, // rigid/soft tongue part, never facial skin
        _=>Vec3::ZERO,
    }
}

#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct SparseTarget { pub name:String, pub deltas:Vec<(u32,[f32;3])> }
pub struct ShapeBank { pub targets:Vec<SparseTarget>, pub landmarks:Landmarks }
impl ShapeBank {
    pub fn bake(l:&Landmarks,base:&[Vec3])->Self {
        Self {landmarks:*l,targets:NAMES.iter().enumerate().map(|(i,name)|SparseTarget {name:(*name).into(),deltas:base.iter().enumerate()
            .filter_map(|(k,q)|{let d=target(l,i,*q); if d.length_squared()>1e-16 {Some((k as u32,d.to_array()))}else{None}}).collect()}).collect()}
    }
    pub fn apply(&self,base:&[Vec3],c:&Controls)->Vec<Vec3> {
        Self::apply_targets(&self.landmarks,&self.targets,base,c)
    }
    pub fn apply_targets(l:&Landmarks,targets:&[SparseTarget],base:&[Vec3],c:&Controls)->Vec<Vec3> {
        let mut out=base.to_vec();
        for (i,t) in targets.iter().enumerate() {let mut w=c.0[i]; if !w.is_finite(){w=0.0;} w=w.clamp(0.0,1.0);
            if t.name.starts_with("mouthSmile") { w*=1.0-0.4*c.get("jawOpen"); }
            if t.name=="mouthFunnel" { w*=1.0-0.5*c.get("mouthPucker"); }
            for (k,d) in &t.deltas {if let Some(q)=out.get_mut(*k as usize){*q+=Vec3::from(*d)*w;}}
        }
        for (q,b) in out.iter_mut().zip(base) {
            *q=correct(l,*b,*q,c);
        }
        out
    }
}
/// Combination in-betweens plus local contact constraints; this is not general mesh self-collision.
pub fn correct(l:&Landmarks,b:Vec3,mut q:Vec3,c:&Controls)->Vec3 {
    if c.neutral() { return q; }
    let w=l.mouth_half_width; let m=l.mouth;
    let close=c.get("mouthClose")*c.get("jawOpen");
    let k=fall(b,m,Vec3::new(w*1.3,w*0.65,w*1.5));
    q.y+=(m.y-q.y)*close*k*0.85;
    for (e,side) in l.eyes.iter().zip(["Left","Right"]) {
        let blink=c.get(&format!("eyeBlink{side}")); let cheek=c.get(&format!("cheekSquint{side}"));
        let lower=fall(b,*e+Vec3::new(0.0,-l.eye_radius*0.6,l.eye_radius*0.65),Vec3::splat(l.eye_radius*0.65));
        q.y-=lower*blink*cheek*l.eye_radius*0.08;
        // Only vertices on the outer lid are constrained: leave intentional socket interior alone.
        let d=b-*e; let rr=l.eye_radius;
        if d.z>rr*0.20 && d.length()>rr*0.96 && d.length()<rr*1.28 {
            let v=q-*e; if v.length()<rr*1.005 {q=*e+v.normalize_or(Vec3::Z)*rr*1.005;}
        }
    }
    // Bound extreme stacked fields to protect identity and numerical stability.
    let d=q-b; let max=l.eye_radius.max(w)*0.85;
    if d.length()>max {q=b+d.normalize()*max;}
    q
}

/// Separate eye parts rotate rigidly; jaw-bound teeth/gums and tongue share the jaw hinge.
pub fn part_point(l:&Landmarks,name:&str,q:Vec3,c:&Controls)->Vec3 {
    if name=="mouth_line" && c.get("jawOpen")>0.0 {
        // The neutral parting-line tube must not stretch into a second lip loop across an open mouth.
        return q-Vec3::Z*l.mouth_half_width*2.0*c.get("jawOpen");
    }
    if name.starts_with("tooth_upper")||name=="gums_upper" {return q;}
    if name.starts_with("tooth_lower")||name=="gums_lower"||name=="tongue" {
        let mut p=q;
        if name=="tongue" {p.z+=c.get("tongueOut")*l.mouth_half_width*1.6; p.y+=c.get("tongueOut")*l.mouth_half_width*0.12;}
        return jaw_point(l,p,c);
    }
    let eye=if name.ends_with("_l") {Some(0)}else if name.ends_with("_r"){Some(1)}else{None};
    if (name.starts_with("eye_")||name.starts_with("cornea_")) && eye.is_some() {
        let i=eye.unwrap_or(0); let side=if i==0{"Left"}else{"Right"}; let s=if i==0{-1.0}else{1.0};
        let yaw=(c.get(&format!("eyeLookOut{side}"))-c.get(&format!("eyeLookIn{side}")))*s*0.38;
        let pitch=(c.get(&format!("eyeLookDown{side}"))-c.get(&format!("eyeLookUp{side}")))*0.30;
        return l.eyes[i]+Quat::from_rotation_y(yaw)*Quat::from_rotation_x(pitch)*(q-l.eyes[i]);
    }
    let mut p=q; for i in 0..52 { if c.0[i]>0.0 {p+=target(l,i,q)*c.0[i].clamp(0.0,1.0);} }
    correct(l,q,p,c)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lm()->Landmarks { Landmarks {eyes:[Vec3::new(-0.04,0.11,0.07),Vec3::new(0.04,0.11,0.07)],eye_radius:0.024,nose_tip:Vec3::new(0.0,0.08,0.1),mouth:Vec3::new(0.0,0.05,0.085),mouth_half_width:0.016,chin:Vec3::new(0.0,0.01,0.07)} }
    #[test] fn channels_are_exactly_the_52_unique_arkit_names_and_reject_bad_controls() {
        assert_eq!(NAMES.iter().collect::<std::collections::BTreeSet<_>>().len(),52);
        assert!(Controls::parse("eyeBlinkLeft=NaN").is_err()); assert!(Controls::parse("fake=1").is_err());
        assert_eq!(Controls::parse("jawOpen=2").unwrap().get("jawOpen"),1.0);
    }
    #[test] fn every_channel_moves_its_intended_surface_not_just_a_catalogue_entry() {
        let l=lm(); let mut points=Vec::new();
        for x in -35..=35 {for y in 0..75 {points.push(Vec3::new(x as f32*0.002,y as f32*0.002,0.085));}}
        for i in 0..52 {let c=Controls::single(i);
            let name=if NAMES[i]=="tongueOut" {"tongue"}else{"head_skin"};
            let max=points.iter().map(|q|(part_point(&l,name,*q,&c)-*q).length()).fold(0.0,f32::max);
            assert!(max>1e-5,"{} has no real deformation",NAMES[i]);}
    }
    #[test] fn sparse_baking_matches_evaluation_and_zero_weights_preserve_identity() {
        let l=lm(); let base=vec![l.mouth+Vec3::X*0.016,l.chin,Vec3::new(0.0,0.19,0.07)];
        let bank=ShapeBank::bake(&l,&base); assert_eq!(bank.apply(&base,&Controls::default()),base);
        let c=Controls::parse("mouthSmileLeft=0.7,jawOpen=0.5").unwrap(); let out=bank.apply(&base,&c);
        assert!(out.iter().all(|q|q.is_finite())); assert!((out[2]-base[2]).length()<1e-5);
        assert_eq!(serde_json::to_string(&bank.targets).unwrap(),serde_json::to_string(&ShapeBank::bake(&l,&base).targets).unwrap());
    }
    #[test] fn upper_teeth_stay_fixed_while_lower_teeth_and_tongue_move() {
        let l=lm(); let q=l.mouth; let c=Controls::parse("jawOpen=1,tongueOut=1").unwrap();
        assert_eq!(part_point(&l,"tooth_upper_l_0",q,&c),q);
        assert!((part_point(&l,"tooth_lower_l_0",q,&c)-q).length()>0.01);
        assert!(part_point(&l,"tongue",q,&c).z>part_point(&l,"tooth_lower_l_0",q,&c).z+0.01);
    }
    #[test] fn blink_cheek_combination_preserves_outer_lid_contact() {
        let l=lm();let p=l.eyes[0]+Vec3::new(0.0,l.eye_radius*0.55,l.eye_radius*0.85);
        let c=Controls::parse("eyeBlinkLeft=1,cheekSquintLeft=1").unwrap();
        let out=part_point(&l,"head_skin",p,&c);assert!(out.distance(l.eyes[0])>=l.eye_radius*1.005-1e-6);
    }
}