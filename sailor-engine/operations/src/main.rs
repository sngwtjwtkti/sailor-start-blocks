fn main() {
    match sailor_operations::benchmark::run() {
        Ok(report)=>println!("{}",serde_json::to_string_pretty(&report).unwrap_or_default()),
        Err(error)=>{eprintln!("native operations smoke: {error}");std::process::exit(1);}
    }
}