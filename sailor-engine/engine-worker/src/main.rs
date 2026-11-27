mod queue;

use axum::{
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::PathBuf, sync::Arc, time::Duration};
use subtle::ConstantTimeEq;
use tokio::{process::Command, sync::Semaphore, time::timeout};

#[derive(Clone)]
struct AppState {
    secret: Arc<Vec<u8>>,
    engine_bin: PathBuf,
    slots: Arc<Semaphore>,
    timeout: Duration,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ForgeRequest {
    prompt: String,
    #[serde(default = "default_cells")]
    cells: u32,
    #[serde(default)]
    actions: Vec<String>,
}

fn default_cells() -> u32 { 96 }

#[derive(Serialize)]
struct ErrorBody { error: &'static str }

fn error(status: StatusCode, message: &'static str) -> (StatusCode, Json<ErrorBody>) {
    (status, Json(ErrorBody { error: message }))
}

fn validate_request(request: &ForgeRequest) -> Result<(), (StatusCode, Json<ErrorBody>)> {
    let prompt = request.prompt.trim();
    if prompt.is_empty() || prompt.chars().count() > 4000 {
        return Err(error(StatusCode::BAD_REQUEST, "prompt must contain 1–4000 characters"));
    }
    if !(32..=128).contains(&request.cells) {
        return Err(error(StatusCode::BAD_REQUEST, "cells must be between 32 and 128"));
    }
    if request.actions.len() > 6 || request.actions.iter().any(|a| a.trim().is_empty() || a.chars().count() > 200) {
        return Err(error(StatusCode::BAD_REQUEST, "actions must contain at most 6 entries of 1–200 characters"));
    }
    Ok(())
}

fn authorized(headers: &HeaderMap, expected: &[u8]) -> bool {
    let Some(actual) = headers.get("x-sailor-engine-secret").and_then(|v| v.to_str().ok()) else {
        return false;
    };
    actual.as_bytes().len() == expected.len()
        && bool::from(actual.as_bytes().ct_eq(expected))
}

async fn health(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    let ready = tokio::fs::metadata(&state.engine_bin).await.map(|m| m.is_file()).unwrap_or(false);
    let status = if ready { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    (status, Json(serde_json::json!({
        "ok": ready,
        "service": "sailor-rust-character-forge",
        "contract": "sailor.character-bundle/v1"
    })))
}

async fn forge(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ForgeRequest>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    if !authorized(&headers, &state.secret) {
        return Err(error(StatusCode::UNAUTHORIZED, "unauthorized"));
    }
    validate_request(&request)?;
    let prompt = request.prompt.trim();
    let _permit = state.slots.clone().try_acquire_owned()
        .map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE, "engine is at capacity"))?;
    let dir = tempfile::tempdir()
        .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "could not allocate job workspace"))?;
    let output_path = dir.path().join("character.bundle.json");
    let mut command = Command::new(&state.engine_bin);
    command.arg("--forge-prompt").arg(prompt)
        .arg("--forge-out").arg(&output_path)
        .arg("--cells").arg(request.cells.to_string());
    for action in &request.actions { command.arg("--action").arg(action); }
    let child = command.kill_on_drop(true).output();
    let result = timeout(state.timeout, child).await
        .map_err(|_| error(StatusCode::GATEWAY_TIMEOUT, "character generation timed out"))?
        .map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE, "engine process could not start"))?;
    if !result.status.success() {
        // Do not return stderr: engine diagnostics may contain filesystem or runtime details.
        return Err(error(StatusCode::UNPROCESSABLE_ENTITY, "character generation or canonical validation failed"));
    }
    let metadata = tokio::fs::metadata(&output_path).await
        .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "engine did not produce an artifact"))?;
    if metadata.len() == 0 || metadata.len() > 128 * 1024 * 1024 {
        return Err(error(StatusCode::INTERNAL_SERVER_ERROR, "engine artifact size is invalid"));
    }
    let bytes = tokio::fs::read(&output_path).await
        .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "could not read engine artifact"))?;
    let artifact: Value = serde_json::from_slice(&bytes)
        .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "engine artifact is not valid JSON"))?;
    if artifact.get("format").and_then(Value::as_str) != Some("sailor.character-bundle")
        || artifact.get("format_version").and_then(Value::as_u64) != Some(1)
        || artifact.get("production_graph").and_then(|v| v.get("schema_version")).and_then(Value::as_u64) != Some(1)
        || artifact.get("production_graph").and_then(|v| v.get("artifacts")).and_then(Value::as_array).is_none()
        || artifact.get("production_graph").and_then(|v| v.get("dependencies")).and_then(Value::as_array).is_none() {
        return Err(error(StatusCode::INTERNAL_SERVER_ERROR, "engine returned an unsupported artifact contract"));
    }
    Ok(Json(artifact))
}

