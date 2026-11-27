//! `SailorCharacterGeometryBundle`: every geometry representation a character
//! passes through (implicit field, voxels, point clouds, subdivision cage,
//! production mesh), plus semantic parts and typed sockets, in one validated
//! container tied to its `SailorCharacterGraph` by hash.
use super::coords::{check_normalized, normalize_points, Aabb, CoordinateSystem, NormalizationRecord, Transform};
use super::ids::{content_hash, ContentHash};
use super::{finite3, Issue, LoadError, Report, SCHEMA_VERSION};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImplicitField {
    /// Signed distances on a regular grid (x fastest), metres; negative inside.
    pub origin: [f32; 3], pub voxel_size: f32, pub dims: [u32; 3], pub values: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoxelGrid { pub origin: [f32; 3], pub voxel_size: f32, pub dims: [u32; 3], pub occupied: Vec<u32> }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointCloud {
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    #[serde(default)] pub normals: Vec<[f32; 3]>,
    /// Optional per-point semantic part index.
    #[serde(default)] pub labels: Vec<u32>,
}

/// Polygon cage (quads preferred) with optional edge creases for subdivision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubdivisionCage {
    pub positions: Vec<[f32; 3]>,
    pub faces: Vec<Vec<u32>>,
    #[serde(default)] pub creases: Vec<([u32; 2], f32)>,
    #[serde(default)] pub face_parts: Vec<u32>,
    pub levels: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductionMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    #[serde(default)] pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    /// One semantic part per triangle.
    pub triangle_parts: Vec<u32>,
    /// One material slot per triangle.
    pub triangle_materials: Vec<u32>,
    pub materials: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SemanticPart {
    /// Open vocabulary label (cornea, iris, tearline, teeth, tongue, hair_root, garment.shirt, wheel…).
    pub label: String,
    /// Optional link to a morphology node id in the character graph.
    pub morph_node: Option<String>,
    #[serde(default)] pub tags: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocketKind { Prop, Weapon, Accessory, Garment, Mount, Effect, Camera }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Socket {
    pub name: String,
    pub kind: SocketKind,
    /// Semantic part this socket rides on.
    pub part: u32,
    /// Optional joint id the socket follows when skinned.
    pub joint: Option<String>,
    pub local: Transform,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SailorCharacterGeometryBundle {
    pub schema_version: u32,
    pub asset_id: String,
    pub coordinates: CoordinateSystem,
    /// Content hash of the character graph this geometry was built for.
    pub graph_hash: Option<ContentHash>,
    pub parts: Vec<SemanticPart>,
    pub implicit: Option<ImplicitField>,
    pub voxels: Option<VoxelGrid>,
    #[serde(default)] pub point_clouds: Vec<PointCloud>,
    pub cage: Option<SubdivisionCage>,
    pub mesh: Option<ProductionMesh>,
    #[serde(default)] pub sockets: Vec<Socket>,
    pub normalization: Option<NormalizationRecord>,
    /// Phase 3: baked detail maps for the quad cage (one atlas tile per cage quad).
    #[serde(default, skip_serializing_if = "Option::is_none")] pub detail: Option<DetailMaps>,
    /// Phase 4: skin binding, FACS shape targets and pose-space correctives for the production mesh.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub articulation: Option<Articulation>,
    /// Head-local anatomical quad cage and explicit eye/mouth/support edge-loop correspondence.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub face_topology: Option<FaceTopology>,
    /// Optional head-local groom guide curves.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub groom_system: Option<GroomSystem>,
    /// Optional deterministic solver caches tied to geometry topology hashes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub simulation_caches: Vec<SimulationCache>,
}

/// Head-local face cage. Loop indices address positions/faces at this cage level.
/// local_origin is the SDF sampling centre; anchor_joint is the rig joint to which
/// downstream scene assembly attaches this local subasset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaceTopology {
    pub anchor_joint: String,
    pub local_origin: [f32; 3],
    pub positions: Vec<[f32; 3]>,
    pub faces: Vec<[u32; 4]>,
    /// One entry per feature opening; each entry is a list of closed concentric rings.
    pub feature_loops: Vec<Vec<Vec<u32>>>,
    /// Connected edge paths for nasolabial and mandibular support guides.
    pub support_paths: Vec<Vec<u32>>,
}

/// Head-local groom guide field emitted by the same deterministic head SDF used by the exporter.
/// Guides are editable inputs; child fibres, renderer LODs and simulation remain downstream stages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroomSystem {
    pub anchor_joint: String,
    pub local_origin: [f32; 3],
    pub hair_style: String,
    pub hair_tone: f32,
    pub settings: crate::character_groom::GroomSettings,
    pub guides: Vec<Vec<[f32; 3]>>,
}

