//! ASCII FBX 7.4 writer for a skinned body: mesh, skeleton (LimbNode), skin clusters with bind matrices, optional animation.
//! Units: the engine uses metres; the file is written in centimetres (UnitScaleFactor 1), Y up. Rotation order XYZ.
//! Validated here by the structural reader in the tests (brace balance, array lengths, connection targets). It has NOT been
//! opened in Blender/Unity/Unreal from this environment; treat the first import into those as the real validation.
use crate::anny_import::BodyData;
use crate::body_rig::{world, Pose};
use glam::{EulerRot, Quat};
use std::fmt::Write;

const KTIME: f64 = 46_186_158_000.0; // FBX ticks per second

fn arr_f(v: &[f64]) -> String { v.iter().map(|x| format!("{x:.6}")).collect::<Vec<_>>().join(",") }
fn uv_block(uv: Option<&[[f32; 2]]>) -> String {
    let Some(uv) = uv else { return String::new() };
    let flat: Vec<f64> = uv.iter().flat_map(|u| [u[0] as f64, u[1] as f64]).collect();
    format!("\n\t\tLayerElementUV: 0 {{\n\t\t\tVersion: 101\n\t\t\tName: \"UVMap\"\n\t\t\tMappingInformationType: \"ByVertice\"\n\t\t\tReferenceInformationType: \"Direct\"\n\t\t\tUV: *{} {{\n\t\t\t\ta: {}\n\t\t\t}}\n\t\t}}\n\t\tLayer: 0 {{\n\t\t\tVersion: 100\n\t\t\tLayerElement:  {{\n\t\t\t\tType: \"LayerElementUV\"\n\t\t\t\tTypedIndex: 0\n\t\t\t}}\n\t\t}}", flat.len(), arr_f(&flat))
}
fn arr_i(v: &[i64]) -> String { v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",") }

pub fn export(b: &BodyData, name: &str, clip: Option<(&[Pose], f32)>) -> String { export_ex(b, name, clip, None, None) }

