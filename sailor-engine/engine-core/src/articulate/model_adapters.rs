//! External learned-articulation model adapter contract.
//!
//! Candidate research implementations are not silently downloaded or executed.
//! Every model must pass installation, checkpoint, dataset-rights and output
//! validation gates before it can become a production provider.
use crate::canon::articulation::{
    DatasetRights, ModelExecutionState, ModelProvider, ModelRunProvenance, RightsState,
    SailorArticulationIR,
};
use crate::canon::geometry_bundle::SailorCharacterGeometryBundle;
use crate::canon::graph::SailorCharacterGraph;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArticulationModelCandidate {
    pub provider: ModelProvider,
    pub model_version: String,
    pub code_license: String,
    pub checkpoint_license: String,
    pub checkpoint_digest: Option<String>,
    pub dataset_rights: DatasetRights,
    pub execution: ModelExecutionState,
    pub required_tasks: Vec<String>,
    pub input_contract: Vec<String>,
    pub checkpoint_source: Option<String>,
    pub required_hardware: Vec<String>,
    pub notes: Vec<String>,
}

fn unknown_rights(notes: &str) -> DatasetRights {
    DatasetRights {
        state: RightsState::Unknown,
        sources: Vec::new(),
        commercial_training_allowed: false,
        inference_use_allowed: false,
        redistribution_allowed: false,
        review_notes: notes.into(),
    }
}

pub struct ArticulationModelRegistry;