/// Deterministic, topology-bound simulation samples. Frames are evenly spaced in seconds;
/// positions and velocities retain the source mesh vertex ordering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationTopology {
    /// Triangle index buffer in the exact vertex order used by every cached frame.
    pub triangles: Vec<[u32; 3]>,
    /// Explicit seam pairs and pinned-vertex mask used by the solver.
    pub seams: Vec<[u32; 2]>,
    pub pinned: Vec<bool>,
}

/// Deterministic, topology-bound simulation samples. Frames are evenly spaced in seconds;
/// positions and velocities retain the source mesh vertex ordering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationCache {
    pub geometry_part: String,
    pub solver: String,
    pub topology_hash: ContentHash,
    /// Full topology payload makes the cache reconstructable and the hash verifiable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topology: Option<SimulationTopology>,
    pub sample_rate_hz: f32,
    pub vertex_count: u32,
    pub frames: Vec<Vec<[f32; 3]>>,
    pub velocities: Vec<Vec<[f32; 3]>>,
}

impl SimulationCache {
    pub fn duration_s(&self) -> f32 {
        self.frames.len().saturating_sub(1) as f32 / self.sample_rate_hz.max(1e-6)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.geometry_part.trim().is_empty() || self.solver.trim().is_empty() {
            return Err("simulation cache needs a geometry part and solver".into());
        }
        if !self.sample_rate_hz.is_finite() || !(1.0..=240.0).contains(&self.sample_rate_hz) {
            return Err("simulation cache sample rate must be 1..=240 Hz".into());
        }
        if self.vertex_count == 0 || self.frames.is_empty() || self.frames.len() != self.velocities.len() {
            return Err("simulation cache frame/vertex counts are invalid".into());
        }
        if self.frames.iter().any(|f| f.len() != self.vertex_count as usize)
            || self.velocities.iter().any(|f| f.len() != self.vertex_count as usize) {
            return Err("simulation cache frame topology changed".into());
        }
        if self.frames.iter().flatten().chain(self.velocities.iter().flatten()).any(|p| !finite3(p)) {
            return Err("simulation cache contains non-finite samples".into());
        }
        let valid_hash = self.topology_hash.0.strip_prefix("sha256:")
            .map(|h| h.len() == 64 && h.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()))
            .unwrap_or(false);
        if !valid_hash { return Err("simulation cache topology hash is invalid".into()); }
        if let Some(topology) = &self.topology {
            if topology.pinned.len() != self.vertex_count as usize || topology.triangles.is_empty() {
                return Err("simulation topology vertex mask or triangle list is invalid".into());
            }
            if topology.triangles.iter().flatten().any(|index| *index >= self.vertex_count)
                || topology.seams.iter().flatten().any(|index| *index >= self.vertex_count) {
                return Err("simulation topology contains an out-of-range vertex index".into());
            }
            if content_hash(&(&topology.triangles, &topology.seams, &topology.pinned)) != self.topology_hash {
                return Err("simulation topology payload does not match its content hash".into());
            }
        }
        Ok(())
    }

    pub fn has_reconstructable_topology(&self) -> bool { self.topology.is_some() }

    /// Linear interpolation at time in seconds, clamped to the baked interval.
    pub fn sample_positions(&self, time_s: f32) -> Result<Vec<[f32; 3]>, String> {
        self.validate()?;
        if !time_s.is_finite() { return Err("sample time must be finite".into()); }
        let frame = time_s.max(0.0).min(self.duration_s()) * self.sample_rate_hz;
        let a = frame.floor() as usize;
        let b = (a + 1).min(self.frames.len() - 1);
        let t = frame - a as f32;
        Ok(self.frames[a].iter().zip(&self.frames[b]).map(|(x, y)| [
            x[0] + (y[0] - x[0]) * t,
            x[1] + (y[1] - x[1]) * t,
            x[2] + (y[2] - x[2]) * t,
        ]).collect())
    }
}

