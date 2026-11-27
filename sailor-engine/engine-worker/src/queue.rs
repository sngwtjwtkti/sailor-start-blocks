use reqwest::{Client, StatusCode, Url};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, process::Stdio, sync::Arc, time::{Duration, Instant}};
use tokio::{
    process::{Child, Command},
    sync::{OwnedSemaphorePermit, Semaphore},
    time::{interval, sleep, timeout},
};

const MAX_ARTIFACT_BYTES: u64 = 128 * 1024 * 1024;
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub struct Config {
    supabase_url: Url,
    storage_url: Url,
    service_role_key: Arc<String>,
    worker_id: String,
    release: String,
    cost_usd_per_second: f64,
    poll_interval: Duration,
}

#[derive(Debug, Deserialize, Clone)]
struct Job {
    id: String,
    owner_id: String,
    prompt: String,
    cells: u32,
    #[serde(default)]
    actions: Vec<String>,
}

#[derive(Debug)]
struct JobError {
    code: &'static str,
    lease_lost: bool,
}
impl JobError {
    fn new(code: &'static str) -> Self { Self { code, lease_lost: false } }
    fn lease_lost() -> Self { Self { code: "LEASE_LOST", lease_lost: true } }
}

fn queue_enabled(value: Option<&str>) -> bool {
    value.map(|v| v.eq_ignore_ascii_case("true") || v == "1").unwrap_or(false)
}

pub fn load_config() -> Result<Option<Config>, String> {
    if !queue_enabled(std::env::var("SAILOR_ENGINE_QUEUE_ENABLED").ok().as_deref()) {
        return Ok(None);
    }
    let get = |name: &str| std::env::var(name)
        .map_err(|_| format!("{name} is required when SAILOR_ENGINE_QUEUE_ENABLED is true"));
    let raw_url = get("SUPABASE_URL")?;
    let supabase_url = Url::parse(raw_url.trim_end_matches('/'))
        .map_err(|_| "SUPABASE_URL is invalid".to_string())?;
    if supabase_url.scheme() != "https"
        && !matches!(supabase_url.host_str(), Some("localhost") | Some("127.0.0.1")) {
        return Err("SUPABASE_URL must use HTTPS outside local development".into());
    }
    let storage_url = if let Ok(raw) = std::env::var("SUPABASE_STORAGE_URL") {
        Url::parse(raw.trim_end_matches('/')).map_err(|_| "SUPABASE_STORAGE_URL is invalid".to_string())?
    } else {
        let mut direct = supabase_url.clone();
        if let Some(host) = supabase_url.host_str() {
            if let Some(project) = host.strip_suffix(".supabase.co") {
                direct.set_host(Some(&format!("{project}.storage.supabase.co")))
                    .map_err(|_| "could not derive direct Storage hostname".to_string())?;
            }
        }
        direct
    };
    if storage_url.scheme() != "https"
        && !matches!(storage_url.host_str(), Some("localhost") | Some("127.0.0.1")) {
        return Err("SUPABASE_STORAGE_URL must use HTTPS outside local development".into());
    }
    let key = get("SUPABASE_SERVICE_ROLE_KEY")?;
    if key.len() < 32 { return Err("SUPABASE_SERVICE_ROLE_KEY is too short".into()); }
    let worker_id = get("SAILOR_ENGINE_WORKER_ID")?;
    let release = get("SAILOR_ENGINE_RELEASE")?;
    if worker_id.trim().is_empty() || worker_id.len() > 128 {
        return Err("SAILOR_ENGINE_WORKER_ID must be 1–128 bytes".into());
    }
    if release.trim().is_empty() || release.len() > 128 {
        return Err("SAILOR_ENGINE_RELEASE must be 1–128 bytes".into());
    }
    let cost_usd_per_second = get("SAILOR_ENGINE_COST_USD_PER_SECOND")?
        .parse::<f64>().map_err(|_| "SAILOR_ENGINE_COST_USD_PER_SECOND must be numeric".to_string())?;
    if !cost_usd_per_second.is_finite() || cost_usd_per_second <= 0.0 {
        return Err("SAILOR_ENGINE_COST_USD_PER_SECOND must be finite and greater than zero".into());
    }
    let poll_ms = std::env::var("SAILOR_ENGINE_POLL_MS").ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| (250..=60_000).contains(v)).unwrap_or(2_000);
    Ok(Some(Config {
        supabase_url,
        storage_url,
        service_role_key: Arc::new(key),
        worker_id,
        release,
        cost_usd_per_second,
        poll_interval: Duration::from_millis(poll_ms),
    }))
}

