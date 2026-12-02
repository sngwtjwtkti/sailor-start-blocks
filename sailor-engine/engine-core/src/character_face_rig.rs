//! Identity-bound sparse morph targets, live CPU evaluation, and explicit export contracts.
//! Skeletal skinning happens after morphing; only changed facial ranges are uploaded.
use crate::{character::{self, Assembly, CharacterParams, Head}, facial_channels::{self, Controls, SparseTarget}, mesh::Vertex};
use glam::Vec3;

fn flip(q:Vec3)->Vec3 {Vec3::new(q.x,q.y,-q.z)}
fn deformable(name:&str)->bool {
    name=="head_skin"||name=="mouth_line"||name=="tongue"||name.starts_with("tooth_")||name.starts_with("gums_")
        ||name.starts_with("eye_")||name.starts_with("cornea_")||name.contains("lashes")||name.starts_with("brow_")||name.starts_with("caruncle_")
}
pub struct PartRig { pub name:String, pub range:std::ops::Range<usize>, base:Vec<Vec3>, targets:Vec<SparseTarget>, tris:Vec<[u32;3]> }
pub struct MeshRig { pub vertices:Vec<Vertex>, pub parts:Vec<PartRig>, l:crate::facs::Landmarks, origin:Vec3, scale:f32, last:Option<Controls> }
impl MeshRig {
    pub fn bake(a:&Assembly,p:&CharacterParams)->Self {
        let body=crate::animation::Rig::humanoid_for(p);let origin=character::head_origin(&body);let (scale,drop)=character::head_scale(p);
        let pivot=origin+Vec3::Y*0.02;
        let local=|q:Vec3|flip(pivot+(q+Vec3::Y*drop-pivot)/scale-origin);
        let l=character::facial_landmarks(&Head::new(*p));
        let parts=a.parts.iter().filter(|part|deformable(&part.name)).map(|part|{
            let range=part.first_vertex as usize..(part.first_vertex+part.vertex_count) as usize;
            let base:Vec<Vec3>=a.vertices[range.clone()].iter().map(|v|local(Vec3::from(v.pos))).collect();
            let targets=if part.name=="head_skin" {facial_channels::ShapeBank::bake(&l,&base).targets} else {
                facial_channels::NAMES.iter().enumerate().map(|(i,name)|{
                    let c=Controls::single(i);SparseTarget{name:(*name).into(),deltas:base.iter().enumerate().filter_map(|(k,q)|{
                        let d=facial_channels::part_point(&l,&part.name,*q,&c)-*q;if d.length_squared()>1e-16 {Some((k as u32,d.to_array()))} else {None}
                    }).collect()}
                }).collect()
            };
            let tris=a.indices[part.first_index as usize..(part.first_index+part.index_count) as usize].chunks_exact(3)
                .map(|t|[t[0]-part.first_vertex,t[1]-part.first_vertex,t[2]-part.first_vertex]).collect();
            PartRig{name:part.name.clone(),range,base,targets,tris}
        }).collect();
        Self{vertices:a.vertices.clone(),parts,l,origin:character::head_transform(p,origin)(origin),scale,last:None}
    }
    pub fn evaluate(&mut self,c:&Controls)->bool {
        if self.last.as_ref()==Some(c) {return false;}
        for part in &self.parts {
            // Eye/jaw components need composed rigid transforms, not linear sums of rotations.
            let posed=if part.name=="head_skin" {
                facial_channels::ShapeBank::apply_targets(&self.l,&part.targets,&part.base,c)
            } else {part.base.iter().map(|q|facial_channels::part_point(&self.l,&part.name,*q,c)).collect()};
            let mut normals=vec![Vec3::ZERO;posed.len()];
            for t in &part.tris {let[a,b,d]=t.map(|i|flip(posed[i as usize]));let n=(b-a).cross(d-a);for i in t {normals[*i as usize]+=n;}}
            for ((v,q),n) in self.vertices[part.range.clone()].iter_mut().zip(posed).zip(normals) {
                v.pos=(self.origin+flip(q)*self.scale).to_array();v.normal=n.normalize_or(Vec3::Y).to_array();
            }
        }
        self.last=Some(c.clone());true
    }
}

#[derive(Clone)] pub struct FacialClip { pub frames:Vec<(f32,Controls)>, pub looping:bool }
impl FacialClip {
    pub fn sample(&self,time:f32)->Controls {
        let Some((duration,_))=self.frames.last() else {return Controls::default();};
        let t=if self.looping&&*duration>0.0 {time.max(0.0).rem_euclid(*duration)} else {time.clamp(0.0,*duration)};
        for pair in self.frames.windows(2) {let [(a,x),(b,y)]=pair else {continue};if t>=*a&&t<=*b {
            let k=if b>a {(t-a)/(b-a)}else{1.0};return Controls(std::array::from_fn(|i|x.0[i]+(y.0[i]-x.0[i])*k));}}
        self.frames.last().map_or_else(Controls::default,|f|f.1.clone())
    }
    pub fn selected()->Option<Self> {
        let mode=crate::envx::var("SAILOR_FACE_ANIMATION").ok()?;
        let active=match mode.as_str(){"blink"=>"eyeBlinkLeft=1,eyeBlinkRight=1","smile"=>"mouthSmileLeft=1,mouthSmileRight=1,cheekSquintLeft=0.4,cheekSquintRight=0.4",
            "talk"=>"jawOpen=0.6,mouthFunnel=0.35",_=>return None};
        Some(Self{frames:vec![(0.0,Controls::default()),(0.6,Controls::parse(active).ok()?),(1.2,Controls::default())],looping:true})
    }
}