/// Skin binding of `mesh` to a skeleton. Joint heads are bind-pose pivots (bind rotation is
/// identity in the canonical frame); every vertex has up to four sorted influences summing to 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Articulation {
    pub joints: Vec<String>,
    pub parents: Vec<i32>,
    pub heads: Vec<[f32; 3]>,
    pub influences: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub dual_quaternion: bool,
    #[serde(default)] pub shapes: Vec<ShapeTarget>,
    #[serde(default)] pub correctives: Vec<PoseCorrective>,
}

/// Sparse additive shape (FACS channel) on mesh vertices.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShapeTarget { pub channel: String, pub indices: Vec<u32>, pub deltas: Vec<[f32; 3]> }

/// Sparse delta applied after skinning when `joint` reaches `angle` on DOF `dof`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoseCorrective { pub joint: String, pub dof: u8, pub angle: f32, pub indices: Vec<u32>, pub deltas: Vec<[f32; 3]> }

/// Detail baked from the dense surface onto the retopologized cage. `face_uvs[f]` holds the four
/// corner UVs of cage face `f`; maps are row-major, normal in tangent space (RGB = T, B, N).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetailMaps {
    pub tile: u32,
    pub width: u32,
    pub height: u32,
    pub face_uvs: Vec<[[f32; 2]; 4]>,
    pub normal_rgb: Vec<u8>,
    pub ao: Vec<u8>,
    /// Signed displacement along the cage normal, 0..65535 maps to ±displacement_range_m.
    pub displacement: Vec<u16>,
    pub displacement_range_m: f32,
}

impl DetailMaps {
    /// Bilinear lookup inside face `f`'s tile at local (u, v) ∈ [0,1]²: tangent normal and displacement (m).
    pub fn sample(&self, f: usize, uv: glam::Vec2) -> (glam::Vec3, f32) {
        let stride = self.tile + 2; let cols = (self.width / stride).max(1);
        let (x0, y0) = ((f as u32 % cols) * stride, (f as u32 / cols) * stride);
        let tx = x0 as f32 + 1.0 + uv.x.clamp(0.0, 1.0) * self.tile as f32 - 0.5; let ty = y0 as f32 + 1.0 + uv.y.clamp(0.0, 1.0) * self.tile as f32 - 0.5;
        let (ix, iy) = (tx.floor() as u32, ty.floor() as u32); let (fx, fy) = (tx - ix as f32, ty - iy as f32);
        let mut n = glam::Vec3::ZERO; let mut h = 0.0;
        for (dx, dy, w) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
            let i = (((iy + dy).min(self.height - 1)) * self.width + (ix + dx).min(self.width - 1)) as usize;
            n += glam::Vec3::new(self.normal_rgb[i * 3] as f32, self.normal_rgb[i * 3 + 1] as f32, self.normal_rgb[i * 3 + 2] as f32) / 255.0 * 2.0 * w - glam::Vec3::splat(w);
            h += (self.displacement[i] as f32 / 65535.0 * 2.0 - 1.0) * self.displacement_range_m * w;
        }
        (n.normalize_or(glam::Vec3::Z), h)
    }
}

fn grid_len(d: [u32; 3]) -> Option<usize> {
    (d[0] as usize).checked_mul(d[1] as usize)?.checked_mul(d[2] as usize)
}

impl SailorCharacterGeometryBundle {
    pub fn new(asset_id: &str) -> Self {
        Self { schema_version: SCHEMA_VERSION, asset_id: asset_id.into(), coordinates: CoordinateSystem::SAILOR, graph_hash: None,
            parts: vec![], implicit: None, voxels: None, point_clouds: vec![], cage: None, mesh: None, sockets: vec![], normalization: None, detail: None, articulation: None, face_topology: None, groom_system: None, simulation_caches: vec![] }
    }

    pub fn content_hash(&self) -> ContentHash { content_hash(self) }

    pub fn part_index(&self, label: &str) -> Option<u32> { self.parts.iter().position(|p| p.label == label).map(|i| i as u32) }

    /// Bounds over every explicit representation.
    pub fn bounds(&self) -> Option<Aabb> {
        let mut pts: Vec<[f32; 3]> = vec![];
        if let Some(m) = &self.mesh { pts.extend(&m.positions); }
        if let Some(c) = &self.cage { pts.extend(&c.positions); }
        // Head-local face topology is excluded from world-space bounds.
        for pc in &self.point_clouds { pts.extend(&pc.positions); }
        Aabb::of(&pts)
    }

