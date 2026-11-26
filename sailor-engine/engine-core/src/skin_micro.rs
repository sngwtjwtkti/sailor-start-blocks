//! Continuous bind-space micro relief. Metres throughout; no high-frequency pigment noise.
//! CPU map baking and shader sampling share the same cellular pore/hash functions.
use glam::Vec3;
fn hash(x:i32,y:i32,z:i32,seed:u32)->f32 {
    let mut h=(x as u32).wrapping_mul(374761393)^(y as u32).wrapping_mul(668265263)^(z as u32).wrapping_mul(2246822519)^seed;
    h=(h^(h>>13)).wrapping_mul(1274126177); (h&65535) as f32/65535.0
}
pub fn relief(p:Vec3,lips:bool)->f32 {
    if lips {return -0.000018*(0.5+0.5*(p.x*18000.0+(p.y*1600.0).sin()*0.7).sin()).powi(8);}
    let q=p*2200.0; let cell=q.floor(); let mut nearest=4.0f32;
    for x in -1..=1 {for y in -1..=1 {for z in -1..=1 {
        let (a,b,c)=(cell.x as i32+x,cell.y as i32+y,cell.z as i32+z);
        let centre=Vec3::new(a as f32+hash(a,b,c,31),b as f32+hash(a,b,c,47),c as f32+hash(a,b,c,59));
        nearest=nearest.min(q.distance_squared(centre));
    }}}
    -0.000012*(-nearest*24.0).exp()
}
/// Exported maps are high-frequency detail supplements, not sculpted vector displacement.
pub fn write_maps(dir:&std::path::Path,positions:&[Vec3],lips:&[bool],width:u32,height:u32)->Result<(),String> {
    if positions.len()!=(width*height) as usize||lips.len()!=positions.len(){return Err("micro map dimensions do not match".into());}
    let mut displacement=image::ImageBuffer::<image::Luma<u16>,Vec<u16>>::new(width,height);
    let mut normal=image::RgbImage::new(width,height);
    let e=0.00001;
    for y in 0..height {for x in 0..width {let i=(y*width+x) as usize; let p=positions[i]; let lip=lips[i];
        let h=relief(p,lip); displacement.put_pixel(x,y,image::Luma([((h/0.00004+0.5).clamp(0.0,1.0)*65535.0) as u16]));
        let dx=(relief(p+Vec3::X*e,lip)-relief(p-Vec3::X*e,lip))/(2.0*e);
        let dy=(relief(p+Vec3::Y*e,lip)-relief(p-Vec3::Y*e,lip))/(2.0*e);
        let n=Vec3::new(-dx,-dy,1.0).normalize();
        normal.put_pixel(x,y,image::Rgb(n.to_array().map(|v|((v*0.5+0.5)*255.0).round() as u8)));
    }}
    displacement.save(dir.join("head_skin_micro_displacement.png")).map_err(|e|e.to_string())?;
    normal.save(dir.join("head_skin_micro_normal.png")).map_err(|e|e.to_string())
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn pores_are_continuous_in_bind_space_bounded_and_repeatable() {
        for i in 0..100 {let p=Vec3::new(i as f32*0.000071,0.025,-0.085);
            let h=relief(p,false);assert!(h>=-0.000012&&h<=0.0); assert_eq!(h,relief(p,false));
            assert!((h-relief(p+Vec3::X*1e-7,false)).abs()<1e-6);}
    }
    #[test] fn lip_grooves_run_vertically_and_differ_from_skin_pores() {
        let p=Vec3::new(0.005,0.02,-0.08); let dx=(relief(p+Vec3::X*0.0001,true)-relief(p,true)).abs();
        let dy=(relief(p+Vec3::Y*0.0001,true)-relief(p,true)).abs(); assert!(dx>dy*2.0);
        assert_ne!(relief(p,true),relief(p,false));
    }
}