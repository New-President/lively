use lively_sysinfo::{
    HardwareSampler, NetworkSelection,
    hardware::{PerformanceReference, Query},
};
fn main() -> Result<(), String> {
    let mut s = HardwareSampler::new(NetworkSelection::UpstreamFirst)?;
    let mut reference = PerformanceReference::new()?;
    let mut gpu = Query::new(None)?;
    let mut rows = vec![];
    for _ in 0..10 {
        std::thread::sleep(std::time::Duration::from_secs(1));
        let a = s.sample()?;
        let (c, r) = reference.sample()?;
        let (g, _, _) = gpu.collect()?;
        let cpu_error = (a.current_cpu - c).abs();
        let memory_error = (a.current_ram_avail - r).abs();
        let gpu_error = (a.current_gpu_3d - g).abs();
        rows.push(serde_json::json!({"cpu":a.current_cpu,"cpu_reference":c,"cpu_error":cpu_error,"ram_mb_error":memory_error,"gpu":a.current_gpu_3d,"gpu_reference":g,"gpu_error":gpu_error}));
        if cpu_error > 10.
            || memory_error > a.total_ram as f64 * 0.02
            || gpu_error > 2. + g.abs() * 0.2
        {
            return Err(format!(
                "Reference tolerance exceeded: {}",
                rows.last().unwrap()
            ));
        }
    }
    println!("{}", serde_json::to_string_pretty(&rows).unwrap());
    Ok(())
}