/// `uv`: one UV per vertex. `texture`: relative file name of the base-colour texture (written next to the FBX by the caller).
pub fn export_ex(b: &BodyData, name: &str, clip: Option<(&[Pose], f32)>, uv: Option<&[[f32; 2]]>, texture: Option<&str>) -> String {
    let cm = 100.0f64;
    let mut o = String::new();
    let (mesh_id, geo_id, skin_id) = (1_000_000i64, 1_000_001i64, 1_000_002i64);
    let bone_id = |i: usize| 2_000_000i64 + i as i64;
    let attr_id = |i: usize| 3_000_000i64 + i as i64;
    let cl_id = |i: usize| 4_000_000i64 + i as i64;
    let n = b.bones.len();
    writeln!(o, "; FBX 7.4.0 project file\nFBXHeaderExtension:  {{\n\tFBXHeaderVersion: 1003\n\tFBXVersion: 7400\n\tCreator: \"Sailor Engine\"\n}}").unwrap();
    writeln!(o, "GlobalSettings:  {{\n\tVersion: 1000\n\tProperties70:  {{\n\t\tP: \"UpAxis\", \"int\", \"Integer\", \"\",1\n\t\tP: \"UpAxisSign\", \"int\", \"Integer\", \"\",1\n\t\tP: \"FrontAxis\", \"int\", \"Integer\", \"\",2\n\t\tP: \"FrontAxisSign\", \"int\", \"Integer\", \"\",1\n\t\tP: \"CoordAxis\", \"int\", \"Integer\", \"\",0\n\t\tP: \"CoordAxisSign\", \"int\", \"Integer\", \"\",1\n\t\tP: \"UnitScaleFactor\", \"double\", \"Number\", \"\",1\n\t}}\n}}").unwrap();
    let anim_curves = clip.map_or(0, |_| n * 3);
    writeln!(o, "Definitions:  {{\n\tVersion: 100\n\tCount: {}\n\tObjectType: \"Model\" {{ Count: {} }}\n\tObjectType: \"Geometry\" {{ Count: 1 }}\n\tObjectType: \"Deformer\" {{ Count: {} }}\n\tObjectType: \"NodeAttribute\" {{ Count: {} }}\n\tObjectType: \"AnimationCurve\" {{ Count: {} }}\n}}",
        1 + 1 + 1 + n + n + n + anim_curves, n + 1, n + 1, n, anim_curves).unwrap();
    writeln!(o, "Objects:  {{").unwrap();
    // geometry
    let verts: Vec<f64> = b.positions.iter().flat_map(|p| p.iter().map(|x| *x as f64 * cm)).collect();
    let idx: Vec<i64> = b.indices.chunks(3).flat_map(|t| [t[0] as i64, t[1] as i64, -(t[2] as i64) - 1]).collect();
    writeln!(o, "\tGeometry: {geo_id}, \"Geometry::{name}\", \"Mesh\" {{\n\t\tVertices: *{} {{\n\t\t\ta: {}\n\t\t}}\n\t\tPolygonVertexIndex: *{} {{\n\t\t\ta: {}\n\t\t}}\n\t\tGeometryVersion: 124{}\n\t}}", verts.len(), arr_f(&verts), idx.len(), arr_i(&idx), uv_block(uv)).unwrap();
    writeln!(o, "\tModel: {mesh_id}, \"Model::{name}\", \"Mesh\" {{\n\t\tVersion: 232\n\t\tProperties70:  {{\n\t\t\tP: \"Lcl Translation\", \"Lcl Translation\", \"\", \"A\",0,0,0\n\t\t}}\n\t}}").unwrap();
    // bones
    for (i, bone) in b.bones.iter().enumerate() {
        let local: [f64; 3] = match bone.parent { Some(p) => std::array::from_fn(|k| (bone.head[k] - b.bones[p].head[k]) as f64 * cm), None => std::array::from_fn(|k| bone.head[k] as f64 * cm) };
        writeln!(o, "\tNodeAttribute: {}, \"NodeAttribute::{}\", \"LimbNode\" {{\n\t\tTypeFlags: \"Skeleton\"\n\t}}", attr_id(i), bone.name).unwrap();
        writeln!(o, "\tModel: {}, \"Model::{}\", \"LimbNode\" {{\n\t\tVersion: 232\n\t\tProperties70:  {{\n\t\t\tP: \"RotationOrder\", \"enum\", \"\", \"\",0\n\t\t\tP: \"Lcl Translation\", \"Lcl Translation\", \"\", \"A\",{:.6},{:.6},{:.6}\n\t\t\tP: \"Lcl Rotation\", \"Lcl Rotation\", \"\", \"A\",0,0,0\n\t\t}}\n\t}}", bone_id(i), bone.name, local[0], local[1], local[2]).unwrap();
    }
    // skin: one cluster per bone with its vertices
    writeln!(o, "\tDeformer: {skin_id}, \"Deformer::Skin\", \"Skin\" {{\n\t\tVersion: 101\n\t\tLink_DeformAcuracy: 50\n\t}}").unwrap();
    let wmat = world(b, &Pose::rest(b));
    let weighted: Vec<bool> = (0..n).map(|i| b.skin.iter().any(|s| s.iter().any(|(j, w)| *j as usize == i && *w > 0.0))).collect();
    for i in 0..n {
        let (mut vi, mut w) = (vec![], vec![]);
        for (v, infl) in b.skin.iter().enumerate() { for (j, wt) in infl { if *j as usize == i && *wt > 0.0 { vi.push(v as i64); w.push(*wt as f64); } } }
        if vi.is_empty() { continue; } // bones that move no vertices get no cluster
        let link = wmat[i].to_cols_array().iter().enumerate().map(|(k, x)| if k >= 12 && k < 15 { *x as f64 * cm } else { *x as f64 }).collect::<Vec<_>>();
        let inv = wmat[i].inverse().to_cols_array().iter().enumerate().map(|(k, x)| if k >= 12 && k < 15 { *x as f64 * cm } else { *x as f64 }).collect::<Vec<_>>();
        writeln!(o, "\tDeformer: {}, \"SubDeformer::{}\", \"Cluster\" {{\n\t\tVersion: 100\n\t\tIndexes: *{} {{\n\t\t\ta: {}\n\t\t}}\n\t\tWeights: *{} {{\n\t\t\ta: {}\n\t\t}}\n\t\tTransform: *16 {{\n\t\t\ta: {}\n\t\t}}\n\t\tTransformLink: *16 {{\n\t\t\ta: {}\n\t\t}}\n\t}}",
            cl_id(i), b.bones[i].name, vi.len(), arr_i(&vi), w.len(), arr_f(&w), arr_f(&inv), arr_f(&link)).unwrap();
    }
    if let Some(tex) = texture {
        writeln!(o, "\tMaterial: 8000000, \"Material::{name}Mat\", \"\" {{\n\t\tVersion: 102\n\t\tShadingModel: \"lambert\"\n\t\tProperties70:  {{\n\t\t\tP: \"DiffuseColor\", \"Color\", \"\", \"A\",1,1,1\n\t\t}}\n\t}}").unwrap();
        writeln!(o, "\tTexture: 8000001, \"Texture::{name}Tex\", \"\" {{\n\t\tType: \"TextureVideoClip\"\n\t\tVersion: 202\n\t\tFileName: \"{tex}\"\n\t\tRelativeFilename: \"{tex}\"\n\t}}").unwrap();
    }
    // animation: Euler XYZ degrees per bone, plus root translation on the root bone
    if let Some((poses, fps)) = clip {
        writeln!(o, "\tAnimationStack: 5000000, \"AnimStack::Take 001\", \"\" {{\n\t}}\n\tAnimationLayer: 5000001, \"AnimLayer::BaseLayer\", \"\" {{\n\t}}").unwrap();
        let times: Vec<i64> = (0..poses.len()).map(|f| (f as f64 / fps as f64 * KTIME) as i64).collect();
        for i in 0..n {
            writeln!(o, "\tAnimationCurveNode: {}, \"AnimCurveNode::R\", \"\" {{\n\t\tProperties70:  {{\n\t\t\tP: \"d|X\", \"Number\", \"\", \"A\",0\n\t\t\tP: \"d|Y\", \"Number\", \"\", \"A\",0\n\t\t\tP: \"d|Z\", \"Number\", \"\", \"A\",0\n\t\t}}\n\t}}", 6_000_000 + i).unwrap();
            let eul: Vec<[f64; 3]> = poses.iter().map(|p| { let (z, y, x) = Quat::to_euler(p.rots[i], EulerRot::ZYX); [x.to_degrees() as f64, y.to_degrees() as f64, z.to_degrees() as f64] }).collect();
            for ax in 0..3 {
                let vals: Vec<f64> = eul.iter().map(|e| e[ax]).collect();
                writeln!(o, "\tAnimationCurve: {}, \"AnimCurve::\", \"\" {{\n\t\tDefault: 0\n\t\tKeyVer: 4008\n\t\tKeyTime: *{} {{\n\t\t\ta: {}\n\t\t}}\n\t\tKeyValueFloat: *{} {{\n\t\t\ta: {}\n\t\t}}\n\t}}", 7_000_000 + i * 3 + ax, times.len(), arr_i(&times), vals.len(), arr_f(&vals)).unwrap();
            }
        }
    }
    writeln!(o, "}}").unwrap();
    // connections
    writeln!(o, "Connections:  {{").unwrap();
    writeln!(o, "\tC: \"OO\",{mesh_id},0\n\tC: \"OO\",{geo_id},{mesh_id}\n\tC: \"OO\",{skin_id},{geo_id}").unwrap();
    for (i, bone) in b.bones.iter().enumerate() {
        writeln!(o, "\tC: \"OO\",{},{}", bone_id(i), bone.parent.map_or(0, bone_id)).unwrap();
        writeln!(o, "\tC: \"OO\",{},{}", attr_id(i), bone_id(i)).unwrap();
        if weighted[i] { writeln!(o, "\tC: \"OO\",{},{skin_id}\n\tC: \"OO\",{},{}", cl_id(i), bone_id(i), cl_id(i)).unwrap(); }
    }
    if texture.is_some() {
        writeln!(o, "\tC: \"OO\",8000000,{mesh_id}\n\tC: \"OP\",8000001,8000000,\"DiffuseColor\"").unwrap();
    }
    if clip.is_some() {
        writeln!(o, "\tC: \"OO\",5000001,5000000").unwrap();
        for i in 0..n {
            writeln!(o, "\tC: \"OO\",{},5000001\n\tC: \"OP\",{},{},\"Lcl Rotation\"", 6_000_000 + i, 6_000_000 + i, bone_id(i)).unwrap();
            for (ax, p) in ["d|X", "d|Y", "d|Z"].iter().enumerate() { writeln!(o, "\tC: \"OP\",{},{},\"{p}\"", 7_000_000 + i * 3 + ax, 6_000_000 + i).unwrap(); }
        }
    }
    writeln!(o, "}}").unwrap();
    o
}

