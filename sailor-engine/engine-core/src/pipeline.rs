//! Native character-build vertical slice.
//!
//! This composes the existing canonical Phases 2–6 into one deterministic package:
//! forge → retopology → articulation → animator controls → rig-conditioned motion.
//! It intentionally does not claim to produce a playable game binary or replace the
//! hosted creator worker; those require a runtime/export target and the deployed
//! start-build source, which are separate migration tasks.

use crate::articulate::{self, ArticulationQuality, ArticulationOutcome};
use crate::canon;
use crate::export::{self, BundleInput, Manifest, Target};
use crate::forge::{self, routes::Quality as GeometryQuality};
use crate::motion::{action, rigmap::RigMap, synth};
use crate::retopo::{self, RetopoOutcome, RetopoQuality};
use crate::rig;
use serde::Serialize;
use std::path::{Path, PathBuf};

const PACKAGE_FORMAT: &str = "sailor-character-package";
const PACKAGE_VERSION: u32 = 1;

/// Resource profile is a bundle quality preset, not a compiled runtime target.
#[derive(Debug, Clone, Copy)]
pub struct BuildConfig {
    pub cells: u32,
    pub edges_per_extent: f32,
    pub fps: f32,
    pub profile: Target,
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self {
            cells: 96,
            edges_per_extent: 180.0,
            fps: 30.0,
            profile: Target::Web,
        }
    }
}

impl BuildConfig {
    fn validate(self) -> Result<Self, String> {
        if !(24..=256).contains(&self.cells) {
            return Err("--cells must be between 24 and 256".into());
        }
        if !self.edges_per_extent.is_finite() || !(40.0..=400.0).contains(&self.edges_per_extent) {
            return Err("--edges must be between 40 and 400".into());
        }
        if !self.fps.is_finite() || !(1.0..=120.0).contains(&self.fps) {
            return Err("--fps must be between 1 and 120".into());
        }
        Ok(self)
    }
}

#[derive(Debug, Serialize)]
struct CharacterPackage {
    format: &'static str,
    version: u32,
    asset_id: String,
    prompt: String,
    coordinate_system: CoordinateSystem,
    files: PackageFiles,
}

#[derive(Debug, Serialize)]
struct CoordinateSystem {
    units: &'static str,
    up_axis: &'static str,
    forward_axis: &'static str,
    right_axis: &'static str,
}

#[derive(Debug, Serialize)]
struct PackageFiles {
    graph: &'static str,
    geometry: &'static str,
    rig: &'static str,
    animation: &'static str,
    retopology_report: &'static str,
    articulation_report: &'static str,
    build_report: &'static str,
}

#[derive(Debug, Serialize)]
pub struct BuildReport {
    pub format: &'static str,
    pub version: u32,
    pub asset_id: String,
    pub source_prompt: String,
    pub action_prompt: String,
    pub generation_route: String,
    pub graph_hash: String,
    pub geometry_hash: String,
    pub rig_hash: String,
    pub geometry_cells: u32,
    pub retopo_edges_per_extent: f32,
    pub resource_profile: Target,
    pub animation_fps: f32,
    pub animation_frames: usize,
    pub animation_duration_seconds: f32,
    pub unknown_action_terms: Vec<String>,
    pub motion_adaptations: Vec<String>,
    pub structural_validation: ValidationSummary,
    pub benchmark_status: &'static str,
    pub limitations: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct ValidationSummary {
    pub graph_issues: usize,
    pub geometry_issues: usize,
    pub rig_issues: usize,
    pub cross_artifact_issues: usize,
}

#[derive(Debug, Serialize)]
struct AnimationClip {
    format: &'static str,
    version: u32,
    fps: f32,
    // values[frame][channel] is interpreted using the parallel channels array.
    channels: Vec<String>,
    values: Vec<Vec<f32>>,
    root_positions_metres: Vec<[f32; 3]>,
    heading_radians: Vec<f32>,
    phase_definitions: Vec<action::Phase>,
    phase_indices: Vec<usize>,
    ballistic_frames: Vec<bool>,
    airborne_frames: Vec<bool>,
    static_balance_frames: Vec<bool>,
    action_spec: action::ActionSpec,
    adaptations: Vec<String>,
}

fn json_bytes<T: Serialize>(value: &T, label: &str) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(value).map_err(|e| format!("serialize {label}: {e}"))
}

fn ensure_output_is_empty(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    if !path.is_dir() {
        return Err(format!("output path is not a directory: {}", path.display()));
    }
    let mut entries = std::fs::read_dir(path)
        .map_err(|e| format!("read output directory {}: {e}", path.display()))?;
    if entries.next().is_some() {
        return Err(format!(
            "output directory must be empty to prevent mixing builds: {}",
            path.display()
        ));
    }
    Ok(())
}