impl ArticulationModelRegistry {
    /// The model entries are inventory, not claims that weights are installed.
    /// Unknown rights are an execution blocker for production inference.
    pub fn candidates() -> Vec<ArticulationModelCandidate> {
        vec![
            ArticulationModelCandidate {
                provider: ModelProvider::TokenRig,
                model_version: "SkinTokens/TokenRig research checkpoint (version must be pinned by operator)".into(),
                code_license: "MIT (official SkinTokens repository)".into(),
                checkpoint_license: "MIT (published model card; pin the exact model revision)".into(),
                checkpoint_digest: None,
                dataset_rights: DatasetRights {
                    state: RightsState::Unknown,
                    sources: vec![
                        "Articulation-XL 2.0".into(),
                        "VRoid Hub".into(),
                        "ModelsResource".into(),
                    ],
                    commercial_training_allowed: false,
                    inference_use_allowed: false,
                    redistribution_allowed: false,
                    review_notes: "The repository code license does not establish checkpoint or training-source rights. Source dataset and checkpoint provenance have not been cleared for Sailor commercial use. Disabled until legal review and exact checkpoint digest are recorded.".into(),
                },
                execution: ModelExecutionState::DisabledByRightsGate,
                required_tasks: vec!["joint discovery".into(), "skeleton topology".into(), "skinning weights".into()],
                input_contract: vec![
                    "Static mesh: OBJ, FBX or GLB".into(),
                    "Optional existing skeleton for skin-only inference".into(),
                ],
                checkpoint_source: Some("https://huggingface.co/VAST-AI/SkinTokens".into()),
                required_hardware: vec![
                    "NVIDIA GPU with at least 14 GB VRAM".into(),
                    "CUDA Toolkit >= 12.1".into(),
                    "Python >= 3.11; PyTorch 2.7; flash-attn".into(),
                ],
                notes: vec!["Research candidate only; no inference performed by this registry.".into()],
            },
            ArticulationModelCandidate {
                provider: ModelProvider::UniRig,
                model_version: "UniRig research adapter (version/checkpoint not pinned)".into(),
                code_license: "MIT (official VAST-AI-Research repository)".into(),
                checkpoint_license: "MIT (published model card; pin the exact checkpoint scope and revision)".into(),
                checkpoint_digest: None,
                dataset_rights: unknown_rights("Training datasets and source-asset commercial permissions require separate clearance"),
                execution: ModelExecutionState::NotInstalled,
                required_tasks: vec!["articulation graph inference".into(), "rig hierarchy".into()],
                input_contract: vec![
                    "Static mesh inference; skeleton prediction and skinning prediction are separate tasks".into(),
                    "Do not treat the currently released checkpoint as a fully generalized end-to-end model".into(),
                ],
                checkpoint_source: Some("https://huggingface.co/VAST-AI/UniRig".into()),
                required_hardware: vec![
                    "CUDA-enabled GPU with at least 8 GB VRAM".into(),
                    "Python 3.11; PyTorch >= 2.3.1; spconv; torch-scatter; torch-cluster; Blender bpy 4.2".into(),
                ],
                notes: vec!["Research candidate only; no inference performed by this registry.".into()],
            },
            ArticulationModelCandidate {
                provider: ModelProvider::Puppeteer,
                model_version: "Puppeteer research adapter (version/checkpoint not pinned)".into(),
                code_license: "Apache-2.0 (official Seed3D repository)".into(),
                checkpoint_license: "Apache-2.0 (published Seed3D/Puppeteer model repository)".into(),
                checkpoint_digest: None,
                dataset_rights: unknown_rights("Training corpus and source-asset commercial permissions require separate clearance"),
                execution: ModelExecutionState::NotInstalled,
                required_tasks: vec!["rig inference".into(), "articulation prediction".into()],
                input_contract: vec![
                    "Static mesh for skeleton prediction".into(),
                    "Mesh plus predicted/refined skeleton for the separate skinning stage".into(),
                    "Deforming video is a separate motion-guidance input, not required for static rigging".into(),
                ],
                checkpoint_source: Some("https://huggingface.co/Seed3D/Puppeteer".into()),
                required_hardware: vec![
                    "Skeleton stage reports 4.6 GB VRAM; skinning stage 4.2 GB VRAM".into(),
                    "Python 3.10; PyTorch 2.1.1; CUDA 11.8; flash-attn 2.6.3".into(),
                ],
                notes: vec!["Research candidate only; no inference performed by this registry.".into()],
            },
            ArticulationModelCandidate {
                provider: ModelProvider::Rigel3D,
                model_version: "Rigel3D research adapter (version/checkpoint not pinned)".into(),
                code_license: "not yet published in the reviewed official project".into(),
                checkpoint_license: "not yet published".into(),
                checkpoint_digest: None,
                dataset_rights: unknown_rights("Rigel3D code, checkpoint and dataset release not yet available"),
                execution: ModelExecutionState::NotInstalled,
                required_tasks: vec!["articulation and deformation inference".into()],
                input_contract: vec![
                    "Image-conditioned 3D generation/rig-aware latent pipeline; not a drop-in static-mesh auto-rigger".into(),
                ],
                checkpoint_source: None,
                required_hardware: vec!["Official code/checkpoint release not yet available in the reviewed project page".into()],
                notes: vec!["Research candidate only; no inference performed by this registry.".into()],
            },
            ArticulationModelCandidate {
                provider: ModelProvider::RigMo,
                model_version: "RigMo research adapter (version/checkpoint not pinned)".into(),
                code_license: "requires verification".into(),
                checkpoint_license: "unknown".into(),
                checkpoint_digest: None,
                dataset_rights: unknown_rights("RigMo model and motion dataset provenance not reviewed"),
                execution: ModelExecutionState::NotInstalled,
                required_tasks: vec!["motion-conditioned articulation".into()],
                input_contract: vec![
                    "Observed deforming mesh sequence required".into(),
                    "A static single mesh is not a valid substitute for the published task input".into(),
                ],
                checkpoint_source: None,
                required_hardware: vec!["Research runtime and checkpoint availability need verification".into()],
                notes: vec!["Cross-frontier research candidate; F3 adapter pending.".into()],
            },
            ArticulationModelCandidate {
                provider: ModelProvider::Act,
                model_version: "ACT research adapter (version/checkpoint not pinned)".into(),
                code_license: "requires verification".into(),
                checkpoint_license: "unknown".into(),
                checkpoint_digest: None,
                dataset_rights: unknown_rights("ACT model and motion dataset provenance not reviewed"),
                execution: ModelExecutionState::NotInstalled,
                required_tasks: vec!["motion-conditioned articulation".into()],
                input_contract: vec![
                    "Use the paper's task-specific motion/geometry input protocol".into(),
                ],
                checkpoint_source: None,
                required_hardware: vec!["Research runtime and checkpoint availability need verification".into()],
                notes: vec!["Cross-frontier research candidate; F3 adapter pending.".into()],
            },
            ArticulationModelCandidate {
                provider: ModelProvider::AniGen,
                model_version: "AniGen research adapter (version/checkpoint not pinned)".into(),
                code_license: "requires verification".into(),
                checkpoint_license: "unknown".into(),
                checkpoint_digest: None,
                dataset_rights: unknown_rights("AniGen model and motion dataset provenance not reviewed"),
                execution: ModelExecutionState::NotInstalled,
                required_tasks: vec!["motion-conditioned articulation".into()],
                input_contract: vec![
                    "Image-conditioned generation; assess the produced mesh independently of its input image".into(),
                ],
                checkpoint_source: None,
                required_hardware: vec!["Research runtime and checkpoint availability need verification".into()],
                notes: vec!["Cross-frontier research candidate; F3 adapter pending.".into()],
            },
            ArticulationModelCandidate {
                provider: ModelProvider::Anymate,
                model_version: "Anymate research baseline (version/checkpoint not pinned)".into(),
                code_license: "no LICENSE file found in the reviewed official GitHub repository".into(),
                checkpoint_license: "Apache-2.0 (published yfdeng/Anymate checkpoint repository)".into(),
                checkpoint_digest: None,
                dataset_rights: DatasetRights {
                    state: RightsState::Unknown,
                    sources: vec!["Anymate corpus and underlying public 3D source collections".into()],
                    commercial_training_allowed: false,
                    inference_use_allowed: false,
                    redistribution_allowed: false,
                    review_notes: "Checkpoint repo publishes Apache-2.0, but the reviewed official source-code repository has no LICENSE file and the 230K source-asset dataset permissions need separate commercial review. Keep integration disabled until both are cleared.".into(),
                },
                execution: ModelExecutionState::NotInstalled,
                required_tasks: vec!["joint detection".into(), "part connectivity".into(), "skin weights".into()],
                input_contract: vec![
                    "Static mesh through joint prediction, connectivity prediction and skinning prediction stages".into(),
                ],
                checkpoint_source: Some("https://huggingface.co/yfdeng/Anymate".into()),
                required_hardware: vec![
                    "GPU inference runtime; published training setup uses 8 GPUs".into(),
                    "Repository environment.yml and pinned checkpoint versions must be followed".into(),
                ],
                notes: vec!["Research comparison candidate only; no inference performed by this registry.".into()],
            },
        ]
    }