    /// Applies one shared normalization to every representation so they stay registered.
    pub fn normalize(&mut self, target_height_m: Option<f32>) -> Option<NormalizationRecord> {
        let b = self.bounds()?;
        let mut probe = [b.min, b.max];
        let rec = normalize_points(&mut probe, target_height_m)?;
        let apply = |p: &mut [f32; 3]| { for k in 0..3 { p[k] = (p[k] + rec.offset[k]) * rec.uniform_scale; } };
        if let Some(m) = &mut self.mesh { m.positions.iter_mut().for_each(apply); }
        if let Some(c) = &mut self.cage { c.positions.iter_mut().for_each(apply); }
        // face_topology and groom_system are head-local subassets and are intentionally not transformed here.
        for cache in &mut self.simulation_caches {
            for frame in &mut cache.frames { frame.iter_mut().for_each(apply); }
            for frame in &mut cache.velocities {
                for velocity in frame {
                    for component in velocity { *component *= rec.uniform_scale; }
                }
            }
        }
        for pc in &mut self.point_clouds { pc.positions.iter_mut().for_each(apply); }
        for g in [self.implicit.as_mut().map(|f| (&mut f.origin, &mut f.voxel_size)), self.voxels.as_mut().map(|v| (&mut v.origin, &mut v.voxel_size))].into_iter().flatten() {
            apply(g.0); *g.1 *= rec.uniform_scale;
        }
        if let Some(f) = &mut self.implicit { f.values.iter_mut().for_each(|v| *v *= rec.uniform_scale); }
        for s in &mut self.sockets { for k in 0..3 { s.local.translation[k] *= rec.uniform_scale; } }
        let rec = NormalizationRecord { result_bounds: self.bounds()?, source_bounds: b, ..rec };
        self.normalization = Some(rec);
        Some(rec)
    }