fn endpoint(base: &Url, segments: &[&str]) -> Result<Url, JobError> {
    let mut url = base.clone();
    {
        let mut path = url.path_segments_mut().map_err(|_| JobError::new("INVALID_SUPABASE_URL"))?;
        path.pop_if_empty();
        path.extend(segments.iter().copied());
    }
    Ok(url)
}

fn valid_uuid(value: &str) -> bool {
    value.len() == 36 && value.bytes().enumerate().all(|(i, b)| {
        if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() }
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn artifact_valid(value: &Value) -> bool {
    value.get("format").and_then(Value::as_str) == Some("sailor.character-bundle")
        && value.get("format_version").and_then(Value::as_u64) == Some(1)
        && value.get("graph").is_some()
        && value.get("geometry").is_some()
        && value.get("rig").is_some()
        && value.get("production_graph").and_then(|v| v.get("schema_version")).and_then(Value::as_u64) == Some(1)
        && value.get("production_graph").and_then(|v| v.get("artifacts")).and_then(Value::as_array).is_some()
        && value.get("production_graph").and_then(|v| v.get("dependencies")).and_then(Value::as_array).is_some()
        && value.get("hashes").and_then(Value::as_object).is_some()
        && value.get("counts").and_then(Value::as_object).is_some()
}

fn artifact_metadata(value: &Value) -> Value {
    json!({
        "format": value.get("format").cloned().unwrap_or(Value::Null),
        "format_version": value.get("format_version").cloned().unwrap_or(Value::Null),
        "engine": value.get("engine").cloned().unwrap_or(Value::Null),
        "route": value.get("route").cloned().unwrap_or(Value::Null),
        "seed": value.get("seed").cloned().unwrap_or(Value::Null),
        "hashes": value.get("hashes").cloned().unwrap_or(Value::Null),
        "counts": value.get("counts").cloned().unwrap_or(Value::Null),
        "stages": value.get("stages").cloned().unwrap_or(Value::Null),
        "provenance": value.get("provenance").cloned().unwrap_or(Value::Null),
        "production_graph": value.get("production_graph").cloned().unwrap_or(Value::Null)
    })
}

async fn rpc(client: &Client, config: &Config, name: &str, body: Value) -> Result<Value, JobError> {
    let url = endpoint(&config.supabase_url, &["rest", "v1", "rpc", name])?;
    let response = client.post(url)
        .header("apikey", config.service_role_key.as_str())
        .bearer_auth(config.service_role_key.as_str())
        .json(&body)
        .send().await.map_err(|_| JobError::new("SUPABASE_UNREACHABLE"))?;
    if !response.status().is_success() {
        return Err(JobError::new("SUPABASE_REQUEST_FAILED"));
    }
    response.json::<Value>().await.map_err(|_| JobError::new("SUPABASE_INVALID_RESPONSE"))
}

fn postgres_now() -> String {
    // Format the system clock as a UTC RFC 3339 timestamp without another runtime dependency.
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = seconds.div_euclid(86_400);
    let day_seconds = seconds.rem_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += if month <= 2 { 1 } else { 0 };
    let hour = day_seconds / 3_600;
    let minute = (day_seconds % 3_600) / 60;
    let second = day_seconds % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

async fn register(client: &Client, config: &Config) -> Result<(), JobError> {
    let mut url = endpoint(&config.supabase_url, &["rest", "v1", "character_engine_workers"])?;
    url.query_pairs_mut().append_pair("on_conflict", "worker");
    let response = client.post(url)
        .header("apikey", config.service_role_key.as_str())
        .bearer_auth(config.service_role_key.as_str())
        .header("Prefer", "resolution=merge-duplicates,return=minimal")
        .json(&json!({
            "worker": config.worker_id,
            "release": config.release,
            "version": env!("CARGO_PKG_VERSION"),
            // claim RPC rejects worker registrations older than one minute; PostgREST
            // upserts do not invoke a column's DEFAULT on conflict, so refresh it explicitly.
            "updated_at": postgres_now()
        }))
        .send().await.map_err(|_| JobError::new("WORKER_REGISTRATION_FAILED"))?;
    if !response.status().is_success() {
        return Err(JobError::new("WORKER_REGISTRATION_FAILED"));
    }
    Ok(())
}

async fn claim(client: &Client, config: &Config) -> Result<Option<Job>, JobError> {
    let value = rpc(client, config, "claim_character_asset_job", json!({
        "p_worker": config.worker_id,
        "p_release": config.release
    })).await?;
    let mut jobs: Vec<Job> = serde_json::from_value(value)
        .map_err(|_| JobError::new("INVALID_CLAIM_RESPONSE"))?;
    if jobs.is_empty() { return Ok(None); }
    if jobs.len() != 1 { return Err(JobError::new("INVALID_CLAIM_RESPONSE")); }
    let job = jobs.remove(0);
    if !valid_uuid(&job.id) || !valid_uuid(&job.owner_id)
        || job.prompt.trim().is_empty() || job.prompt.chars().count() > 4000
        || !(32..=128).contains(&job.cells) || job.actions.len() > 6
        || job.actions.iter().any(|v| v.trim().is_empty() || v.chars().count() > 200) {
        return Err(JobError::new("INVALID_CLAIMED_JOB"));
    }
    Ok(Some(job))
}

async fn heartbeat(client: &Client, config: &Config, job: &Job) -> Result<bool, JobError> {
    let value = rpc(client, config, "heartbeat_character_asset_job", json!({
        "p_job": job.id,
        "p_worker": config.worker_id,
        "p_release": config.release
    })).await.map_err(|_| JobError::lease_lost())?;
    if value.get("ok").and_then(Value::as_bool) != Some(true) {
        return Err(JobError::lease_lost());
    }
    Ok(value.get("cancel_requested").and_then(Value::as_bool) == Some(true))
}

async fn fail(client: &Client, config: &Config, job: &Job, code: &'static str, compute_ms: u64) {
    let _ = rpc(client, config, "fail_character_asset_job", json!({
        "p_job": job.id,
        "p_worker": config.worker_id,
        "p_release": config.release,
        "p_error_code": code,
        "p_compute_ms": compute_ms
    })).await;
}

async fn run_engine(
    client: &Client,
    config: &Config,
    job: &Job,
    engine_bin: &PathBuf,
    output: &std::path::Path,
) -> Result<Duration, JobError> {
    let mut command = Command::new(engine_bin);
    command.arg("--forge-prompt").arg(job.prompt.trim())
        .arg("--forge-out").arg(output)
        .arg("--cells").arg(job.cells.to_string())
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .kill_on_drop(true);
    for action in &job.actions { command.arg("--action").arg(action); }
    let mut child: Child = command.spawn().map_err(|_| JobError::new("ENGINE_START_FAILED"))?;
    let started = Instant::now();
    let mut pulse = interval(HEARTBEAT_INTERVAL);
    pulse.tick().await;
    loop {
        tokio::select! {
            status = child.wait() => {
                let status = status.map_err(|_| JobError::new("ENGINE_WAIT_FAILED"))?;
                if !status.success() { return Err(JobError::new("ENGINE_EXIT_FAILED")); }
                return Ok(started.elapsed());
            }
            _ = pulse.tick() => {
                if heartbeat(client, config, job).await? {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    return Err(JobError::new("JOB_CANCELLED"));
                }
            }
        }
    }
}

fn base64(value: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = value.as_bytes();
    let mut out = String::with_capacity(((bytes.len() + 2) / 3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as usize;
        let b = *chunk.get(1).unwrap_or(&0) as usize;
        let c = *chunk.get(2).unwrap_or(&0) as usize;
        out.push(TABLE[a >> 2] as char);
        out.push(TABLE[((a & 3) << 4) | (b >> 4)] as char);
        if chunk.len() > 1 { out.push(TABLE[((b & 15) << 2) | (c >> 6)] as char); } else { out.push('='); }
        if chunk.len() > 2 { out.push(TABLE[c & 63] as char); } else { out.push('='); }
    }
    out
}

fn upload_offset(response: &reqwest::Response) -> Result<usize, JobError> {
    response.headers().get("Upload-Offset")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<usize>().ok())
        .ok_or_else(|| JobError::new("TUS_INVALID_OFFSET"))
}

async fn tus_upload(client: &Client, config: &Config, job: &Job, object_path: &str, bytes: &[u8]) -> Result<(), JobError> {
    const CHUNK_BYTES: usize = 6 * 1024 * 1024;
    let endpoint = endpoint(&config.storage_url, &["storage", "v1", "upload", "resumable"])?;
    let metadata = [
        ("bucketName", "character-assets"),
        ("objectName", object_path),
        ("contentType", "application/json"),
        ("cacheControl", "0"),
    ].iter().map(|(key, value)| format!("{key} {}", base64(value))).collect::<Vec<_>>().join(",");

    let created = client.post(endpoint)
        .header("apikey", config.service_role_key.as_str())
        .bearer_auth(config.service_role_key.as_str())
        .header("Tus-Resumable", "1.0.0")
        .header("Upload-Length", bytes.len().to_string())
        .header("Upload-Metadata", metadata)
        .header("x-upsert", "false")
        .send().await.map_err(|_| JobError::new("TUS_CREATE_FAILED"))?;
    if created.status() != StatusCode::CREATED {
        return Err(JobError::new("TUS_CREATE_FAILED"));
    }
    let location = created.headers().get("Location")
        .and_then(|v| v.to_str().ok()).ok_or_else(|| JobError::new("TUS_LOCATION_MISSING"))?
        .to_string();
    let upload_url = created.url().join(&location).map_err(|_| JobError::new("TUS_LOCATION_INVALID"))?;

    let mut offset = 0usize;
    let mut retries = 0u8;
    while offset < bytes.len() {
        let end = (offset + CHUNK_BYTES).min(bytes.len());
        let patch = client.patch(upload_url.clone())
            .header("apikey", config.service_role_key.as_str())
            .bearer_auth(config.service_role_key.as_str())
            .header("Tus-Resumable", "1.0.0")
            .header("Upload-Offset", offset.to_string())
            .header("Content-Type", "application/offset+octet-stream")
            .body(bytes[offset..end].to_vec())
            .send().await;

        match patch {
            Ok(response) if response.status().is_success() => {
                let next = upload_offset(&response)?;
                if next <= offset || next > bytes.len() {
                    return Err(JobError::new("TUS_INVALID_OFFSET"));
                }
                offset = next;
                retries = 0;
            }
            _ => {
                // A timed-out PATCH may have reached Storage. HEAD determines whether to resume
                // from the committed offset or retry the same chunk.
                let head = client.head(upload_url.clone())
                    .header("apikey", config.service_role_key.as_str())
                    .bearer_auth(config.service_role_key.as_str())
                    .header("Tus-Resumable", "1.0.0")
                    .send().await.map_err(|_| JobError::new("TUS_RESUME_FAILED"))?;
                if !head.status().is_success() {
                    return Err(JobError::new("TUS_RESUME_FAILED"));
                }
                let next = upload_offset(&head)?;
                if next < offset || next > bytes.len() {
                    return Err(JobError::new("TUS_INVALID_OFFSET"));
                }
                if next == offset {
                    retries += 1;
                    if retries > 3 { return Err(JobError::new("TUS_CHUNK_FAILED")); }
                    continue;
                }
                offset = next;
                retries = 0;
            }
        }
    }
    let _ = job;
    Ok(())
}

async fn upload(client: &Client, config: &Config, job: &Job, bytes: &[u8], hash: &str) -> Result<String, JobError> {
    if !valid_uuid(&job.owner_id) || !valid_uuid(&job.id) {
        return Err(JobError::new("INVALID_JOB_ID"));
    }
    let path = format!("{}/{}/character.bundle.json", job.owner_id, job.id);
    let get_url = endpoint(&config.storage_url, &[
        "storage", "v1", "object", "authenticated", "character-assets",
        &job.owner_id, &job.id, "character.bundle.json"
    ])?;

    // The bucket is private. Read its authenticated route and reuse a prior retry upload only
    // when the full object hash matches. Never overwrite an existing object.
    let existing = client.get(get_url)
        .header("apikey", config.service_role_key.as_str())
        .bearer_auth(config.service_role_key.as_str())
        .send().await.map_err(|_| JobError::new("STORAGE_CHECK_FAILED"))?;
    if existing.status().is_success() {
        let saved = existing.bytes().await.map_err(|_| JobError::new("STORAGE_READ_FAILED"))?;
        if saved.len() as u64 <= MAX_ARTIFACT_BYTES && sha256_hex(&saved) == hash {
            return Ok(path);
        }
        return Err(JobError::new("ARTIFACT_PATH_COLLISION"));
    }
    if existing.status() != StatusCode::NOT_FOUND {
        return Err(JobError::new("STORAGE_CHECK_FAILED"));
    }

    tus_upload(client, config, job, &path, bytes).await?;
    Ok(path)
}

async fn upload_with_heartbeat(
    client: &Client,
    config: &Config,
    job: &Job,
    bytes: &[u8],
    hash: &str,
) -> Result<String, JobError> {
    let upload_future = upload(client, config, job, bytes, hash);
    tokio::pin!(upload_future);
    let mut pulse = interval(HEARTBEAT_INTERVAL);
    pulse.tick().await;
    loop {
        tokio::select! {
            result = &mut upload_future => return result,
            _ = pulse.tick() => {
                if heartbeat(client, config, job).await? {
                    return Err(JobError::new("JOB_CANCELLED"));
                }
            }
        }
    }
}

async fn process_job(
    client: &Client,
    config: &Config,
    job: Job,
    engine_bin: &PathBuf,
    engine_timeout: Duration,
    _permit: OwnedSemaphorePermit,
) {
    let workspace = match tempfile::tempdir() {
        Ok(v) => v,
        Err(_) => { fail(client, config, &job, "WORKSPACE_FAILED", 0).await; return; }
    };
    let output = workspace.path().join("character.bundle.json");
    let engine_duration = match timeout(engine_timeout, run_engine(client, config, &job, engine_bin, &output)).await {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => {
            if !e.lease_lost { fail(client, config, &job, e.code, 0).await; }
            return;
        }
        Err(_) => { fail(client, config, &job, "ENGINE_TIMEOUT", engine_timeout.as_millis() as u64).await; return; }
    };
    let compute_ms = engine_duration.as_millis().min(u64::MAX as u128) as u64;
    let bytes = match tokio::fs::read(&output).await {
        Ok(v) if !v.is_empty() && v.len() as u64 <= MAX_ARTIFACT_BYTES => v,
        _ => { fail(client, config, &job, "ARTIFACT_READ_FAILED", compute_ms).await; return; }
    };
    let artifact: Value = match serde_json::from_slice(&bytes) {
        Ok(v) if artifact_valid(&v) => v,
        _ => { fail(client, config, &job, "INVALID_ARTIFACT", compute_ms).await; return; }
    };
    let hash = sha256_hex(&bytes);
    let object_path = match upload_with_heartbeat(client, config, &job, &bytes, &hash).await {
        Ok(v) => v,
        Err(e) => {
            if !e.lease_lost { fail(client, config, &job, e.code, compute_ms).await; }
            return;
        }
    };
    let cost_usd = (compute_ms as f64 / 1000.0) * config.cost_usd_per_second;
    if !cost_usd.is_finite() || cost_usd < 0.0 {
        fail(client, config, &job, "INVALID_COST", compute_ms).await;
        return;
    }
    let result = rpc(client, config, "complete_character_asset_job", json!({
        "p_job": job.id,
        "p_worker": config.worker_id,
        "p_release": config.release,
        "p_object_path": object_path,
        "p_sha256": hash,
        "p_byte_size": bytes.len(),
        "p_metadata": artifact_metadata(&artifact),
        "p_compute_ms": compute_ms,
        "p_cost_usd": cost_usd
    })).await;
    match result {
        Ok(value) if value.get("ok").and_then(Value::as_bool) == Some(true) => {}
        _ => {
            // A retry reuses the stored object only after rechecking the full SHA-256.
            fail(client, config, &job, "SETTLEMENT_FAILED", compute_ms).await;
        }
    }
}

pub async fn run(config: Config, engine_bin: PathBuf, engine_timeout: Duration, slots: Arc<Semaphore>) {
    let client = match Client::builder().timeout(Duration::from_secs(120)).build() {
        Ok(v) => v,
        Err(_) => return,
    };
    loop {
        // Acquire capacity before claiming so a job never burns its lease while waiting for a slot.
        let permit = match slots.clone().acquire_owned().await {
            Ok(v) => v,
            Err(_) => return,
        };
        if register(&client, &config).await.is_err() {
            drop(permit);
            sleep(config.poll_interval).await;
            continue;
        }
        match claim(&client, &config).await {
            Ok(Some(job)) => {
                // Keep claiming while other slots are working; each task owns its permit and
                // independently heartbeats the lease until completion or cancellation.
                let job_client = client.clone();
                let job_config = config.clone();
                let job_engine = engine_bin.clone();
                tokio::spawn(async move {
                    process_job(&job_client, &job_config, job, &job_engine, engine_timeout, permit).await;
                });
            }
            Ok(None) => { drop(permit); sleep(config.poll_interval).await; }
            Err(_) => { drop(permit); sleep(config.poll_interval).await; }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_heartbeat_timestamp_is_rfc3339_utc() {
        let value = postgres_now();
        assert_eq!(value.len(), 20);
        assert!(value.ends_with('Z'));
        assert_eq!(&value[4..5], "-");
        assert_eq!(&value[7..8], "-");
        assert_eq!(&value[10..11], "T");
    }

    #[test]
    fn tus_metadata_base64_is_rfc4648_padded() {
        assert_eq!(base64("character-assets"), "Y2hhcmFjdGVyLWFzc2V0cw==");
        assert_eq!(base64("application/json"), "YXBwbGljYXRpb24vanNvbg==");
        assert_eq!(base64("0"), "MA==");
        assert_eq!(base64("ab"), "YWI=");
    }

    #[test]
    fn queue_requires_explicit_opt_in() {
        assert!(!queue_enabled(None));
        assert!(!queue_enabled(Some("false")));
        assert!(!queue_enabled(Some("yes")));
        assert!(queue_enabled(Some("true")));
        assert!(queue_enabled(Some("1")));
    }

    #[test]
    fn uuids_are_safe_path_segments() {
        assert!(valid_uuid("123e4567-e89b-12d3-a456-426614174000"));
        assert!(!valid_uuid("../../etc/passwd"));
        assert!(!valid_uuid("123e4567e89b12d3a456426614174000"));
    }

    #[test]
    fn artifact_contract_is_versioned_and_complete() {
        let good = json!({
            "format":"sailor.character-bundle","format_version":1,
            "graph":{},"geometry":{},"rig":{},
            "production_graph":{"schema_version":1,"artifacts":[],"dependencies":[]},
            "hashes":{},"counts":{}
        });
        assert!(artifact_valid(&good));
        assert!(!artifact_valid(&json!({"format":"sailor.character-bundle","format_version":1})));
    }

    #[test]
    fn sha256_is_stable() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
