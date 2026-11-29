use crate::forge::assemble::forge;
use crate::forge::routes::Quality;
pub fn run(prompt: &str) {
    let f = forge(prompt, Quality::default()).expect("forge");
    println!("archetype {:?} head {:?}", f.spec.archetype, f.plan.head);
    for (i, s) in f.plan.segments.iter().enumerate() { println!("{i} {} part={} a={:?} b={:?} r={:.3}/{:.3}", s.name, s.part, s.a, s.b, s.r0, s.r1); }
    let m = f.bundle.mesh.as_ref().unwrap();
    println!("verts {} tris {} parts {}", m.positions.len(), m.indices.len()/3, f.bundle.parts.len());
    let (mut lo, mut hi) = ([1e9f32;3], [-1e9f32;3]);
    for p in &m.positions { for k in 0..3 { lo[k]=lo[k].min(p[k]); hi[k]=hi[k].max(p[k]); } }
    println!("bbox {:?} {:?}", lo, hi);
}