    pub fn is_executable(candidate: &ArticulationModelCandidate) -> bool {
        candidate.execution == ModelExecutionState::Ready
            && candidate.dataset_rights.state == RightsState::Approved
            && candidate.dataset_rights.inference_use_allowed
            && !candidate.checkpoint_digest.as_deref().unwrap_or("").is_empty()
            && !candidate.model_version.trim().is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArticulationModelInput {
    pub schema_version: u32,
    pub prompt: String,
    pub graph: SailorCharacterGraph,
    pub geometry: SailorCharacterGeometryBundle,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArticulationModelOutput {
    pub articulation: SailorArticulationIR,
    pub provenance: ModelRunProvenance,
    pub diagnostics: Vec<String>,
}

pub trait ArticulationModelAdapter {
    fn provider(&self) -> ModelProvider;
    fn model_version(&self) -> &str;
    fn infer(&self, input: &ArticulationModelInput) -> Result<ArticulationModelOutput, String>;
}

/// JSON-over-stdin process boundary for specialist model runtimes. The worker
/// must return one canonical SailorArticulationIR JSON document on stdout.
#[derive(Debug, Clone)]
pub struct ExternalCommandAdapter {
    pub provider: ModelProvider,
    pub model_version: String,
    pub executable: String,
    pub args: Vec<String>,
    pub code_license: String,
    pub checkpoint_license: String,
    pub checkpoint_digest: String,
    pub dataset_rights: DatasetRights,
    pub timeout_seconds: u64,
}

impl ArticulationModelAdapter for ExternalCommandAdapter {
    fn provider(&self) -> ModelProvider { self.provider }
    fn model_version(&self) -> &str { &self.model_version }

    fn infer(&self, input: &ArticulationModelInput) -> Result<ArticulationModelOutput, String> {
        if self.dataset_rights.state != RightsState::Approved || !self.dataset_rights.inference_use_allowed {
            return Err("model inference blocked: dataset/checkpoint rights are not approved".into());
        }
        if self.checkpoint_digest.trim().is_empty() || self.model_version.trim().is_empty() {
            return Err("model inference blocked: checkpoint digest and pinned version are required".into());
        }
        if self.timeout_seconds == 0 {
            return Err("model adapter timeout must be greater than zero".into());
        }
        let payload = serde_json::to_vec(input).map_err(|e| format!("serialize model input: {e}"))?;
        let mut child = Command::new(&self.executable)
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("start articulation model adapter: {e}"))?;
        let stdin_pipe = child.stdin.take().ok_or("model adapter stdin unavailable")?;
        let stdin_thread = thread::spawn(move || {
            let mut stdin = stdin_pipe;
            stdin.write_all(&payload)
        });

        // Drain both output pipes concurrently and feed stdin on a third thread
        // so a verbose or non-reading worker cannot deadlock before the deadline.
        let mut stdout_pipe = child.stdout.take().ok_or("model adapter stdout unavailable")?;
        let mut stderr_pipe = child.stderr.take().ok_or("model adapter stderr unavailable")?;
        let stdout_thread = thread::spawn(move || {
            let mut bytes = Vec::new();
            stdout_pipe.read_to_end(&mut bytes).map(|_| bytes)
        });
        let stderr_thread = thread::spawn(move || {
            let mut bytes = Vec::new();
            stderr_pipe.read_to_end(&mut bytes).map(|_| bytes)
        });

        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if started.elapsed() >= Duration::from_secs(self.timeout_seconds) {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = stdin_thread.join();
                        let _ = stdout_thread.join();
                        let _ = stderr_thread.join();
                        return Err(format!(
                            "model adapter exceeded {} second timeout and was terminated",
                            self.timeout_seconds
                        ));
                    }
                    thread::sleep(Duration::from_millis(25));
                }
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdin_thread.join();
                    let _ = stdout_thread.join();
                    let _ = stderr_thread.join();
                    return Err(format!("poll model adapter process: {error}"));
                }
            }
        };
        stdin_thread.join()
            .map_err(|_| "model adapter stdin writer panicked")?
            .map_err(|e| format!("write model input: {e}"))?;
        let stdout = stdout_thread.join()
            .map_err(|_| "model adapter stdout reader panicked")?
            .map_err(|e| format!("read model adapter stdout: {e}"))?;
        let stderr = stderr_thread.join()
            .map_err(|_| "model adapter stderr reader panicked")?
            .map_err(|e| format!("read model adapter stderr: {e}"))?;
        if !status.success() {
            return Err(format!(
                "model adapter failed ({:?}): {}",
                status.code(),
                String::from_utf8_lossy(&stderr)
            ));
        }
        let stdout = String::from_utf8(stdout).map_err(|e| format!("model adapter output is not UTF-8: {e}"))?;
        let mut articulation = SailorArticulationIR::from_json(&stdout)
            .map_err(|e| format!("model adapter returned invalid SailorArticulationIR: {e}"))?;
        if articulation.asset_id != input.graph.asset_id {
            return Err("model adapter returned an articulation for a different asset".into());
        }
        if articulation.graph_hash.as_ref() != Some(&input.graph.content_hash()) {
            return Err("model adapter returned an articulation for a different graph revision".into());
        }
        let mut geometry_without_ir = input.geometry.clone();
        geometry_without_ir.articulation_ir = None;
        if articulation.geometry_hash.as_ref() != Some(&geometry_without_ir.content_hash()) {
            return Err("model adapter returned an articulation for a different geometry revision".into());
        }
        if !articulation.validation.passed {
            return Err(format!("model adapter output failed its own validation: {:?}", articulation.validation.errors));
        }
        let provenance = ModelRunProvenance {
            provider: self.provider,
            model_version: self.model_version.clone(),
            execution: ModelExecutionState::Executed,
            code_license: self.code_license.clone(),
            checkpoint_license: self.checkpoint_license.clone(),
            checkpoint_digest: Some(self.checkpoint_digest.clone()),
            dataset_rights: self.dataset_rights.clone(),
            hardware: None,
            elapsed_ms: None,
            details: vec!["executed through the versioned JSON stdin/stdout adapter contract".into()],
        };
        articulation.model_runs.push(provenance.clone());
        Ok(ArticulationModelOutput { articulation, provenance, diagnostics: Vec::new() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn research_candidates_are_not_executable_by_default() {
        for candidate in ArticulationModelRegistry::candidates() {
            assert!(!ArticulationModelRegistry::is_executable(&candidate));
        }
    }

    #[test]
    fn external_adapter_terminates_a_worker_that_exceeds_its_deadline() {
        let adapter = ExternalCommandAdapter {
            provider: ModelProvider::External,
            model_version: "test-timeout".into(),
            executable: "sh".into(),
            args: vec!["-c".into(), "exec sleep 5".into()],
            code_license: "test".into(),
            checkpoint_license: "test".into(),
            checkpoint_digest: "sha256:test".into(),
            timeout_seconds: 1,
            dataset_rights: DatasetRights {
                state: RightsState::Approved,
                sources: vec!["test fixture".into()],
                commercial_training_allowed: false,
                inference_use_allowed: true,
                redistribution_allowed: false,
                review_notes: "isolated timeout test".into(),
            },
        };
        let graph = SailorCharacterGraph::new(
            "asset.timeout", "timeout test",
            crate::canon::graph::Provenance {
                generator: "test".into(), route: "test".into(), seed: 2, notes: Vec::new()
            },
        );
        let input = ArticulationModelInput {
            schema_version: 1,
            prompt: "test".into(),
            graph,
            geometry: SailorCharacterGeometryBundle::new("asset.timeout"),
        };
        let error = adapter.infer(&input).unwrap_err();
        assert!(error.contains("timeout"), "{error}");
    }

    #[test]
    fn external_adapter_blocks_unknown_rights_before_spawn() {
        let adapter = ExternalCommandAdapter {
            provider: ModelProvider::TokenRig,
            model_version: "unreviewed".into(),
            executable: "this-executable-must-never-run".into(),
            args: Vec::new(),
            code_license: "MIT".into(),
            checkpoint_license: "unknown".into(),
            checkpoint_digest: "sha256:placeholder".into(),
            timeout_seconds: 600,
            dataset_rights: DatasetRights {
                state: RightsState::Unknown,
                sources: vec!["unreviewed".into()],
                commercial_training_allowed: false,
                inference_use_allowed: false,
                redistribution_allowed: false,
                review_notes: "not cleared".into(),
            },
        };
        let graph = SailorCharacterGraph::new(
            "asset.test", "test",
            crate::canon::graph::Provenance { generator: "test".into(), route: "test".into(), seed: 1, notes: Vec::new() },
        );
        let input = ArticulationModelInput {
            schema_version: 1,
            prompt: "test".into(),
            graph,
            geometry: SailorCharacterGeometryBundle::new("asset.test"),
        };
        assert!(adapter.infer(&input).unwrap_err().contains("rights are not approved"));
    }
}
