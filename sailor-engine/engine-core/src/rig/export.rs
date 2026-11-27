//! Interchange: glTF 2.0 runtime skin (+ mesh, baked clip and the rig program in extras), OpenUSD
//! `UsdSkel` text (.usda) and a Blender Python script that rebuilds the armature with Rigify-style
//! component tags, IK/pole, damped-track and spline-IK constraints, control properties and the
//! baked clip. Sailor's bind pose has world-aligned identity rotations; Y-up is kept for glTF/USD
//! and converted to Blender's Z-up inside the script.
use super::eval::Pose;
use super::metarig::{ControlRig, OpKind};
use crate::canon::geometry_bundle::{Articulation, ProductionMesh};
use serde_json::json;

pub struct Clip<'a> { pub fps: f32, pub frames: &'a [Pose], pub values: &'a [Vec<f32>] }

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len() * 4 / 3 + 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { if i <= c.len() { s.push(T[(n >> (18 - 6 * i)) as usize & 63] as char); } else { s.push('='); } }
    }
    s
}

fn local_t(rig: &ControlRig, i: usize) -> glam::Vec3 { let j = &rig.sk.joints[i]; j.head - j.parent.map_or(glam::Vec3::ZERO, |p| rig.sk.joints[p].head) }

pub fn gltf(rig: &ControlRig, mesh: Option<(&ProductionMesh, &Articulation)>, clip: Option<&Clip>) -> String {
    let nj = rig.sk.joints.len();
    let mut buf: Vec<u8> = vec![]; let mut views = vec![]; let mut accs = vec![];
    let mut push = |buf: &mut Vec<u8>, bytes: Vec<u8>, count: usize, ctype: u32, ty: &str, minmax: Option<(Vec<f32>, Vec<f32>)>, target: Option<u32>| -> usize {
        while buf.len() % 4 != 0 { buf.push(0); }
        let off = buf.len(); buf.extend_from_slice(&bytes);
        let mut v = json!({ "buffer": 0, "byteOffset": off, "byteLength": bytes.len() }); if let Some(t) = target { v["target"] = json!(t); }
        views.push(v);
        let mut a = json!({ "bufferView": views.len() - 1, "componentType": ctype, "count": count, "type": ty });
        if let Some((lo, hi)) = minmax { a["min"] = json!(lo); a["max"] = json!(hi); }
        accs.push(a); accs.len() - 1
    };
    let f32s = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let mut ibm = vec![]; for j in &rig.sk.joints { let m = glam::Mat4::from_translation(-j.head); ibm.extend_from_slice(&m.to_cols_array()); }
    let ibm_acc = push(&mut buf, f32s(&ibm), nj, 5126, "MAT4", None, None);
    let nodes: Vec<serde_json::Value> = (0..nj).map(|i| {
        let kids: Vec<usize> = rig.sk.children(i).collect(); let t = local_t(rig, i);
        let mut n = json!({ "name": rig.sk.joints[i].name, "translation": [t.x, t.y, t.z] }); if !kids.is_empty() { n["children"] = json!(kids); } n
    }).collect();
    let mut nodes = nodes; let roots: Vec<usize> = (0..nj).filter(|&i| rig.sk.joints[i].parent.is_none()).collect();
    let mut meshes = vec![]; let mut scene_nodes = roots.clone();
    if let Some((m, a)) = mesh {
        let nv = m.positions.len();
        let (mut lo, mut hi) = (vec![f32::MAX; 3], vec![f32::MIN; 3]);
        for p in &m.positions { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } }
        let pos = push(&mut buf, f32s(&m.positions.concat()), nv, 5126, "VEC3", Some((lo, hi)), Some(34962));
        let nor = push(&mut buf, f32s(&m.normals.concat()), nv, 5126, "VEC3", None, Some(34962));
        let jb: Vec<u8> = a.influences.iter().flat_map(|q| q.iter().flat_map(|x| x.to_le_bytes())).collect();
        let jo = push(&mut buf, jb, nv, 5123, "VEC4", None, Some(34962));
        let wn: Vec<f32> = a.weights.iter().flat_map(|w| { let s: f32 = w.iter().sum(); w.map(|x| if s > 0.0 { x / s } else { 0.0 }) }).collect();
        let we = push(&mut buf, f32s(&wn), nv, 5126, "VEC4", None, Some(34962));
        let ib: Vec<u8> = m.indices.iter().flat_map(|x| x.to_le_bytes()).collect();
        let ix = push(&mut buf, ib, m.indices.len(), 5125, "SCALAR", None, Some(34963));
        meshes.push(json!({ "name": "body", "primitives": [{ "attributes": { "POSITION": pos, "NORMAL": nor, "JOINTS_0": jo, "WEIGHTS_0": we }, "indices": ix }] }));
        nodes.push(json!({ "name": "body", "mesh": 0, "skin": 0 })); scene_nodes.push(nj);
    }
    let mut anims = vec![];
    if let Some(c) = clip {
        let times: Vec<f32> = (0..c.frames.len()).map(|i| i as f32 / c.fps).collect();
        let tacc = push(&mut buf, f32s(&times), times.len(), 5126, "SCALAR", Some((vec![0.0], vec![*times.last().unwrap_or(&0.0)])), None);
        let (mut samplers, mut channels) = (vec![], vec![]);
        for j in 0..nj {
            let r: Vec<f32> = c.frames.iter().flat_map(|p| { let q = p.rot[j].normalize(); [q.x, q.y, q.z, q.w] }).collect();
            let ra = push(&mut buf, f32s(&r), times.len(), 5126, "VEC4", None, None);
            samplers.push(json!({ "input": tacc, "output": ra, "interpolation": "LINEAR" })); channels.push(json!({ "sampler": samplers.len() - 1, "target": { "node": j, "path": "rotation" } }));
            if c.frames.iter().any(|p| p.trans[j] != glam::Vec3::ZERO) {
                let base = local_t(rig, j); let t: Vec<f32> = c.frames.iter().flat_map(|p| { let v = base + p.trans[j]; [v.x, v.y, v.z] }).collect();
                let ta = push(&mut buf, f32s(&t), times.len(), 5126, "VEC3", None, None);
                samplers.push(json!({ "input": tacc, "output": ta, "interpolation": "LINEAR" })); channels.push(json!({ "sampler": samplers.len() - 1, "target": { "node": j, "path": "translation" } }));
            }
        }
        anims.push(json!({ "name": "baked", "samplers": samplers, "channels": channels, "extras": { "sailor_control_curves": { "channels": rig.channels, "fps": c.fps, "values": c.values } } }));
    }
    let mut doc = json!({
        "asset": { "version": "2.0", "generator": "Sailor Engine control-rig compiler" },
        "scene": 0, "scenes": [{ "nodes": scene_nodes }], "nodes": nodes,
        "skins": [{ "name": "skeleton", "joints": (0..nj).collect::<Vec<_>>(), "inverseBindMatrices": ibm_acc, "skeleton": roots[0] }],
        "accessors": accs, "bufferViews": views,
        "buffers": [{ "byteLength": buf.len(), "uri": format!("data:application/octet-stream;base64,{}", b64(&buf)) }],
        "extras": { "sailor_rig": rig.program, "sailor_controls": rig.channels },
    });
    if !meshes.is_empty() { doc["meshes"] = json!(meshes); }
    if !anims.is_empty() { doc["animations"] = json!(anims); }
    serde_json::to_string(&doc).unwrap()
}