/// Build one character through the actual native Rust pipeline and write a verified package.
///
/// This is a character asset package, not yet a playable game build. It serializes the
/// canonical data and motion channels so a runtime/exporter can consume them without
/// depending on Godot or the legacy Node worker.
pub fn build_character(
    prompt: &str,
    action_prompt: &str,
    output: impl AsRef<Path>,
    config: BuildConfig,
) -> Result<(Manifest, BuildReport), String> {
    let config = config.validate()?;
    if prompt.trim().is_empty() {
        return Err("character prompt cannot be empty".into());
    }
    if action_prompt.trim().is_empty() {
        return Err("action prompt cannot be empty".into());
    }

    let output = output.as_ref();
    ensure_output_is_empty(output)?;

    let geometry_quality = GeometryQuality {
        cells: config.cells,
        cage_cells: 20,
    };
    let retopo_quality = RetopoQuality {
        edges_per_extent: config.edges_per_extent,
        ..RetopoQuality::default()
    };
    let articulation_quality = ArticulationQuality::default();

    // Phase 2: prompt → body plan → geometry route → canonical graph/bundle/rig.
    let mut forged = forge::assemble::forge(prompt, geometry_quality)?;

    // Phase 3: replace the starter cage with the guided editable quad cage and bake maps.
    let retopo_outcome: RetopoOutcome =
        retopo::retopologize(&mut forged, retopo_quality, true)?;

    // Phase 4: compile the morphology skeleton, bind the production mesh and install
    // articulation data (including the current facial-shape implementation).
    let articulation_outcome: ArticulationOutcome =
        articulate::articulate(&mut forged, articulation_quality)?;

    // Phase 5: compile and install the animator-facing control rig.
    let control_rig = rig::compile_and_install(&mut forged)?;

    // A build is not packageable if its canonical graph, bundle and rig disagree.
    let graph_issues = forged.graph.validate();
    let geometry_issues = forged.bundle.validate();
    let rig_issues = forged.rig.validate();
    let cross_issues = canon::cross_validate(&forged.graph, &forged.bundle, &forged.rig);
    let validation = ValidationSummary {
        graph_issues: graph_issues.len(),
        geometry_issues: geometry_issues.len(),
        rig_issues: rig_issues.len(),
        cross_artifact_issues: cross_issues.len(),
    };
    if !graph_issues.is_empty()
        || !geometry_issues.is_empty()
        || !rig_issues.is_empty()
        || !cross_issues.is_empty()
    {
        let details = graph_issues
            .iter()
            .chain(geometry_issues.iter())
            .chain(rig_issues.iter())
            .chain(cross_issues.iter())
            .take(12)
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!(
            "native character pipeline failed canonical validation ({:?}): {details}",
            validation
        ));
    }

    // Phase 6: discover this rig's actual capabilities and synthesize an editable clip.
    let rig_map = RigMap::analyze(&control_rig)?;
    let action_spec = action::compile(action_prompt);
    let motion = synth::synthesize(&control_rig, &rig_map, &action_spec, config.fps)?;

    let animation = AnimationClip {
        format: "sailor-control-clip",
        version: 1,
        fps: motion.fps,
        channels: control_rig.channels.clone(),
        values: motion.values.clone(),
        root_positions_metres: motion
            .root
            .iter()
            .map(|p| [p.x, p.y, p.z])
            .collect(),
        heading_radians: motion.heading.clone(),
        phase_definitions: motion.phases.clone(),
        phase_indices: motion.phase_of.clone(),
        ballistic_frames: motion.ballistic.clone(),
        airborne_frames: motion.airborne.clone(),
        static_balance_frames: motion.static_.clone(),
        action_spec: motion.spec.clone(),
        adaptations: motion.log.clone(),
    };

    let graph_hash = format!("{:?}", forged.graph.content_hash());
    let geometry_hash = format!("{:?}", forged.bundle.content_hash());
    let rig_hash = format!("{:?}", forged.rig.content_hash());

    let report = BuildReport {
        format: "sailor-native-character-build-report",
        version: 1,
        asset_id: forged.spec.asset_id.clone(),
        source_prompt: prompt.to_string(),
        action_prompt: action_prompt.to_string(),
        generation_route: format!("{:?}", forged.route),
        graph_hash,
        geometry_hash,
        rig_hash,
        geometry_cells: config.cells,
        retopo_edges_per_extent: config.edges_per_extent,
        resource_profile: config.profile,
        animation_fps: motion.fps,
        animation_frames: motion.values.len(),
        animation_duration_seconds: motion.values.len() as f32 / motion.fps,
        unknown_action_terms: action_spec.unknown.clone(),
        motion_adaptations: motion.log.clone(),
        structural_validation: validation,
        benchmark_status: "SG-001..SG-005 are not run by this build command; run their explicit benchmark commands separately",
        limitations: vec![
            "This package contains canonical character data and editable control-channel animation, not a playable game or standalone runtime.",
            "The desktop/web/mobile profile sets resource-quality metadata; it does not produce EXE, WASM, APK, AAB or IPA binaries.",
            "Learned JCA/ARDY/GenRA motion priors remain unavailable until real weights and an inference runtime are connected.",
            "Visual fidelity and hardware-GPU acceptance are not established by canonical structural validation.",
            "This command is not yet connected to the hosted creator build queue or deployed start-build function.",
        ],
    };

    let package = CharacterPackage {
        format: PACKAGE_FORMAT,
        version: PACKAGE_VERSION,
        asset_id: forged.spec.asset_id.clone(),
        prompt: prompt.to_string(),
        coordinate_system: CoordinateSystem {
            units: "metres",
            up_axis: "+Y",
            forward_axis: "-Z",
            right_axis: "+X",
        },
        files: PackageFiles {
            graph: "character/graph.json",
            geometry: "character/geometry.json",
            rig: "character/rig.json",
            animation: "animation/action.json",
            retopology_report: "reports/retopology.json",
            articulation_report: "reports/articulation.json",
            build_report: "reports/build.json",
        },
    };

    let files = vec![
        (
            "sailor-character.json".to_string(),
            "character-package".to_string(),
            json_bytes(&package, "package manifest")?,
        ),
        (
            "character/graph.json".to_string(),
            "character-graph".to_string(),
            forged.graph.to_json().into_bytes(),
        ),
        (
            "character/geometry.json".to_string(),
            "geometry-bundle".to_string(),
            forged.bundle.to_json().into_bytes(),
        ),
        (
            "character/rig.json".to_string(),
            "rig-program".to_string(),
            json_bytes(&forged.rig, "canonical rig")?,
        ),
        (
            "animation/action.json".to_string(),
            "animation".to_string(),
            json_bytes(&animation, "animation clip")?,
        ),
        (
            "reports/retopology.json".to_string(),
            "quality-report".to_string(),
            json_bytes(&retopo_outcome, "retopology report")?,
        ),
        (
            "reports/articulation.json".to_string(),
            "quality-report".to_string(),
            json_bytes(&articulation_outcome, "articulation report")?,
        ),
        (
            "reports/build.json".to_string(),
            "build-report".to_string(),
            json_bytes(&report, "build report")?,
        ),
    ];

    let manifest = export::write(
        output,
        BundleInput {
            target: config.profile,
            files,
        },
    )
    .map_err(|e| format!("write native character package: {e}"))?;
    let verified = export::verify(output)
        .map_err(|e| format!("verify native character package: {e}"))?;
    if verified != manifest {
        return Err("native package manifest changed during verification".into());
    }

    Ok((manifest, report))
}

