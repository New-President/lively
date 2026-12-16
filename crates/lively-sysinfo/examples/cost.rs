use lively_sysinfo::{HardwareSampler, NetworkSelection, hardware::process_cpu_seconds};
use std::time::{Duration, Instant};
fn main() -> Result<(), String> {
    let n: u32 = std::env::args()
        .nth(1)
        .unwrap_or("60".into())
        .parse()
        .map_err(|e| format!("{e}"))?;
    if n == 0 {
        return Err("N must be positive".into());
    }
    let mut sampler = HardwareSampler::new(NetworkSelection::UpstreamFirst)?;
    let start = Instant::now();
    let cpu = process_cpu_seconds()?;
    let mut last = None;
    let mut deadline = start + Duration::from_secs(1);
    for _ in 0..n {
        std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
        last = Some(sampler.sample()?);
        deadline += Duration::from_secs(1);
        while deadline <= Instant::now() {
            deadline += Duration::from_secs(1);
        }
    }
    let cost = process_cpu_seconds()? - cpu;
    let threads = std::thread::available_parallelism()
        .map_err(|e| e.to_string())?
        .get();
    println!(
        "{}",
        serde_json::json!({"samples":n,"wall_seconds":start.elapsed().as_secs_f64(),"cpu_seconds":cost,"cpu_ms_per_sample":cost*1000./f64::from(n),"total_cpu_percent":100.*cost/start.elapsed().as_secs_f64()/threads as f64,"logical_processors":threads,"last":last})
    );
    Ok(())
}
