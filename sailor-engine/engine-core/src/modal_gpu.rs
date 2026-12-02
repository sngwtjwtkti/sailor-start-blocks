//! Private Modal GPU process boundary. This is a manual asset tool, not the paid build queue.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{io::{Read, Write}, path::PathBuf, process::{Command,Stdio}, thread, time::{Duration,Instant}};

const MAX_RESPONSE: u64 = 65536;
const MAX_GLB: u64 = 128 * 1024 * 1024;

pub fn invoke(request: &Value, timeout: Duration) -> Result<Value,String> {
    if timeout.is_zero() || timeout>Duration::from_secs(1200) {return Err("GPU timeout must be between 1 and 1200 seconds".into())}
    let worker=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/trellis2/modal_worker.py");
    let isolated_python=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/trellis2/.venv/bin/python");
    let bytes=serde_json::to_vec(request).map_err(|e|e.to_string())?;
    if bytes.len()>MAX_RESPONSE as usize {return Err("GPU request exceeds 64 KiB".into())}
    let mut child=Command::new(if isolated_python.is_file() { isolated_python } else { PathBuf::from("python3") }).arg(worker).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|e|format!("cannot start private Modal client: {e}"))?;
    let mut input=child.stdin.take().ok_or("missing worker stdin")?;
    let output=child.stdout.take().ok_or("missing worker stdout")?;
    let errors=child.stderr.take().ok_or("missing worker stderr")?;
    let writer=thread::spawn(move || input.write_all(&bytes));
    let reader=thread::spawn(move || {let mut bytes=Vec::new(); output.take(MAX_RESPONSE+1).read_to_end(&mut bytes).map(|_|bytes)});
    // Never expose SDK diagnostics: they may contain credential-bearing URLs.
    let error_reader=thread::spawn(move || std::io::copy(&mut errors.take(16384),&mut std::io::sink()));
    let started=Instant::now();
    let status=loop {
        match child.try_wait() {
            Ok(Some(status))=>break status,
            Ok(None) if started.elapsed()<timeout=>thread::sleep(Duration::from_millis(25)),
            _=>{let _=child.kill();let _=child.wait();let _=writer.join();let _=reader.join();let _=error_reader.join();
                return Err("Modal client timed out or terminated; do not retry a paid generation until its status is checked".into());}
        }
    };
    writer.join().map_err(|_|"GPU stdin writer failed")?.map_err(|e|e.to_string())?;
    let bytes=reader.join().map_err(|_|"GPU output reader failed")?.map_err(|e|e.to_string())?;
    let _=error_reader.join();
    if bytes.len()>MAX_RESPONSE as usize {return Err("GPU response exceeds 64 KiB".into())}
    let response:Value=serde_json::from_slice(&bytes).map_err(|_|"GPU worker returned invalid JSON")?;
    if !status.success() || response["ok"]!=true {
        return Err(response["error"].as_str().unwrap_or("GPU worker failed").to_owned());
    }
    if request["mode"]=="generate" { validate_artifact(request,&response)?; }
    Ok(response)
}

pub fn validate_artifact(request:&Value,response:&Value)->Result<(),String> {
    let expected=request["out_glb"].as_str().ok_or("output path missing")?;
    let reported=response["glb"].as_str().ok_or("GPU result path missing")?;
    let expected=std::fs::canonicalize(expected).map_err(|_|"GPU output is missing")?;
    if expected!=std::fs::canonicalize(reported).map_err(|_|"GPU output path invalid")? {return Err("GPU returned another artifact path".into())}
    let metadata=std::fs::metadata(&expected).map_err(|_|"GPU output metadata unavailable")?;
    if !metadata.is_file() || !(20..=MAX_GLB).contains(&metadata.len()) || response["bytes"].as_u64()!=Some(metadata.len()) {
        return Err("GPU output size mismatch".into());
    }
    let bytes=std::fs::read(expected).map_err(|_|"GPU output cannot be read")?;
    let digest=format!("{:x}",Sha256::digest(&bytes));
    if response["sha256"].as_str()!=Some(digest.as_str()) {return Err("GPU output checksum mismatch".into())}
    let gltf=gltf::Gltf::from_slice(&bytes).map_err(|_|"GPU returned invalid glTF geometry")?;
    if gltf.document.meshes().next().is_none() {return Err("GPU asset contains no mesh".into())}
    if gltf.document.buffers().any(|b|matches!(b.source(),gltf::buffer::Source::Uri(_))) || gltf.document.images().any(|i|matches!(i.source(),gltf::image::Source::Uri{..})) {
        return Err("GPU asset must be self-contained".into());
    }
    Ok(())
}

pub fn run_cli()->Result<(),String> {
    let args:Vec<String>=std::env::args().collect();
    let arg=|name:&str|args.iter().position(|a|a==name).and_then(|i|args.get(i+1)).cloned();
    let mode=arg("--modal-gpu").ok_or("use --modal-gpu configure|smoke|generate")?;
    let request=match mode.as_str() {
        "configure"|"smoke"=>json!({"mode":mode}),
        "generate"=>{
            let resolution=arg("--resolution").unwrap_or_else(||"512".into()).parse::<u32>().map_err(|_|"invalid resolution")?;
            let seed=arg("--seed").unwrap_or_else(||"42".into()).parse::<u32>().map_err(|_|"invalid seed")?;
            json!({"mode":mode,"image":arg("--image").ok_or("--image is required")?,
                "out_glb":arg("--out").ok_or("--out <new.glb> is required")?,
                "resolution":resolution,"seed":seed,"asset_kind":arg("--asset-kind").unwrap_or_else(||"prop".into())})
        },
        _=>return Err("use --modal-gpu configure|smoke|generate".into()),
    };
    let response=invoke(&request,Duration::from_secs(if mode=="configure"{30}else{1200}))?;
    println!("{}",serde_json::to_string(&response).map_err(|e|e.to_string())?); Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_configuration_never_claims_a_real_gpu_run() {
        let response=invoke(&json!({"mode":"configure"}),Duration::from_secs(30)).unwrap();
        assert_eq!(response["wired"],true); assert_eq!(response["gpu_run_verified"],false);assert_eq!(response["deployed_verified"],false);
    }
    #[test]
    fn uncleared_generation_is_blocked_before_provider_lookup() {
        let error=invoke(&json!({"mode":"generate","image":"missing.png","out_glb":"missing.glb"}),Duration::from_secs(30)).unwrap_err();
        assert!(error.contains("disabled pending checkpoint"),"{error}");
    }
}