/// Structural reader used by the tests: checks brace balance and that every declared array length (`*N`) matches its data.
pub fn validate(text: &str) -> Result<(usize, usize), String> {
    let mut depth = 0i32; let mut arrays = 0; let mut conns = 0;
    let lines: Vec<&str> = text.lines().collect();
    let mut ids = std::collections::HashSet::new(); ids.insert(0i64);
    for l in &lines {
        let t = l.trim();
        for ch in t.chars() { match ch { '{' => depth += 1, '}' => depth -= 1, _ => {} } if depth < 0 { return Err("unbalanced }".into()); } }
        if let Some((head, _)) = t.split_once(": ") { if matches!(head, "Model" | "Geometry" | "Deformer" | "NodeAttribute" | "AnimationStack" | "AnimationLayer" | "AnimationCurveNode" | "AnimationCurve" | "Material" | "Texture") {
            let id: i64 = t.split(": ").nth(1).and_then(|s| s.split(',').next()).and_then(|s| s.trim().parse().ok()).ok_or("object id")?; if !ids.insert(id) { return Err(format!("duplicate id {id}")); } } }
    }
    if depth != 0 { return Err(format!("unbalanced braces: {depth}")); }
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim();
        if let Some(star) = t.find(": *") { if t.ends_with('{') {
            let n: usize = t[star + 3..].trim_end_matches(" {").trim().parse().map_err(|_| format!("bad array header {t}"))?;
            let data = lines.get(i + 1).ok_or("array body")?.trim().strip_prefix("a: ").ok_or("array data line")?;
            let c = if data.is_empty() { 0 } else { data.split(',').count() };
            if c != n { return Err(format!("array declared {n} but has {c}: {}", &t[..t.len().min(40)])); }
            arrays += 1;
        } }
        if t.starts_with("C: ") { conns += 1; for tok in t[3..].split(',').skip(1).take(2) { let id: i64 = tok.trim().parse().map_err(|_| format!("bad conn {t}"))?; if !ids.contains(&id) { return Err(format!("connection to unknown object {id}")); } } }
    }
    Ok((arrays, conns))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    fn tiny() -> BodyData {
        use crate::anny_import::Bone;
        BodyData { orig_index: vec![], base_all: vec![], positions: vec![[0.0, 0.0, 0.0], [0.1, 0.0, 0.0], [0.0, 0.1, 0.0], [0.1, 0.1, 0.0]], indices: vec![0, 1, 2, 2, 1, 3],
            bones: vec![Bone { name: "Root".into(), parent: None, head: [0.0; 3], tail: [0.0, 0.1, 0.0] }, Bone { name: "a".into(), parent: Some(0), head: [0.0, 0.1, 0.0], tail: [0.0, 0.2, 0.0] }],
            skin: vec![[(0, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)], [(0, 0.5), (1, 0.5), (0, 0.0), (0, 0.0)], [(1, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)], [(1, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]] }
    }
    #[test] fn structure_is_valid_with_animation() {
        let b = tiny(); let mut p = Pose::rest(&b); p.rots[1] = Quat::from_rotation_z(0.5);
        let t = export(&b, "T", Some((&[Pose::rest(&b), p], 30.0)));
        let (arrays, conns) = validate(&t).unwrap(); assert!(arrays >= 6 + 6 && conns > 10);
        assert!(t.contains("UnitScaleFactor") && t.contains("LimbNode") && t.contains("Cluster"));
        // last index of every polygon is negative (end-of-polygon marker)
        assert!(t.contains("PolygonVertexIndex: *6") && t.contains("a: 0,1,-3,2,1,-4"));
    }
    #[test] fn validator_catches_bad_array_length() {
        let b = tiny(); let t = export(&b, "T", None).replacen("Vertices: *12", "Vertices: *13", 1);
        assert!(validate(&t).is_err());
    }
    #[test] fn uv_and_texture_blocks_validate() {
        let b = tiny(); let uv = [[0.0f32, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
        let t = export_ex(&b, "T", None, Some(&uv), Some("tex.png")); validate(&t).unwrap();
        assert!(t.contains("LayerElementUV") && t.contains("RelativeFilename: \"tex.png\""));
    }
    #[test] fn euler_round_trip_matches_quaternion() {
        let q = Quat::from_euler(EulerRot::ZYX, 0.3, -0.7, 1.1);
        let (z, y, x) = q.to_euler(EulerRot::ZYX); let r = Quat::from_rotation_z(z) * Quat::from_rotation_y(y) * Quat::from_rotation_x(x);
        assert!(q.dot(r).abs() > 0.99999); let _ = Vec3::ZERO;
    }
    #[test] fn real_body_exports_and_validates() {
        let Ok(d) = std::env::var("SAILOR_ANNY_DIR") else { return };
        let b = crate::anny_import::load_dir(&d).unwrap(); let t = export(&b, "Body", Some((&[Pose::rest(&b); 1], 30.0)));
        let (a, c) = validate(&t).unwrap(); eprintln!("fbx {} KB, {a} arrays, {c} connections", t.len() / 1024);
    }
}