/// CLI handler called from main. Returns a build report on success.
pub fn run_cli() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let value = |name: &str| -> Option<&str> {
        args.iter()
            .position(|arg| arg == name)
            .and_then(|index| args.get(index + 1))
            .map(String::as_str)
    };

    let prompt = value("--prompt").ok_or("--build-character requires --prompt <text>")?;
    let output = value("--out").ok_or("--build-character requires --out <directory>")?;
    let action_prompt = value("--action").unwrap_or("idle");
    let profile = match value("--profile").unwrap_or("web") {
        "desktop" => Target::Desktop,
        "web" => Target::Web,
        "mobile" => Target::Mobile,
        other => return Err(format!("unknown --profile '{other}'; use desktop, web or mobile")),
    };
    let cells = value("--cells")
        .map(|v| v.parse::<u32>().map_err(|e| format!("invalid --cells: {e}")))
        .transpose()?
        .unwrap_or(96);
    let edges_per_extent = value("--edges")
        .map(|v| v.parse::<f32>().map_err(|e| format!("invalid --edges: {e}")))
        .transpose()?
        .unwrap_or(180.0);
    let fps = value("--fps")
        .map(|v| v.parse::<f32>().map_err(|e| format!("invalid --fps: {e}")))
        .transpose()?
        .unwrap_or(30.0);

    let (manifest, report) = build_character(
        prompt,
        action_prompt,
        PathBuf::from(output),
        BuildConfig {
            cells,
            edges_per_extent,
            fps,
            profile,
        },
    )?;

    println!(
        "Sailor native character package verified: {}",
        report.asset_id
    );
    println!(
        "route={} frames={} duration={:.2}s profile={:?}",
        report.generation_route,
        report.animation_frames,
        report.animation_duration_seconds,
        report.resource_profile
    );
    println!(
        "canonical validation: graph={} geometry={} rig={} cross={}",
        report.structural_validation.graph_issues,
        report.structural_validation.geometry_issues,
        report.structural_validation.rig_issues,
        report.structural_validation.cross_artifact_issues
    );
    println!("bundle files={} sha256={}", manifest.files.len(), manifest.bundle_sha256);
    println!("output={}", output);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_config_rejects_out_of_range_quality_values() {
        assert!(BuildConfig { cells: 23, ..Default::default() }.validate().is_err());
        assert!(BuildConfig { edges_per_extent: 0.0, ..Default::default() }.validate().is_err());
        assert!(BuildConfig { fps: f32::NAN, ..Default::default() }.validate().is_err());
    }

    #[test]
    fn build_config_accepts_supported_defaults() {
        assert!(BuildConfig::default().validate().is_ok());
    }

    #[test]
    fn nonempty_output_directory_is_never_overwritten() {
        let dir = std::env::temp_dir().join(format!("sailor-pipeline-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("keep.txt"), "keep").unwrap();
        assert!(ensure_output_is_empty(&dir).is_err());
        assert_eq!(std::fs::read_to_string(dir.join("keep.txt")).unwrap(), "keep");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