    pub fn validate(&self) -> Report {
        let mut r = vec![];
        if self.schema_version != SCHEMA_VERSION { r.push(Issue::new("/schema_version", "unsupported schema version")); }
        if self.asset_id.trim().is_empty() { r.push(Issue::new("/asset_id", "asset id is empty")); }
        r.extend(self.coordinates.validate("/coordinates"));
        let np = self.parts.len() as u32;
        let mut labels = BTreeSet::new();
        for (i, p) in self.parts.iter().enumerate() {
            if p.label.trim().is_empty() { r.push(Issue::new(format!("/parts/{i}/label"), "empty part label")); }
            if !labels.insert(&p.label) { r.push(Issue::new(format!("/parts/{i}/label"), "duplicate part label")); }
        }
        if self.implicit.is_none() && self.voxels.is_none() && self.point_clouds.is_empty() && self.cage.is_none() && self.mesh.is_none() {
            r.push(Issue::new("/", "bundle holds no geometry"));
        }
        if let Some(f) = &self.implicit {
            if !(f.voxel_size > 0.0) || !finite3(&f.origin) { r.push(Issue::new("/implicit", "bad grid origin or voxel size")); }
            if grid_len(f.dims) != Some(f.values.len()) { r.push(Issue::new("/implicit/values", "value count does not match dims")); }
            if f.values.iter().any(|v| !v.is_finite()) { r.push(Issue::new("/implicit/values", "non-finite distance")); }
        }
        if let Some(v) = &self.voxels {
            if !(v.voxel_size > 0.0) || !finite3(&v.origin) { r.push(Issue::new("/voxels", "bad grid origin or voxel size")); }
            let n = grid_len(v.dims).unwrap_or(0) as u64;
            if v.occupied.iter().any(|&i| i as u64 >= n) { r.push(Issue::new("/voxels/occupied", "voxel index out of grid")); }
            if v.occupied.windows(2).any(|w| w[0] >= w[1]) { r.push(Issue::new("/voxels/occupied", "occupied indices must be strictly increasing")); }
        }
        for (i, pc) in self.point_clouds.iter().enumerate() {
            let p = format!("/point_clouds/{i}");
            if pc.positions.iter().any(|x| !finite3(x)) { r.push(Issue::new(format!("{p}/positions"), "non-finite point")); }
            if !pc.normals.is_empty() && pc.normals.len() != pc.positions.len() { r.push(Issue::new(format!("{p}/normals"), "normal count mismatch")); }
            if !pc.labels.is_empty() && pc.labels.len() != pc.positions.len() { r.push(Issue::new(format!("{p}/labels"), "label count mismatch")); }
            if pc.labels.iter().any(|&l| l >= np) { r.push(Issue::new(format!("{p}/labels"), "unknown part")); }
        }
        if let Some(c) = &self.cage {
            let nv = c.positions.len() as u32;
            if c.positions.iter().any(|x| !finite3(x)) { r.push(Issue::new("/cage/positions", "non-finite vertex")); }
            for (i, f) in c.faces.iter().enumerate() {
                if f.len() < 3 { r.push(Issue::new(format!("/cage/faces/{i}"), "face needs 3+ vertices")); }
                if f.iter().any(|&v| v >= nv) { r.push(Issue::new(format!("/cage/faces/{i}"), "vertex index out of range")); }
                if f.iter().collect::<BTreeSet<_>>().len() != f.len() { r.push(Issue::new(format!("/cage/faces/{i}"), "repeated vertex in face")); }
            }
            r.extend(manifold_issues("/cage", c.faces.iter().map(|f| f.as_slice())));
            for (i, (e, w)) in c.creases.iter().enumerate() {
                if e[0] >= nv || e[1] >= nv || !(0.0..=10.0).contains(w) { r.push(Issue::new(format!("/cage/creases/{i}"), "bad crease")); }
            }
            if !c.face_parts.is_empty() && (c.face_parts.len() != c.faces.len() || c.face_parts.iter().any(|&p| p >= np)) { r.push(Issue::new("/cage/face_parts", "face parts mismatch")); }
            if c.levels > 6 { r.push(Issue::new("/cage/levels", "more than 6 subdivision levels")); }
        }
        if let Some(face) = &self.face_topology {
            let path = "/face_topology";
            if face.anchor_joint.trim().is_empty() || !self.parts.iter().any(|p| p.label == face.anchor_joint) {
                r.push(Issue::new(format!("{path}/anchor_joint"), "face topology must reference a known semantic head part"));
            }
            if !finite3(&face.local_origin) || face.positions.iter().any(|p| !finite3(p)) {
                r.push(Issue::new(format!("{path}/positions"), "non-finite local face coordinate"));
            }
            if face.positions.is_empty() || face.faces.is_empty() {
                r.push(Issue::new(path, "face topology cannot be empty"));
            }
            let nv = face.positions.len() as u32;
            let mut edges = BTreeSet::new();
            for (i, f) in face.faces.iter().enumerate() {
                for k in 0..4 {
                    let (a, b) = (f[k], f[(k + 1) % 4]);
                    if a >= nv || b >= nv || a == b {
                        r.push(Issue::new(format!("{path}/faces/{i}"), "invalid face edge"));
                    } else {
                        edges.insert((a.min(b), a.max(b)));
                    }
                }
            }
            for (i, feature) in face.feature_loops.iter().enumerate() {
                for (j, ring) in feature.iter().enumerate() {
                    if ring.len() < 4 || ring.iter().any(|v| *v >= nv) {
                        r.push(Issue::new(format!("{path}/feature_loops/{i}/{j}"), "invalid loop indices"));
                        continue;
                    }
                    for k in 0..ring.len() {
                        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
                        if !edges.contains(&(a.min(b), a.max(b))) {
                            r.push(Issue::new(format!("{path}/feature_loops/{i}/{j}"), "loop is not a closed edge chain"));
                            break;
                        }
                    }
                }
            }
            for (i, chain) in face.support_paths.iter().enumerate() {
                if chain.len() < 2 || chain.iter().any(|v| *v >= nv) {
                    r.push(Issue::new(format!("{path}/support_paths/{i}"), "invalid support path"));
                    continue;
                }
                if chain.windows(2).any(|w| !edges.contains(&(w[0].min(w[1]), w[0].max(w[1])))) {
                    r.push(Issue::new(format!("{path}/support_paths/{i}"), "support path is not edge-connected"));
                }
            }
            r.extend(manifold_issues(path, face.faces.iter().map(|f| f.as_slice())));
        }
        if let Some(groom) = &self.groom_system {
            let path = "/groom_system";
            if groom.anchor_joint.trim().is_empty() || !self.parts.iter().any(|p| p.label == groom.anchor_joint) {
                r.push(Issue::new(format!("{path}/anchor_joint"), "groom system must reference a known semantic head part"));
            }
            if groom.hair_style.trim().is_empty() || !groom.hair_tone.is_finite() || !(0.0..=1.0).contains(&groom.hair_tone)
                || !finite3(&groom.local_origin) {
                r.push(Issue::new(path, "groom metadata is invalid"));
            }
            let settings = groom.settings;
            if settings.child_clumps == 0 || settings.child_clumps > 64
                || !settings.attraction.is_finite() || !(0.0..=0.98).contains(&settings.attraction)
                || !settings.taper.is_finite() || !(0.0..=1.0).contains(&settings.taper)
                || !settings.child_radius.is_finite() || settings.child_radius < 0.0
                || !settings.frizz.is_finite() || settings.frizz < 0.0
                || !settings.curl_turns.is_finite() || settings.curl_turns < 0.0
                || !settings.curl_radius.is_finite() || settings.curl_radius < 0.0
                || !settings.flyaway_share.is_finite() || !(0.0..=0.15).contains(&settings.flyaway_share) {
                r.push(Issue::new(format!("{path}/settings"), "groom settings are outside supported finite ranges"));
            }
            if groom.guides.is_empty() || groom.guides.iter().any(|guide| guide.len() < 4 || guide.iter().any(|p| !finite3(p))) {
                r.push(Issue::new(format!("{path}/guides"), "groom guide field is empty, too short or non-finite"));
            }
        }
        for (i, cache) in self.simulation_caches.iter().enumerate() {
            if !self.parts.iter().any(|p| p.label == cache.geometry_part) {
                r.push(Issue::new(format!("/simulation_caches/{i}/geometry_part"), "cache geometry part is not in the bundle"));
            }
            if let Err(e) = cache.validate() {
                r.push(Issue::new(format!("/simulation_caches/{i}"), e));
            }
        }
        if let Some(m) = &self.mesh {
            let nv = m.positions.len(); let nt = m.indices.len() / 3;
            if m.positions.iter().any(|x| !finite3(x)) { r.push(Issue::new("/mesh/positions", "non-finite vertex")); }
            if m.normals.len() != nv { r.push(Issue::new("/mesh/normals", "normal count mismatch")); }
            else if m.normals.iter().any(|n| { let l = (n[0]*n[0]+n[1]*n[1]+n[2]*n[2]).sqrt(); !(l - 1.0).abs().lt(&1e-2) }) { r.push(Issue::new("/mesh/normals", "normals must be unit length")); }
            if !m.uvs.is_empty() && m.uvs.len() != nv { r.push(Issue::new("/mesh/uvs", "uv count mismatch")); }
            if m.indices.len() % 3 != 0 { r.push(Issue::new("/mesh/indices", "index count not a multiple of 3")); }
            if m.indices.iter().any(|&i| i as usize >= nv) { r.push(Issue::new("/mesh/indices", "index out of range")); }
            if m.indices.chunks(3).any(|t| t.len() == 3 && (t[0] == t[1] || t[1] == t[2] || t[0] == t[2])) { r.push(Issue::new("/mesh/indices", "degenerate triangle")); }
            if m.triangle_parts.len() != nt || m.triangle_parts.iter().any(|&p| p >= np) { r.push(Issue::new("/mesh/triangle_parts", "every triangle needs a known part")); }
            if m.triangle_materials.len() != nt || m.triangle_materials.iter().any(|&p| p as usize >= m.materials.len()) { r.push(Issue::new("/mesh/triangle_materials", "every triangle needs a known material")); }
        }
        if let Some(d) = &self.detail {
            let px = (d.width as usize).checked_mul(d.height as usize);
            if d.tile == 0 || px.is_none() || px != Some(d.ao.len()) || px.map(|p| p * 3) != Some(d.normal_rgb.len()) || px != Some(d.displacement.len()) { r.push(Issue::new("/detail", "map sizes do not match the atlas")); }
            match &self.cage { Some(c) if c.faces.len() == d.face_uvs.len() && c.faces.iter().all(|f| f.len() == 4) => {}, _ => r.push(Issue::new("/detail/face_uvs", "detail maps need an all-quad cage with one tile per face")) }
            if d.face_uvs.iter().flatten().any(|uv| !(0.0..=1.0).contains(&uv[0]) || !(0.0..=1.0).contains(&uv[1])) { r.push(Issue::new("/detail/face_uvs", "uv outside the atlas")); }
        }
        if let Some(a) = &self.articulation {
            let nj = a.joints.len(); let nv = self.mesh.as_ref().map_or(0, |m| m.positions.len());
            if a.parents.len() != nj || a.heads.len() != nj { r.push(Issue::new("/articulation", "joint arrays differ in length")); }
            if a.parents.iter().enumerate().any(|(i, &p)| p >= i as i32 || p < -1) { r.push(Issue::new("/articulation/parents", "parents must precede children")); }
            if a.influences.len() != nv || a.weights.len() != nv { r.push(Issue::new("/articulation/weights", "one influence set per mesh vertex")); }
            for (i, (ix, w)) in a.influences.iter().zip(&a.weights).enumerate() {
                let sum: f32 = w.iter().sum();
                if (sum - 1.0).abs() > 1e-3 || w.iter().any(|x| !(0.0..=1.0 + 1e-6).contains(x)) || ix.iter().any(|&j| j as usize >= nj) { r.push(Issue::new(format!("/articulation/weights/{i}"), "weights must be in [0,1], sum to 1 and name known joints")); break; }
            }
            for (k, s) in a.shapes.iter().map(|s| (&s.channel, (&s.indices, &s.deltas))).chain(a.correctives.iter().map(|c| (&c.joint, (&c.indices, &c.deltas)))) {
                if s.0.len() != s.1.len() || s.0.iter().any(|&i| i as usize >= nv) || s.1.iter().any(|d| !finite3(d)) { r.push(Issue::new("/articulation/shapes", format!("bad sparse delta '{k}'"))); }
            }
            if a.correctives.iter().any(|c| !a.joints.contains(&c.joint)) { r.push(Issue::new("/articulation/correctives", "corrective names an unknown joint")); }
        }
        let mut names = BTreeSet::new();
        for (i, s) in self.sockets.iter().enumerate() {
            let p = format!("/sockets/{i}");
            if s.name.is_empty() || !names.insert(&s.name) { r.push(Issue::new(format!("{p}/name"), "socket names must be unique and non-empty")); }
            if s.part >= np { r.push(Issue::new(format!("{p}/part"), "unknown part")); }
            r.extend(s.local.validate(&format!("{p}/local")));
        }
        if self.normalization.is_some() {
            let mut pts: Vec<[f32; 3]> = vec![];
            if let Some(m) = &self.mesh { pts.extend(&m.positions); }
            if let Some(c) = &self.cage { pts.extend(&c.positions); }
            for pc in &self.point_clouds { pts.extend(&pc.positions); }
            r.extend(check_normalized(&pts, "/normalization", 1e-3));
        }
        r
    }

