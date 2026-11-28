fn main() {
    let ticks: u64 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(10_000);
    let r = sailor_core::determinism_gate(0x5A11_0000, ticks, 64, 60);
    println!("PHASE 0 GATE: {} ticks, {} events", r.ticks, r.events);
    println!("  run A {}\n  run B {}", r.run_a, r.run_b);
    println!("  byte-identical: {}   periodic checkpoints equal: {}", r.identical, r.checkpoints_equal);
    std::process::exit(if r.identical && r.checkpoints_equal { 0 } else { 1 });
}