#[tokio::main]
async fn main() {
    let secret = std::env::var("SAILOR_ENGINE_SECRET")
        .expect("SAILOR_ENGINE_SECRET must be set");
    assert!(secret.len() >= 32, "SAILOR_ENGINE_SECRET must be at least 32 characters");
    let engine_bin = PathBuf::from(std::env::var("SAILOR_ENGINE_BIN")
        .unwrap_or_else(|_| "/usr/local/bin/sailor-engine-core".into()));
    let concurrency = std::env::var("SAILOR_ENGINE_CONCURRENCY").ok()
        .and_then(|v| v.parse::<usize>().ok()).filter(|v| *v > 0 && *v <= 8).unwrap_or(2);
    let timeout_secs = std::env::var("SAILOR_ENGINE_TIMEOUT_SECS").ok()
        .and_then(|v| v.parse::<u64>().ok()).filter(|v| *v >= 30 && *v <= 1800).unwrap_or(600);
    let state = AppState {
        secret: Arc::new(secret.into_bytes()),
        engine_bin,
        slots: Arc::new(Semaphore::new(concurrency)),
        timeout: Duration::from_secs(timeout_secs),
    };
    let queue_config = queue::load_config()
        .unwrap_or_else(|error| panic!("queue configuration invalid: {error}"));
    if let Some(config) = queue_config {
        tokio::spawn(queue::run(
            config,
            state.engine_bin.clone(),
            state.timeout,
            state.slots.clone(),
        ));
    }
    let app = Router::new()
        .route("/health", get(health))
        .route("/v1/characters/forge", post(forge))
        .layer(DefaultBodyLimit::max(24 * 1024))
        .with_state(state);
    let addr = std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let listener = tokio::net::TcpListener::bind(&addr).await.expect("bind worker listener");
    println!("Sailor Rust character-forge worker listening on {addr}");
    axum::serve(listener, app).with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    }).await.expect("serve worker");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_header_requires_exact_constant_time_match() {
        let mut headers = HeaderMap::new();
        headers.insert("x-sailor-engine-secret", "a-very-long-test-secret-value-123456".parse().unwrap());
        assert!(authorized(&headers, b"a-very-long-test-secret-value-123456"));
        assert!(!authorized(&headers, b"a-very-long-test-secret-value-123457"));
        assert!(!authorized(&headers, b"short"));
        assert!(!authorized(&HeaderMap::new(), b"a-very-long-test-secret-value-123456"));
    }

    #[test]
    fn request_validation_enforces_all_bounds() {
        let valid = ForgeRequest { prompt: "stylized human".into(), cells: 96, actions: vec!["idle, breathing for 2s".into()] };
        assert!(validate_request(&valid).is_ok());

        let empty = ForgeRequest { prompt: "  ".into(), cells: 96, actions: vec![] };
        assert_eq!(validate_request(&empty).unwrap_err().0, StatusCode::BAD_REQUEST);

        let too_long = ForgeRequest { prompt: "x".repeat(4001), cells: 96, actions: vec![] };
        assert_eq!(validate_request(&too_long).unwrap_err().0, StatusCode::BAD_REQUEST);

        for cells in [31, 129] {
            let invalid = ForgeRequest { prompt: "stylized human".into(), cells, actions: vec![] };
            assert_eq!(validate_request(&invalid).unwrap_err().0, StatusCode::BAD_REQUEST);
        }

        let too_many = ForgeRequest { prompt: "human".into(), cells: 96, actions: vec!["idle".into(); 7] };
        assert_eq!(validate_request(&too_many).unwrap_err().0, StatusCode::BAD_REQUEST);

        let long_action = ForgeRequest { prompt: "human".into(), cells: 96, actions: vec!["x".repeat(201)] };
        assert_eq!(validate_request(&long_action).unwrap_err().0, StatusCode::BAD_REQUEST);
    }

    #[test]
    fn request_json_rejects_unknown_fields() {
        let parsed = serde_json::from_str::<ForgeRequest>(
            r#"{"prompt":"human","cells":96,"actions":[],"owner_id":"attacker"}"#
        );
        assert!(parsed.is_err());
    }
}