    pub fn to_json(&self) -> String { serde_json::to_string(self).expect("bundle json") }

    pub fn from_json(s: &str) -> Result<Self, LoadError> {
        let v: serde_json::Value = serde_json::from_str(s).map_err(|e| LoadError::Json(e.to_string()))?;
        let found = v.get("schema_version").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        if found != SCHEMA_VERSION { return Err(LoadError::Version { found, expected: SCHEMA_VERSION }); }
        let b: Self = serde_json::from_value(v).map_err(|e| LoadError::Json(e.to_string()))?;
        let r = b.validate();
        if r.is_empty() { Ok(b) } else { Err(LoadError::Invalid(r)) }
    }
}

/// Each directed edge may appear once (consistent winding) and each undirected
/// edge at most twice (manifold). Boundary edges are allowed.
pub fn manifold_issues<'a>(base: &str, faces: impl Iterator<Item = &'a [u32]>) -> Report {
    let mut directed: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    let mut undirected: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for f in faces {
        for k in 0..f.len() {
            let (a, b) = (f[k], f[(k + 1) % f.len()]);
            *directed.entry((a, b)).or_default() += 1;
            *undirected.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut r = vec![];
    if undirected.values().any(|&c| c > 2) { r.push(Issue::new(base, "non-manifold edge (shared by 3+ faces)")); }
    if directed.values().any(|&c| c > 1) { r.push(Issue::new(base, "inconsistent face winding")); }
    r
}