fn ident(s: &str) -> String { let mut o: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect(); if o.chars().next().map_or(true, |c| c.is_ascii_digit()) { o.insert(0, 'j'); } o }
pub fn joint_paths(rig: &ControlRig) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for (i, j) in rig.sk.joints.iter().enumerate() { let n = ident(&j.name); out.push(match j.parent { Some(p) => format!("{}/{}", out[p], n), None => n }); let _ = i; }
    out
}

pub fn usda(rig: &ControlRig, mesh: Option<(&ProductionMesh, &Articulation)>, clip: Option<&Clip>) -> String {
    use std::fmt::Write;
    let paths = joint_paths(rig); let nj = paths.len();
    let list = |v: Vec<String>| v.join(", ");
    let mut s = String::new();
    writeln!(s, "#usda 1.0\n(\n    defaultPrim = \"Character\"\n    upAxis = \"Y\"\n    metersPerUnit = 1\n").unwrap();
    if let Some(c) = clip { writeln!(s, "    startTimeCode = 0\n    endTimeCode = {}\n    timeCodesPerSecond = {}", c.frames.len().saturating_sub(1), c.fps).unwrap(); }
    writeln!(s, ")\n\ndef SkelRoot \"Character\" (\n    prepend apiSchemas = [\"SkelBindingAPI\"]\n)\n{{").unwrap();
    writeln!(s, "    rel skel:skeleton = </Character/Skeleton>").unwrap();
    writeln!(s, "    def Skeleton \"Skeleton\" (\n        prepend apiSchemas = [\"SkelBindingAPI\"]\n    )\n    {{").unwrap();
    writeln!(s, "        uniform token[] joints = [{}]", list(paths.iter().map(|p| format!("\"{p}\"")).collect())).unwrap();
    let mat = |t: glam::Vec3| format!("( (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), ({}, {}, {}, 1) )", t.x, t.y, t.z);
    writeln!(s, "        uniform matrix4d[] bindTransforms = [{}]", list(rig.sk.joints.iter().map(|j| mat(j.head)).collect())).unwrap();
    writeln!(s, "        uniform matrix4d[] restTransforms = [{}]", list((0..nj).map(|i| mat(local_t(rig, i))).collect())).unwrap();
    if clip.is_some() { writeln!(s, "        rel skel:animationSource = </Character/Skeleton/Anim>").unwrap(); }
    if let Some(c) = clip {
        writeln!(s, "        def SkelAnimation \"Anim\"\n        {{\n            uniform token[] joints = [{}]", list(paths.iter().map(|p| format!("\"{p}\"")).collect())).unwrap();
        let samples = |f: &dyn Fn(&Pose) -> String| (0..c.frames.len()).map(|i| format!("                {i}: [{}],", f(&c.frames[i]))).collect::<Vec<_>>().join("\n");
        writeln!(s, "            quatf[] rotations.timeSamples = {{\n{}\n            }}", samples(&|p| list((0..nj).map(|j| { let q = p.rot[j].normalize(); format!("({}, {}, {}, {})", q.w, q.x, q.y, q.z) }).collect()))).unwrap();
        writeln!(s, "            float3[] translations.timeSamples = {{\n{}\n            }}", samples(&|p| list((0..nj).map(|j| { let t = local_t(rig, j) + p.trans[j]; format!("({}, {}, {})", t.x, t.y, t.z) }).collect()))).unwrap();
        writeln!(s, "            half3[] scales = [{}]\n        }}", list((0..nj).map(|_| "(1, 1, 1)".to_string()).collect())).unwrap();
    }
    writeln!(s, "    }}").unwrap();
    if let Some((m, a)) = mesh {
        writeln!(s, "    def Mesh \"Body\" (\n        prepend apiSchemas = [\"SkelBindingAPI\"]\n    )\n    {{").unwrap();
        writeln!(s, "        point3f[] points = [{}]", list(m.positions.iter().map(|p| format!("({}, {}, {})", p[0], p[1], p[2])).collect())).unwrap();
        writeln!(s, "        int[] faceVertexCounts = [{}]", list(vec!["3".to_string(); m.indices.len() / 3])).unwrap();
        writeln!(s, "        int[] faceVertexIndices = [{}]", list(m.indices.iter().map(|i| i.to_string()).collect())).unwrap();
        writeln!(s, "        uniform token subdivisionScheme = \"none\"").unwrap();
        writeln!(s, "        int[] primvars:skel:jointIndices = [{}] (\n            elementSize = 4\n            interpolation = \"vertex\"\n        )", list(a.influences.iter().flat_map(|q| q.iter().map(|x| x.to_string())).collect())).unwrap();
        writeln!(s, "        float[] primvars:skel:jointWeights = [{}] (\n            elementSize = 4\n            interpolation = \"vertex\"\n        )", list(a.weights.iter().flat_map(|w| { let t: f32 = w.iter().sum(); w.map(|x| if t > 0.0 { x / t } else { 0.0 }) }).map(|x| format!("{x}")).collect())).unwrap();
        writeln!(s, "        matrix4d primvars:skel:geomBindTransform = ( (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1) )").unwrap();
        writeln!(s, "        rel skel:skeleton = </Character/Skeleton>\n    }}").unwrap();
    }
    writeln!(s, "    def Scope \"Controls\"\n    {{").unwrap();
    for (i, c) in rig.channels.iter().enumerate() {
        let n = ident(c);
        match clip { Some(cl) => writeln!(s, "        custom float sailor_ctrl_{n}.timeSamples = {{ {} }}", cl.values.iter().enumerate().map(|(f, v)| format!("{f}: {}", v[i])).collect::<Vec<_>>().join(", ")).unwrap(),
            None => writeln!(s, "        custom float sailor_ctrl_{n} = {}", rig.defaults[i]).unwrap() }
    }
    writeln!(s, "    }}\n}}").unwrap();
    s
}