pub fn export(a:&Assembly,g:&Assembly,p:&CharacterParams,dir:&std::path::Path)->Result<Vec<String>,String> {
    std::fs::create_dir_all(dir).map_err(|e|e.to_string())?;
    let mut names=Vec::new();let rig=crate::animation::Rig::humanoid_for(p);
    let mut parts=Vec::new();
    for src in [a,g] { let r=MeshRig::bake(src,p);
        for part in &r.parts {
            let targets:Vec<SparseTarget>=part.targets.iter().map(|t|SparseTarget{name:t.name.clone(),deltas:t.deltas.iter()
                .map(|(i,d)|(*i,(flip(Vec3::from(*d))*r.scale).to_array())).collect()}).collect();
            let name=format!("{}.morphs.json",part.name);
            let data=serde_json::json!({"version":1,"space":"mesh_bind_metres","vertex_count":part.base.len(),"targets":targets});
            std::fs::write(dir.join(&name),serde_json::to_vec(&data).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
            parts.push(serde_json::json!({"part":part.name,"morphs":name}));names.push(name);
        }
    }
    let joints:Vec<_>=rig.joints.iter().enumerate().map(|(i,j)|serde_json::json!({"index":i,"parent":j.parent,"bind_local":j.local_bind.to_cols_array(),"inverse_bind":j.inverse_bind.to_cols_array()})).collect();
    let doc=serde_json::json!({"version":1,"channel_standard":"ARKit-compatible-52 (not FACS)","channels":facial_channels::NAMES.to_vec(),
        "joints":joints,"parts":parts,"correctives":["jawOpen × mouthSmile: corner attenuation","mouthPucker × mouthFunnel: volume attenuation","jawOpen × mouthClose: lip contact","eyeBlink × cheekSquint: lower-lid compression"],
        "limits":"Runtime contact correctives are not encoded as independent linear morph targets; use the Sailor evaluator for combinations. No global self-collision guarantee."});
    std::fs::write(dir.join("facial_rig.json"),serde_json::to_vec_pretty(&doc).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;names.push("facial_rig.json".into());Ok(names)
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn facial_animation_interpolates_and_freezes_when_simulation_time_stops() {
        let clip=FacialClip{frames:vec![(0.0,Controls::default()),(1.0,Controls::parse("jawOpen=1").unwrap())],looping:false};
        assert_eq!(clip.sample(0.5).get("jawOpen"),0.5);assert_eq!(clip.sample(0.5),clip.sample(0.5));assert_eq!(clip.sample(2.0).get("jawOpen"),1.0);
    }
    #[test] fn all_52_channels_evaluate_on_three_actual_identities_with_stable_topology() {
        for p in [CharacterParams::STYLIZED,CharacterParams::REALISTIC,CharacterParams::from_seed(27)] {
            let h=Head::new(p);let(base,_,tris)=character::cage_surface(&h,character::Expression::default());
            let points:Vec<Vec3>=base.iter().map(|q|flip(*q)).collect();let l=character::facial_landmarks(&h);
            let bank=facial_channels::ShapeBank::bake(&l,&points);
            let crown=(0..points.len()).max_by(|a,b|points[*a].y.total_cmp(&points[*b].y)).unwrap();
            for i in 0..52 {let out=bank.apply(&points,&Controls::single(i));assert_eq!(out.len(),points.len());
                assert!(out.iter().all(|q|q.is_finite()),"{} non-finite",facial_channels::NAMES[i]);
                assert!((out[crown]-points[crown]).length()<1e-5,"{} changed cranium",facial_channels::NAMES[i]);
                for t in &tris {let[a,b,c]=t.map(|k|out[k as usize]);assert!((b-a).cross(c-a).length_squared()>1e-22,"{} degenerated a triangle",facial_channels::NAMES[i]);}
            }
        }
    }
    #[test] fn real_character_rig_changes_jaw_parts_and_exports_all_52_sparse_targets() {
        let p=CharacterParams::STYLIZED;let(a,g)=character::generate_controlled(&p,character::Expression::default(),&Controls::default());
        let mut r=MeshRig::bake(&a,&p);let tooth=a.part_named("tooth_lower_l_0").unwrap();let i=tooth.first_vertex as usize;let rest=Vec3::from(r.vertices[i].pos);
        let c=Controls::parse("jawOpen=0.8").unwrap();assert!(r.evaluate(&c));assert!(!r.evaluate(&c));assert!(Vec3::from(r.vertices[i].pos).distance(rest)>0.01);
        let d=std::env::temp_dir().join(format!("sailor-face-rig-{}",std::process::id()));let files=export(&a,&g,&p,&d).unwrap();assert!(files.contains(&"facial_rig.json".into()));
        let data:serde_json::Value=serde_json::from_slice(&std::fs::read(d.join("head_skin.morphs.json")).unwrap()).unwrap();
        assert_eq!(data["targets"].as_array().unwrap().len(),52);
        let tongue:serde_json::Value=serde_json::from_slice(&std::fs::read(d.join("tongue.morphs.json")).unwrap()).unwrap();assert!(!tongue["targets"][51]["deltas"].as_array().unwrap().is_empty());
        std::fs::remove_dir_all(d).unwrap();
    }
}