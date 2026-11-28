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
use std::io::Write;
use std::process::{Command, Stdio};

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
                code_license: "MIT (official repository)".into(),
                checkpoint_license: "unknown; checkpoint-specific license must be reviewed independently of the MIT code license".into(),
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
                required_hardware: vec!["CUDA-capable GPU; verify the pinned repository requirements".into()],
                notes: vec!["Research candidate only; no inference performed by this registry.".into()],
            },
            ArticulationModelCandidate {
                provider: ModelProvider::UniRig,
                model_version: "UniRig research adapter (version/checkpoint not pinned)".into(),
                code_license: "requires verification".into(),
                checkpoint_license: "unknown".into(),
                checkpoint_digest: None,
                dataset_rights: unknown_rights("UniRig training corpus and checkpoint provenance not reviewed"),
                execution: ModelExecutionState::NotInstalled,
                required_tasks: vec!["articulation graph inference".into(), "rig hierarchy".into()],
                required_hardware: vec!["runtime and accelerator requirements not pinned".into()],
                notes: vec!["Research candidate only; no inference performed by this registry.".into()],
            },
            ArticulationModelCandidate {
                provider: ModelProvider::Puppeteer,
                model_version: "Puppeteer research adapter (version/checkpoint not pinned)".into(),
                code_license: "requires verification".into(),
                checkpoint_license: "unknown".into(),
                checkpoint_digest: None,
                dataset_rights: unknown_rights("Puppeteer training corpus and checkpoint provenance not reviewed"),
                execution: ModelExecutionState::NotInstalled,
                required_tasks: vec!["rig inference".into(), "articulation prediction".into()],
                required_hardware: vec!["runtime and accelerator requirements not pinned".into()],
                notes: vec!["Research candidate only; no inference performed by this registry.".into()],
            },
            ArticulationModelCandidate {
                provider: ModelProvider::Rigel3D,
                model_version: "Rigel3D research adapter (version/checkpoint not pinned)".into(),
                code_license: "requires verification".into(),
                checkpoint_license: "unknown".into(),
                checkpoint_digest: None,
                dataset_rights: unknown_rights("Rigel3D training corpus and checkpoint provenance not reviewed"),
                execution: ModelExecutionState::NotInstalled,
                required_tasks: vec!["articulation and deformation inference".into()],
                required_hardware: vec!["runtime and accelerator requirements not pinned".into()],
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
                required_hardware: vec!["runtime and accelerator requirements not pinned".into()],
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
                required_hardware: vec!["runtime and accelerator requirements not pinned".into()],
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
                required_hardware: vec!["runtime and accelerator requirements not pinned".into()],
                notes: vec!["Cross-frontier research candidate; F3 adapter pending.".into()],
            },
            ArticulationModelCandidate {
                provider: ModelProvider::Anymate,
                model_version: "Anymate research baseline (version/checkpoint not pinned)".into(),
                code_license: "requires verification".into(),
                checkpoint_license: "unknown".into(),
                checkpoint_digest: None,
                dataset_rights: DatasetRights {
                    state: RightsState::Unknown,
                    sources: vec!["Anymate training corpus; exact source inventory unavailable".into()],
                    commercial_training_allowed: false,
                    inference_use_allowed: false,
                    redistribution_allowed: false,
                    review_notes: "Code, weights and data permissions must be independently reviewed before any deployment.".into(),
                },
                execution: ModelExecutionState::NotInstalled,
                required_tasks: vec!["joint detection".into(), "part connectivity".into(), "skin weights".into()],
                required_hardware: vec!["GPU/runtime requirements not pinned".into()],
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
        let payload = serde_json::to_vec(input).map_err(|e| format!("serialize model input: {e}"))?;
        let mut child = Command::new(&self.executable)
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("start articulation model adapter: {e}"))?;
        {
            let stdin = child.stdin.as_mut().ok_or("model adapter stdin unavailable")?;
            stdin.write_all(&payload).map_err(|e| format!("write model input: {e}"))?;
        }
        let output = child.wait_with_output().map_err(|e| format!("wait for model adapter: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "model adapter failed ({:?}): {}",
                output.status.code(),
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        let stdout = String::from_utf8(output.stdout).map_err(|e| format!("model adapter output is not UTF-8: {e}"))?;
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
    fn external_adapter_blocks_unknown_rights_before_spawn() {
        let adapter = ExternalCommandAdapter {
            provider: ModelProvider::TokenRig,
            model_version: "unreviewed".into(),
            executable: "this-executable-must-never-run".into(),
            args: Vec::new(),
            code_license: "MIT".into(),
            checkpoint_license: "unknown".into(),
            checkpoint_digest: "sha256:placeholder".into(),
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