pub fn blender(rig: &ControlRig, clip: Option<&Clip>) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let z = |v: glam::Vec3| format!("({:.6}, {:.6}, {:.6})", v.x, -v.z, v.y);
    writeln!(s, "# Generated by the Sailor Engine control-rig compiler. Run inside Blender (bpy).\nimport bpy, json\nfrom mathutils import Quaternion\n").unwrap();
    writeln!(s, "arm = bpy.data.armatures.new('SailorRig')\nobj = bpy.data.objects.new('SailorRig', arm)\nbpy.context.scene.collection.objects.link(obj)\nbpy.context.view_layer.objects.active = obj\nbpy.ops.object.mode_set(mode='EDIT')\neb = arm.edit_bones").unwrap();
    writeln!(s, "BONES = [").unwrap();
    for j in &rig.sk.joints { let mut t = j.tail; if (t - j.head).length() < 1e-4 { t = j.head + glam::Vec3::Y * j.radius.max(0.01); } writeln!(s, "    ({:?}, {}, {}, {:?}),", j.name, z(j.head), z(t), j.parent.map(|p| rig.sk.joints[p].name.clone())).unwrap(); }
    writeln!(s, "]\nfor n, h, t, p in BONES:\n    b = eb.new(n); b.head = h; b.tail = t\nfor n, h, t, p in BONES:\n    if p: eb[n].parent = eb[p]").unwrap();
    let mut ctl = vec![];
    for op in &rig.ops { match &op.kind {
        OpKind::Limb { chain, rest_pole, .. } => { let e = &rig.sk.joints[chain[2]]; ctl.push((format!("{}_ik", op.block), e.head, None::<String>)); ctl.push((format!("{}_pole", op.block), *rest_pole, None)); }
        OpKind::Look { rest_target, .. } => ctl.push((format!("{}_target", op.block), *rest_target, None)),
        _ => {}
    } }
    for (n, p, _) in &ctl { writeln!(s, "b = eb.new({n:?}); b.head = {}; b.tail = {}; b.use_deform = False", z(*p), z(*p + glam::Vec3::Y * 0.05)).unwrap(); }
    writeln!(s, "bpy.ops.object.mode_set(mode='POSE')\npb = obj.pose.bones").unwrap();
    for op in &rig.ops {
        let names = |c: &[usize]| c.iter().map(|&j| rig.sk.joints[j].name.clone()).collect::<Vec<_>>();
        match &op.kind {
            OpKind::Root { j, .. } => writeln!(s, "pb[{:?}]['rigify_type'] = 'basic.super_copy'", rig.sk.joints[*j].name).unwrap(),
            OpKind::Limb { chain, .. } => {
                let n = names(chain);
                writeln!(s, "pb[{:?}]['rigify_type'] = 'limbs.super_limb'\nc = pb[{:?}].constraints.new('IK'); c.target = obj; c.subtarget = '{}_ik'; c.pole_target = obj; c.pole_subtarget = '{}_pole'; c.chain_count = 2; c.name = 'sailor_ik'", n[0], n[1], op.block, op.block).unwrap();
                writeln!(s, "pb[{:?}]['sailor_ikfk'] = 0.0\nd = c.driver_add('influence').driver; d.expression = 'v'; var = d.variables.new(); var.name = 'v'; var.targets[0].id = obj; var.targets[0].data_path = 'pose.bones[\"{}\"][\"sailor_ikfk\"]'", n[0], n[0]).unwrap();
            }
            OpKind::Spline { chain, .. } => {
                let n = names(chain);
                writeln!(s, "pb[{:?}]['rigify_type'] = 'spines.basic_spine' if {} else 'limbs.simple_tentacle'", n[0], matches!(rig.program.blocks.iter().find(|b| b.name == op.block).map(|b| &b.kind), Some(crate::canon::rig_program::BlockKind::SplineSpine { .. })) as u8).unwrap();
                let mut pts: Vec<glam::Vec3> = chain.iter().map(|&j| rig.sk.joints[j].head).collect(); pts.push(rig.sk.joints[*chain.last().unwrap()].tail);
                writeln!(s, "cd = bpy.data.curves.new('{0}_curve', 'CURVE'); cd.dimensions = '3D'; sp = cd.splines.new('POLY'); sp.points.add({1})", op.block, pts.len() - 1).unwrap();
                for (i, p) in pts.iter().enumerate() { writeln!(s, "sp.points[{i}].co = (*{}, 1.0)", z(*p)).unwrap(); }
                writeln!(s, "co = bpy.data.objects.new('{0}_curve', cd); bpy.context.scene.collection.objects.link(co)\nc = pb[{1:?}].constraints.new('SPLINE_IK'); c.target = co; c.chain_count = {2}", op.block, n.last().unwrap(), n.len()).unwrap();
            }
            OpKind::Look { joints, .. } => for &(j, w) in joints {
                // Sailor faces -Z (Y-up). A bone already pointing forward tracks along Y; an upright
                // bone (roll 0) has local -Z facing forward after the Z-up conversion.
                let jt = &rig.sk.joints[j]; let along = (jt.tail - jt.head).normalize_or_zero().dot(glam::Vec3::NEG_Z) > 0.7;
                writeln!(s, "c = pb[{:?}].constraints.new('DAMPED_TRACK'); c.target = obj; c.subtarget = '{}_target'; c.track_axis = '{}'; c.influence = {w}", jt.name, op.block, if along { "TRACK_Y" } else { "TRACK_NEGATIVE_Z" }).unwrap();
            },
            OpKind::Fk { joints } => if let Some(&(j, _, _)) = joints.first() { writeln!(s, "pb[{:?}]['rigify_type'] = 'basic.copy_chain'", rig.sk.joints[j].name).unwrap(); },
            _ => {}
        }
    }
    writeln!(s, "obj['sailor_controls'] = json.dumps({})", serde_json::to_string(&serde_json::to_string(&rig.channels).unwrap()).unwrap()).unwrap();
    writeln!(s, "obj['sailor_rig_program'] = json.dumps(json.loads({}))", serde_json::to_string(&serde_json::to_string(&rig.program).unwrap()).unwrap()).unwrap();
    if let Some(c) = clip {
        writeln!(s, "bpy.context.scene.render.fps = {}\nCLIP = {{", c.fps.round() as i32).unwrap();
        for (j, jn) in rig.sk.joints.iter().enumerate() {
            writeln!(s, "    {:?}: [{}],", jn.name, c.frames.iter().map(|p| { let q = p.rot[j].normalize(); format!("({:.6}, {:.6}, {:.6}, {:.6})", q.w, q.x, -q.z, q.y) }).collect::<Vec<_>>().join(", ")).unwrap();
        }
        writeln!(s, "}}\nfor n, keys in CLIP.items():\n    b = pb[n]; b.rotation_mode = 'QUATERNION'; m = b.bone.matrix_local.to_quaternion()\n    for f, q in enumerate(keys):\n        b.rotation_quaternion = m.inverted() @ Quaternion(q) @ m\n        b.keyframe_insert('rotation_quaternion', frame=f + 1)").unwrap();
    }
    writeln!(s, "bpy.ops.object.mode_set(mode='OBJECT')").unwrap();
    s
}
